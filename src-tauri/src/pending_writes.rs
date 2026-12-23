//! Lets the app finish writing before it exits.
//!
//! File commands run on worker threads, and the process ends without waiting
//! for those. An interrupted write never damages a file (see
//! `finish_atomic_commit`), but a save the user just asked for would be
//! missing, and the temporary file would stay behind.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Bounded, because an unreachable volume can hold a write forever, and an
/// invisible process that never ends also blocks the next launch.
const EXIT_PATIENCE: Duration = Duration::from_secs(30);

static WRITES: Writes = Writes::new();

struct Writes {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    active: usize,
    exiting: bool,
}

pub struct WriteGuard(&'static Writes);

impl Drop for WriteGuard {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().active -= 1;
        self.0.changed.notify_all();
    }
}

impl Writes {
    const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                active: 0,
                exiting: false,
            }),
            changed: Condvar::new(),
        }
    }

    fn begin(&'static self) -> WriteGuard {
        let state = self.state.lock().unwrap();
        // The process is about to end; starting now could only leave a
        // temporary file behind.
        let mut state = self.changed.wait_while(state, |s| s.exiting).unwrap();
        state.active += 1;
        WriteGuard(self)
    }

    /// Wait until nothing is being written; false if that took too long.
    fn wait_idle(&self, patience: Duration, exiting: bool) -> bool {
        let state = self.state.lock().unwrap();
        let (mut state, _) = self
            .changed
            .wait_timeout_while(state, patience, |s| s.active > 0)
            .unwrap();
        // Under the same lock, so no write can start in between.
        state.exiting |= exiting;
        state.active == 0
    }
}

/// Hold the result for as long as the write takes. Nesting is fine.
#[must_use]
pub fn begin() -> WriteGuard {
    WRITES.begin()
}

/// Call last, right before the process ends: no write starts after this.
pub fn finish_before_exit() {
    WRITES.wait_idle(EXIT_PATIENCE, true);
}

/// For the frontend, before it closes the window or installs an update.
#[tauri::command(async)]
pub fn wait_for_writes() -> bool {
    WRITES.wait_idle(EXIT_PATIENCE, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    fn leak() -> &'static Writes {
        Box::leak(Box::new(Writes::new()))
    }

    #[test]
    fn waits_for_every_active_write() {
        let writes = leak();
        assert!(writes.wait_idle(Duration::ZERO, false));
        let outer = writes.begin();
        let inner = writes.begin();
        assert!(!writes.wait_idle(Duration::from_millis(1), false));
        drop(inner);
        assert!(!writes.wait_idle(Duration::from_millis(1), false));

        static FINISHED: AtomicBool = AtomicBool::new(false);
        let writer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            FINISHED.store(true, Ordering::SeqCst);
            drop(outer);
        });
        assert!(writes.wait_idle(Duration::from_secs(60), false));
        assert!(FINISHED.load(Ordering::SeqCst));
        writer.join().unwrap();
    }

    #[test]
    fn no_write_starts_once_the_app_is_exiting() {
        let writes = leak();
        assert!(writes.wait_idle(Duration::ZERO, true));
        let (sender, receiver) = std::sync::mpsc::channel();
        // Blocks for good, like a worker thread does until the process ends.
        thread::spawn(move || {
            sender.send("starting").unwrap();
            let _writing = writes.begin();
            let _ = sender.send("writing");
        });
        assert_eq!(receiver.recv(), Ok("starting"));
        assert!(receiver.recv_timeout(Duration::from_millis(200)).is_err());
        assert_eq!(writes.state.lock().unwrap().active, 0);
    }
}
