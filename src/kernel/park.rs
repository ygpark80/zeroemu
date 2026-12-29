//! Where guest threads sleep in the kernel, but for the futex and EVENTS waits, which
//! have places of their own (futex.rs, wait.rs): a place per thread, and queues of the
//! threads waiting for something, as Linux's wait queues (kernel/sched/wait.c).
//!
//! A thread asleep has two things to hear of: what it waits for, and a signal or exit
//! (Thread::kick). Whoever sends it a signal can't take the lock that guards what it
//! waits for, which it may already hold or be holding others under. So each thread has a
//! count of its own that everything moves. It reads the count, then looks for a reason
//! not to sleep, then sleeps only if the count is where it was: Linux's
//! set_current_state(TASK_INTERRUPTIBLE) before the look, and schedule() after it.
//! What comes in between moves the count, and so can't be missed.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// One thread's place to sleep.
#[derive(Default)]
pub(super) struct Parker {
    st: Mutex<Parked>,
    cv: Condvar,
}

#[derive(Default)]
struct Parked {
    /// How many times it was told something.
    told: u64,
    /// Its thread sleeps on `cv` now: telling it takes a system call only then.
    asleep: bool,
}

impl Parker {
    /// Before looking for a reason not to sleep: what to pass to `park`.
    pub(super) fn told(&self) -> u64 {
        self.st.lock().unwrap().told
    }

    /// Wakes its thread, or keeps it from the sleep it is on its way to. After whatever
    /// the thread is to find when it looks. It takes no other lock, so it can be called
    /// with any held.
    pub(super) fn tell(&self) {
        let asleep = {
            let mut st = self.st.lock().unwrap();
            st.told += 1;
            st.asleep
        };
        if asleep {
            self.cv.notify_one();
        }
    }

    /// Sleeps until it is told something after `seen` was read, or `timeout` passes.
    pub(super) fn park(&self, seen: u64, timeout: Duration) {
        let mut st = self.st.lock().unwrap();
        if st.told != seen {
            return;
        }
        st.asleep = true;
        st = self.cv.wait_timeout_while(st, timeout, |st| st.told == seen).unwrap().0;
        st.asleep = false;
    }
}

/// The threads waiting for something that a lock guards, in the order they came. Used as
/// a Condvar is: whoever changes that thing does so under the lock, and notifies then or
/// after. A thread can wake with nothing changed, so it looks again.
#[derive(Default)]
pub(super) struct WaitQueue(Mutex<Vec<Arc<Parker>>>);

impl WaitQueue {
    /// Lets go of `g`, sleeps until notified, told something after `seen` was read
    /// (Parker::told), or `timeout` passes, and takes the lock again. `m` is the lock `g`
    /// holds. The thread is on the queue before the lock is let go, so no change made
    /// under it is missed.
    pub(super) fn wait<'a, T>(&self, me: &Arc<Parker>, seen: u64, m: &'a Mutex<T>, g: MutexGuard<'a, T>, timeout: Duration) -> MutexGuard<'a, T> {
        self.0.lock().unwrap().push(me.clone());
        drop(g);
        me.park(seen, timeout);
        // Still there unless a notify took it off.
        self.0.lock().unwrap().retain(|p| !Arc::ptr_eq(p, me));
        m.lock().unwrap()
    }

    pub(super) fn notify_all(&self) {
        // Told once the queue is let go: telling one is a system call, and the first
        // thing it does awake is look for itself on the queue.
        let waiting = std::mem::take(&mut *self.0.lock().unwrap());
        for p in waiting {
            p.tell();
        }
    }

    /// Wakes the one that has waited longest.
    pub(super) fn notify_one(&self) {
        let first = {
            let mut waiting = self.0.lock().unwrap();
            if waiting.is_empty() { None } else { Some(waiting.remove(0)) }
        };
        if let Some(p) = first {
            p.tell();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Instant;

    const LONG: Duration = Duration::from_secs(30);

    #[test]
    fn told_between_the_look_and_the_sleep_it_does_not_sleep() {
        let p = Arc::new(Parker::default());
        let start = Instant::now();
        let seen = p.told();
        p.tell();
        p.park(seen, LONG);
        // And in a queue, with a lock held that whoever tells it hasn't got.
        let (q, m) = (WaitQueue::default(), Mutex::new(()));
        let g = m.lock().unwrap();
        let seen = p.told();
        p.tell();
        drop(q.wait(&p, seen, &m, g, LONG));
        assert!(start.elapsed() < LONG / 2);
        assert!(q.0.lock().unwrap().is_empty());
    }

    #[test]
    fn a_sleep_ends_at_its_timeout() {
        let p = Arc::new(Parker::default());
        let (q, m) = (WaitQueue::default(), Mutex::new(()));
        let start = Instant::now();
        drop(q.wait(&p, p.told(), &m, m.lock().unwrap(), Duration::from_millis(20)));
        assert!(start.elapsed() >= Duration::from_millis(20));
        assert!(q.0.lock().unwrap().is_empty(), "it left the queue");
        // One told before the count was read is no reason not to sleep.
        p.tell();
        let start = Instant::now();
        p.park(p.told(), Duration::from_millis(20));
        assert!(start.elapsed() >= Duration::from_millis(20));
    }

    #[test]
    fn notify_one_wakes_the_first_and_notify_all_the_rest() {
        let (q, m) = (Arc::new(WaitQueue::default()), Arc::new(Mutex::new(())));
        let woke = Arc::new(Mutex::new(Vec::new()));
        let threads: Vec<_> = (0..3)
            .map(|i| {
                let (q2, m, woke) = (q.clone(), m.clone(), woke.clone());
                let t = std::thread::spawn(move || {
                    let p = Arc::new(Parker::default());
                    let seen = p.told();
                    drop(q2.wait(&p, seen, &m, m.lock().unwrap(), LONG));
                    woke.lock().unwrap().push(i);
                });
                while q.0.lock().unwrap().len() <= i {
                    std::thread::yield_now();
                }
                t
            })
            .collect();
        q.notify_one();
        while woke.lock().unwrap().is_empty() {
            std::thread::yield_now();
        }
        assert_eq!(*woke.lock().unwrap(), [0]);
        assert_eq!(q.0.lock().unwrap().len(), 2);
        q.notify_all();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(woke.lock().unwrap().len(), 3);
    }

    /// Two threads, as one that sends signals and one that sleeps for them, at every
    /// offset the host makes: each wait must end with the tell, not the timeout.
    #[test]
    fn no_tell_is_lost() {
        let (p, q) = (Arc::new(Parker::default()), Arc::new(WaitQueue::default()));
        let (sent, taken, stop) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let sleeper = {
            let (p, q, sent, taken, stop) = (p.clone(), q.clone(), sent.clone(), taken.clone(), stop.clone());
            std::thread::spawn(move || {
                let m = Mutex::new(());
                let mut worst = Duration::ZERO;
                loop {
                    let start = Instant::now();
                    // Before the look at `stop` too, which a tell follows.
                    let seen = p.told();
                    if stop.load(Ordering::Acquire) {
                        break worst;
                    }
                    if sent.load(Ordering::Acquire) == taken.load(Ordering::Relaxed) {
                        drop(q.wait(&p, seen, &m, m.lock().unwrap(), LONG));
                        worst = worst.max(start.elapsed());
                    }
                    taken.store(sent.load(Ordering::Acquire), Ordering::Release);
                }
            })
        };
        for i in 1..=20_000 {
            sent.store(i, Ordering::Release);
            p.tell();
            while taken.load(Ordering::Acquire) != i {
                std::hint::spin_loop();
            }
        }
        stop.store(true, Ordering::Release);
        p.tell();
        assert!(sleeper.join().unwrap() < LONG / 2, "a wait only its timeout ended");
    }

    /// A change made under the lock, and notified after it, reaches a thread that looked
    /// just before: it is on the queue by the time the lock is let go.
    #[test]
    fn no_change_under_the_lock_is_missed() {
        let (q, m) = (Arc::new(WaitQueue::default()), Arc::new(Mutex::new(0)));
        let seen_to = Arc::new(AtomicUsize::new(0));
        let sleeper = {
            let (q, m, seen_to) = (q.clone(), m.clone(), seen_to.clone());
            std::thread::spawn(move || {
                let p = Arc::new(Parker::default());
                let mut worst = Duration::ZERO;
                for i in 1..=20_000 {
                    let mut g = m.lock().unwrap();
                    while *g < i {
                        let start = Instant::now();
                        g = q.wait(&p, p.told(), &m, g, LONG);
                        worst = worst.max(start.elapsed());
                    }
                    drop(g);
                    seen_to.store(i, Ordering::Release);
                }
                worst
            })
        };
        for i in 1..=20_000 {
            *m.lock().unwrap() = i;
            q.notify_all();
            while seen_to.load(Ordering::Acquire) != i {
                std::hint::spin_loop();
            }
        }
        assert!(sleeper.join().unwrap() < LONG / 2, "a wait only its timeout ended");
    }
}
