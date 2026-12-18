//! Small system APIs not wrapped by `pebble-sdk`.

use pebble_sdk::sys;

/// Whether Quiet Time is currently active.
pub fn quiet_time_is_active() -> bool {
    // SAFETY: argument-less firmware query.
    unsafe { sys::quiet_time_is_active() }
}

/// Vibrate with two short pulses.
pub fn vibes_double_pulse() {
    // SAFETY: argument-less firmware call.
    unsafe { sys::vibes_double_pulse() }
}
