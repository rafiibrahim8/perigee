//! Real connections, because the limits of single visitors apply before the
//! panel even sees a request.

use std::{net::SocketAddr, time::Duration};

use perigee::http::serve::serve;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpSocket, TcpStream},
    time::timeout,
};

use super::world::World;

const MOST_PER_LOCAL_ADDRESS: usize = 256;
const REQUEST: &[u8] = b"GET /api/setup/status HTTP/1.1\r\nhost: x\r\n\r\n";

async fn connect(from: &str, panel: SocketAddr) -> TcpStream {
    let socket = TcpSocket::new_v4().unwrap();
    socket.bind(format!("{from}:0").parse().unwrap()).unwrap();
    socket.connect(panel).await.unwrap()
}

#[test]
fn one_visitor_cannot_take_all_connections() {
    let world = World::new();
    world.runtime.block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let serving = tokio::spawn(serve(listener, world.panel.clone(), std::future::pending()));
        let mut idle = Vec::new();
        for _ in 0..MOST_PER_LOCAL_ADDRESS {
            idle.push(connect("127.0.0.2", address).await);
        }
        let moment = Duration::from_secs(5);
        let mut one_more = connect("127.0.0.2", address).await;
        let end = timeout(moment, one_more.read(&mut [0])).await.unwrap();
        assert!(matches!(end, Ok(0) | Err(_)), "sent away at once");

        let mut other = connect("127.0.0.3", address).await;
        other.write_all(REQUEST).await.unwrap();
        let mut answer = [0; 15];
        let read = other.read_exact(&mut answer);
        timeout(moment, read).await.unwrap().unwrap();
        assert_eq!(&answer, b"HTTP/1.1 200 OK");
        serving.abort();
    });
}
