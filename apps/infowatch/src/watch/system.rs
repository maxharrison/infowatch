//! Small system APIs not wrapped by `pebble-sdk`.

use pebble_sdk::sys;

/// Whether Quiet Time is currently active.
pub fn quiet_time_is_active() -> bool {
    // SAFETY: argument-less firmware query.
    unsafe { sys::quiet_time_is_active() }
}

/// Latest heart rate in beats per minute, if the watch has a recent one and
/// the user lets this app read it.
pub fn heart_rate() -> Option<i32> {
    // SAFETY: firmware query without pointers; returns 0 when unknown.
    let bpm = unsafe { sys::health_service_peek_current_value(sys::HealthMetric_HealthMetricHeartRateBPM) };
    (bpm > 0).then_some(bpm)
}

/// Vibrate with two short pulses.
pub fn vibes_double_pulse() {
    // SAFETY: argument-less firmware call.
    unsafe { sys::vibes_double_pulse() }
}
