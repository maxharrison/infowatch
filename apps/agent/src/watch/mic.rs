//! Microphone streaming to the phone, which `pebble-sdk` does not wrap yet.
//! This module holds all of the app's `unsafe`.

use core::ffi::c_void;

use pebble_sdk::{info, sys};

use crate::ui;

/// Why a stream ended without the app asking.
pub enum Stopped {
    /// Something else took the screen or the microphone. The phone keeps the
    /// audio it has.
    Interrupted,
    /// The phone refused or ended the stream.
    Phone,
    Error,
}

unsafe extern "C" fn started(_context: *mut c_void) {
    ui::mic_started();
}

unsafe extern "C" fn stopped(reason: sys::MicStreamStopReason, _context: *mut c_void) {
    info!("Microphone stopped: {}", reason as i32);
    match reason {
        sys::MicStreamStopReason_MicStreamStopReasonStopped => {}
        sys::MicStreamStopReason_MicStreamStopReasonFocusLost
        | sys::MicStreamStopReason_MicStreamStopReasonInterrupted => ui::mic_stopped(Stopped::Interrupted),
        sys::MicStreamStopReason_MicStreamStopReasonPhone => ui::mic_stopped(Stopped::Phone),
        _ => ui::mic_stopped(Stopped::Error),
    }
}

/// Ask the phone to start a stream. Returns whether the request was sent.
pub fn start() -> bool {
    let handlers = sys::MicStreamHandlers { started: Some(started), stopped: Some(stopped) };
    // SAFETY: the handlers are static functions that ignore their context.
    let result = unsafe { sys::mic_stream_to_phone_start(handlers, core::ptr::null_mut()) };
    info!("Microphone start: {}", result as i32);
    result == sys::MicStreamStartResult_MicStreamStartOk
}

/// End the stream, if there is one.
pub fn stop() {
    // SAFETY: argument-less firmware calls.
    unsafe {
        if sys::mic_stream_to_phone_is_active() {
            sys::mic_stream_to_phone_stop();
        }
    }
}

pub fn vibrate() {
    // SAFETY: argument-less firmware call.
    unsafe { sys::vibes_short_pulse() }
}

/// Close the app and go back to the watchface rather than the app menu.
pub fn close_app() {
    // SAFETY: plain firmware calls.
    unsafe {
        sys::exit_reason_set(sys::AppExitReason_APP_EXIT_ACTION_PERFORMED_SUCCESSFULLY);
        sys::window_stack_pop_all(true);
    }
}
