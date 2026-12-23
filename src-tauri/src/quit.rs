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
use tauri::{AppHandle, Manager, Runtime, State};

/// How long an unanswered quit must have been waiting before another one
/// stops waiting. Long enough for a slow disk to finish the backups.
const UNANSWERED: Duration = Duration::from_secs(10);

/// When the oldest quit that the frontend has not answered was requested.
#[derive(Default)]
pub struct PendingQuit(Mutex<Option<Instant>>);

impl PendingQuit {
    /// Record a request; true means an earlier one was never answered.
    fn request(&self, now: Instant) -> bool {
        let mut pending = self.0.lock().unwrap();
        let since = *pending.get_or_insert(now);
        now.duration_since(since) >= UNANSWERED
    }

    fn answered(&self) {
        *self.0.lock().unwrap() = None;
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

/// The frontend is alive and has begun to close the window. That can take a
/// while: it waits for running writes and backups, and may ask the user.
#[tauri::command]
pub fn quit_answered(pending: State<PendingQuit>) {
    pending.answered();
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
        // Measured from the first request, so pressing repeatedly doesn't
        // postpone it.
        assert!(pending.request(start + UNANSWERED));
    }

    #[test]
    fn an_answer_starts_over() {
        let pending = PendingQuit::default();
        let start = Instant::now();
        assert!(!pending.request(start));
        pending.answered();
        assert!(!pending.request(start + UNANSWERED * 3));
        assert!(pending.request(start + UNANSWERED * 4));
    }
}
