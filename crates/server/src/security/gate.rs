use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use super::network::{ONE_CUSTOMER, is_local, network_of};

const MOST_AT_ONCE: usize = 8;
const LONGEST_QUEUE: usize = 32;
const LONGEST_WAIT: Duration = Duration::from_secs(5);
/// Including those who wait. Many people may share a local address, but some
/// places stay free for others.
const MOST_PER_VISITOR: usize = 2;
const MOST_PER_LOCAL_ADDRESS: usize = 6;

/// Lets a few visitors at a time do something that is slow, in a way that one
/// of them cannot keep out the others.
#[derive(Default)]
pub struct Gate {
    crowd: Mutex<Crowd>,
    left: Condvar,
}

#[derive(Default)]
struct Crowd {
    inside: usize,
    waiting: usize,
    visitors: HashMap<IpAddr, usize>,
}

/// Lets the next one in when it is dropped.
pub struct Pass<'a> {
    gate: &'a Gate,
    visitor: IpAddr,
}

impl Gate {
    /// Absent if this visitor, or everyone together, already asks too much.
    pub fn enter(&self, address: IpAddr) -> Option<Pass<'_>> {
        let visitor = network_of(address, ONE_CUSTOMER);
        let most = if is_local(address) {
            MOST_PER_LOCAL_ADDRESS
        } else {
            MOST_PER_VISITOR
        };
        let mut crowd = self.crowd();
        let count = crowd.visitors.get(&visitor).copied().unwrap_or_default();
        if count >= most || crowd.waiting >= LONGEST_QUEUE {
            return None;
        }
        crowd.visitors.insert(visitor, count + 1);
        crowd.waiting += 1;
        let (mut crowd, _) = self
            .left
            .wait_timeout_while(crowd, LONGEST_WAIT, |crowd| crowd.inside >= MOST_AT_ONCE)
            .unwrap_or_else(PoisonError::into_inner);
        crowd.waiting -= 1;
        if crowd.inside >= MOST_AT_ONCE {
            crowd.forget(visitor);
            return None;
        }
        crowd.inside += 1;
        Some(Pass {
            gate: self,
            visitor,
        })
    }

    fn crowd(&self) -> MutexGuard<'_, Crowd> {
        self.crowd.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Crowd {
    fn forget(&mut self, visitor: IpAddr) {
        if let Some(count) = self.visitors.get_mut(&visitor) {
            *count -= 1;
            if *count == 0 {
                self.visitors.remove(&visitor);
            }
        }
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        let mut crowd = self.gate.crowd();
        crowd.inside -= 1;
        crowd.forget(self.visitor);
        self.gate.left.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    fn visitor(number: usize) -> IpAddr {
        format!("198.51.100.{number}").parse().unwrap()
    }

    #[test]
    fn one_visitor_cannot_take_every_place() {
        let gate = Gate::default();
        let _first = gate.enter(visitor(1)).unwrap();
        let second = gate.enter(visitor(1)).unwrap();
        assert!(gate.enter(visitor(1)).is_none());
        assert!(gate.enter(visitor(2)).is_some());
        drop(second);
        assert!(gate.enter(visitor(1)).is_some());
    }

    #[test]
    fn whoever_waits_gets_the_next_place() {
        let gate = Gate::default();
        let mut inside: Vec<_> = (0..MOST_AT_ONCE)
            .map(|number| gate.enter(visitor(number)).unwrap())
            .collect();
        thread::scope(|scope| {
            let waiting = scope.spawn(|| gate.enter(visitor(100)).is_some());
            while gate.crowd().waiting == 0 {
                thread::sleep(Duration::from_millis(1));
            }
            inside.pop();
            assert!(waiting.join().unwrap());
        });
        drop(inside);
        assert!(gate.crowd().visitors.is_empty());
    }
}
