//! Quit from the menu (Command+Q on macOS).
//!
//! Tauri's predefined Quit item ends the process directly, which skips the
//! frontend's close handler and the hot-exit backups it writes. Quit
//! therefore closes the window instead. That handler decides when the window
//! really goes away, so if the WebView hangs or crashes nothing would answer
//! and the app could never be quit; asking again after a while then exits
//! without it. At most the edits since the last periodic backup are lost.

use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Runtime};

/// How long an unanswered quit must have been waiting before another one
/// stops waiting. Long enough for a slow disk to finish the backups.
const UNANSWERED: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct PendingQuit(Mutex<State>);

#[derive(Default)]
struct State {
    /// When the oldest quit that the frontend has not answered was requested.
    since: Option<Instant>,
    /// The user is being asked whether to quit without a backup.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    asking: bool,
}

impl PendingQuit {
    /// Record a request; true means an earlier one was never answered.
    fn request(&self, now: Instant) -> bool {
        let since = *self.0.lock().unwrap().since.get_or_insert(now);
        now.duration_since(since) >= UNANSWERED
    }

    fn answered(&self, asking: bool) {
        *self.0.lock().unwrap() = State {
            since: None,
            asking,
        };
    }

    /// Whether to end the app without being asked again. Never during the
    /// question: a request then stays unanswered if the disk hangs, but the
    /// user has yet to decide.
    #[cfg(target_os = "macos")]
    fn is_unanswered(&self, now: Instant) -> bool {
        let pending = self.0.lock().unwrap();
        let waited = |since| now.duration_since(since) >= UNANSWERED;
        !pending.asking && pending.since.is_some_and(waited)
    }
}

pub fn request<R: Runtime>(app: &AppHandle<R>) {
    let give_up = app.state::<PendingQuit>().request(Instant::now());
    match app.get_webview_window("main") {
        Some(window) if !give_up => {
            let _ = window.close();
        }
        // Without a window there is nothing left to save.
        _ => app.exit(0),
    }
}

/// AppKit wants to end the app. True if the window is closing and
/// `terminate_macos::answer` will follow.
#[cfg(target_os = "macos")]
pub fn request_from_system<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    if app.state::<PendingQuit>().request(Instant::now()) || window.close().is_err() {
        return false;
    }
    // Logging out can't ask a second time, so give up without that. From the
    // Dock one can: AppKit then ends the app at once, whatever it is waiting
    // for. That is also the way out if the frontend fails after answering.
    let app = app.clone();
    let waiter = std::thread::Builder::new().spawn(move || {
        std::thread::sleep(UNANSWERED);
        if app.state::<PendingQuit>().is_unanswered(Instant::now()) {
            crate::terminate_macos::answer(true);
        }
    });
    waiter.is_ok()
}

/// The user decided to keep the window open.
#[tauri::command]
pub fn quit_cancelled(pending: tauri::State<PendingQuit>) {
    // Requests made meanwhile are settled as well.
    pending.answered(false);
    #[cfg(target_os = "macos")]
    crate::terminate_macos::answer(false);
}

/// The frontend is alive and has begun to close the window. That can take a
/// while: it waits for running writes and backups, and may ask the user;
/// `asking` is true when it is about to.
#[tauri::command]
pub fn quit_answered(pending: tauri::State<PendingQuit>, asking: bool) {
    pending.answered(asking);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_long_unanswered_quit_stops_waiting() {
        let pending = PendingQuit::default();
        let start = Instant::now();
        assert!(!pending.request(start));
        assert!(!pending.request(start + UNANSWERED / 2));
        #[cfg(target_os = "macos")]
        assert!(!pending.is_unanswered(start + UNANSWERED / 2));
        #[cfg(target_os = "macos")]
        assert!(pending.is_unanswered(start + UNANSWERED));
        // Measured from the first request, so pressing repeatedly doesn't
        // postpone it.
        assert!(pending.request(start + UNANSWERED));
    }

    #[test]
    fn an_answer_starts_over() {
        let pending = PendingQuit::default();
        let start = Instant::now();
        assert!(!pending.request(start));
        pending.answered(false);
        #[cfg(target_os = "macos")]
        assert!(!pending.is_unanswered(start + UNANSWERED * 3));
        assert!(!pending.request(start + UNANSWERED * 3));
        assert!(pending.request(start + UNANSWERED * 4));
    }

    #[test]
    fn only_the_user_can_cut_the_question_short() {
        let pending = PendingQuit::default();
        let start = Instant::now();
        pending.answered(true);
        assert!(!pending.request(start));
        #[cfg(target_os = "macos")]
        assert!(!pending.is_unanswered(start + UNANSWERED));
        assert!(pending.request(start + UNANSWERED));

        // Cancelled: the next quit, whenever it comes, starts from scratch.
        pending.answered(false);
        assert!(!pending.request(start + UNANSWERED * 9));
        #[cfg(target_os = "macos")]
        assert!(pending.is_unanswered(start + UNANSWERED * 10));
    }
}
