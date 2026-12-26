//! Keeps single visitors from taking all connections, or keeping them forever.

use std::{
    collections::HashMap,
    io,
    net::IpAddr,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Context, Poll, ready},
    time::Duration,
};

use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    time::{Sleep, sleep},
};

use crate::security::network::{ONE_CUSTOMER, is_local, network_of};

const MOST_PER_VISITOR: usize = 64;
/// A proxy or a container network may stand between us and many visitors. Some
/// places stay free for everyone who comes directly.
const MOST_PER_LOCAL_ADDRESS: usize = 256;
const MOST_PER_PROXY: usize = 512;

type Taken = HashMap<IpAddr, usize>;

/// Counts the connections, or something similar, of every visitor.
#[derive(Clone, Default)]
pub struct Places {
    taken: Arc<Mutex<Taken>>,
}

/// Is free again when it is dropped.
pub struct Place {
    visitor: IpAddr,
    places: Places,
}

impl Places {
    /// Absent if this visitor already has too many.
    pub fn take(&self, address: IpAddr, is_proxy: bool) -> Option<Place> {
        let visitor = network_of(address, ONE_CUSTOMER);
        let most = if is_proxy {
            MOST_PER_PROXY
        } else if is_local(address) {
            MOST_PER_LOCAL_ADDRESS
        } else {
            MOST_PER_VISITOR
        };
        let mut taken = self.taken();
        let count = taken.entry(visitor).or_default();
        if *count >= most {
            return None;
        }
        *count += 1;
        Some(Place {
            visitor,
            places: self.clone(),
        })
    }

    fn taken(&self) -> MutexGuard<'_, Taken> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut taken = self.places.taken();
        if let Some(count) = taken.get_mut(&self.visitor) {
            *count -= 1;
            if *count == 0 {
                taken.remove(&self.visitor);
            }
        }
    }
}

/// Gives up on a visitor who stops reading what we send.
pub struct Impatient<S> {
    stream: S,
    patience: Duration,
    stuck: Option<Pin<Box<Sleep>>>,
}

impl<S: AsyncWrite + Unpin> Impatient<S> {
    pub fn new(stream: S, patience: Duration) -> Self {
        Self {
            stream,
            patience,
            stuck: None,
        }
    }

    fn write(
        &mut self,
        context: &mut Context<'_>,
        write: impl FnOnce(Pin<&mut S>, &mut Context<'_>) -> Poll<io::Result<usize>>,
    ) -> Poll<io::Result<usize>> {
        if let Poll::Ready(written) = write(Pin::new(&mut self.stream), context) {
            self.stuck = None;
            return Poll::Ready(written);
        }
        let patience = self.patience;
        let stuck = self.stuck.get_or_insert_with(|| Box::pin(sleep(patience)));
        ready!(stuck.as_mut().poll(context));
        Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Impatient<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Impatient<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.write(context, |stream, context| stream.poll_write(context, bytes))
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        self.write(context, |stream, context| {
            stream.poll_write_vectored(context, parts)
        })
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt, duplex},
        runtime::Runtime,
        time::timeout,
    };

    use super::*;

    fn address(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn one_visitor_leaves_places_for_others() {
        let places = Places::default();
        let take = |text: &str| places.take(address(text), false);
        let mut taken: Vec<_> = (0..MOST_PER_VISITOR)
            .map(|number| take(&format!("2001:db8:1:{number:x}::1")).unwrap())
            .collect();
        assert!(take("2001:db8:1:ffff::1").is_none());
        assert!(take("2001:db8:2::1").is_some());
        assert!(places.take(address("2001:db8:1::1"), true).is_some());
        taken.pop();
        assert!(take("2001:db8:1:ffff::1").is_some());
        drop(taken);
        assert!(places.taken().is_empty());
    }

    #[test]
    fn a_visitor_who_stops_reading_is_given_up() {
        Runtime::new().unwrap().block_on(async {
            let (ours, mut theirs) = duplex(4);
            let mut ours = Impatient::new(ours, Duration::from_millis(200));
            ours.write_all(b"1234").await.unwrap();
            let slowly = async {
                sleep(Duration::from_millis(50)).await;
                theirs.read_exact(&mut [0; 4]).await.unwrap();
            };
            let (written, ()) = tokio::join!(ours.write_all(b"5678"), slowly);
            written.unwrap();
            let stuck = timeout(Duration::from_secs(5), ours.write_all(b"9"));
            let error = stuck.await.unwrap().unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        });
    }
}
