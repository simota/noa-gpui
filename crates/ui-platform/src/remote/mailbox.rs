//! What the threads of the host leave for its loop.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// A queue whose writers wait while it holds more than `limit` bytes: a peer that sends
/// faster than the app takes waits on its own line, not in this memory.
pub struct Mailbox<T> {
    state: Mutex<State<T>>,
    arrived: Condvar,
    emptied: Condvar,
    limit: usize,
}

struct State<T> {
    waiting: VecDeque<T>,
    bytes: usize,
    rung: bool,
    closed: bool,
}

impl<T> Mailbox<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            state: Mutex::new(State {
                waiting: VecDeque::new(),
                bytes: 0,
                rung: false,
                closed: false,
            }),
            arrived: Condvar::new(),
            emptied: Condvar::new(),
            limit,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Leave `item`, which stands for `bytes` bytes. Returns `false` once closed.
    pub fn push(&self, item: T, bytes: usize) -> bool {
        let mut state = self.lock();
        while state.bytes > self.limit && !state.closed {
            state = (self.emptied.wait(state)).unwrap_or_else(PoisonError::into_inner);
        }
        if state.closed {
            return false;
        }
        state.waiting.push_back(item);
        state.bytes += bytes;
        drop(state);
        self.arrived.notify_one();
        true
    }

    /// End the wait without leaving anything. Never waits itself.
    pub fn ring(&self) {
        self.lock().rung = true;
        self.arrived.notify_one();
    }

    /// Take everything left here, waiting for something (or a ring) until `deadline`, or
    /// without end.
    pub fn take(&self, deadline: Option<Instant>) -> VecDeque<T> {
        let mut state = self.lock();
        while state.waiting.is_empty() && !state.rung {
            state = match deadline {
                None => (self.arrived.wait(state)).unwrap_or_else(PoisonError::into_inner),
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    (self.arrived.wait_timeout(state, left))
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
            };
        }
        state.rung = false;
        state.bytes = 0;
        let taken = std::mem::take(&mut state.waiting);
        drop(state);
        self.emptied.notify_all();
        taken
    }

    /// Nobody takes from here any more: writers stop waiting.
    pub fn close(&self) {
        let mut state = self.lock();
        state.closed = true;
        state.waiting.clear();
        drop(state);
        self.emptied.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn writers_wait_while_it_is_full_and_give_up_when_it_closes() {
        let mailbox = Arc::new(Mailbox::new(10));
        assert!(mailbox.push(1, 11), "one over the limit is still taken");
        let writer = {
            let mailbox = mailbox.clone();
            std::thread::spawn(move || (mailbox.push(2, 11), mailbox.push(3, 1)))
        };
        assert_eq!(mailbox.take(None), [1]);
        assert_eq!(mailbox.take(None), [2], "nothing came with it: it waited");
        assert_eq!(mailbox.take(None), [3]);
        assert_eq!(writer.join().unwrap(), (true, true));

        mailbox.push(4, 11);
        let writer = {
            let mailbox = mailbox.clone();
            std::thread::spawn(move || mailbox.push(5, 1))
        };
        mailbox.close();
        assert!(!writer.join().unwrap());
    }

    #[test]
    fn a_ring_or_the_deadline_ends_the_wait_with_nothing() {
        let mailbox = Mailbox::<u8>::new(10);
        mailbox.ring();
        assert!(mailbox.take(None).is_empty());
        let soon = Instant::now() + Duration::from_millis(5);
        assert!(mailbox.take(Some(soon)).is_empty());
        assert!(Instant::now() >= soon);
    }
}
