//! Quit from the Dock, the app switcher, or by logging out (macOS).
//!
//! These send `terminate:` to the application, which ends the process
//! without closing the window, so the hot-exit backups would be skipped.
//! AppKit asks `applicationShouldTerminate:` first, but tao's delegate
//! doesn't implement it (as of 0.38), so it is added here. It answers "later",
//! and [`answer`] follows when the window has closed or the user has decided
//! to keep it. Answering "no" at once and quitting later would cancel a
//! logout.

use objc2::ffi::class_addMethod;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{class, msg_send, sel};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use tauri::{AppHandle, Runtime};

// NSApplicationTerminateReply
const NOW: usize = 1;
const LATER: usize = 2;

type ShouldTerminate = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize;

/// AppKit is waiting for an answer.
static WAITING: AtomicBool = AtomicBool::new(false);
/// Starts closing the window; false if the app should simply end.
static CLOSE: OnceLock<Box<dyn Fn() -> bool + Send + Sync>> = OnceLock::new();

extern "C-unwind" fn should_terminate(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    // Before closing, which may answer right away.
    WAITING.store(true, Ordering::SeqCst);
    if CLOSE.get().is_some_and(|close| close()) {
        LATER
    } else {
        WAITING.store(false, Ordering::SeqCst);
        NOW
    }
}

/// Call once from the main thread, after the event loop exists.
pub fn install<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    let _ = CLOSE.set(Box::new(move || crate::quit::request_from_system(&app)));
    // SAFETY: called on the main thread. The function has the signature that
    // the type encoding describes: NSUInteger (id, SEL, id).
    unsafe {
        let application: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![application, delegate];
        let Some(delegate) = delegate.as_ref() else {
            return;
        };
        // Does nothing if tao has learned to do this itself.
        let _: Bool = class_addMethod(
            std::ptr::from_ref::<AnyClass>(delegate.class()).cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<ShouldTerminate, Imp>(should_terminate),
            c"Q@:@".as_ptr(),
        );
    }
}

/// Whether the app may end, if AppKit is waiting to hear it.
pub fn answer(terminate: bool) {
    if !WAITING.swap(false, Ordering::SeqCst) {
        return;
    }
    // Not from here: ending the app runs tao's event handler, and this may be
    // called from inside it.
    // SAFETY: the main queue always exists, and the context is a flag, not a
    // pointer that anyone follows.
    unsafe {
        dispatch_async_f(
            &raw const _dispatch_main_q,
            usize::from(terminate) as *mut c_void,
            reply,
        );
    }
}

extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}

extern "C" fn reply(terminate: *mut c_void) {
    let terminate = Bool::new(!terminate.is_null());
    // SAFETY: runs on the main queue, and so on the main thread.
    unsafe {
        let application: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![application, replyToApplicationShouldTerminate: terminate];
    }
}
