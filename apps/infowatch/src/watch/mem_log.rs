//! Dev-only heap logging, enabled by building with `ENABLE_MEMORY_LOGGING=1`
//! (wscript turns that into the `FCW2_ENABLE_MEMORY_LOGGING` build env var).
//! In normal builds the checks are constant-false and compile away.

/// Whether heap logging was enabled at build time.
pub const ENABLED: bool = option_env!("FCW2_ENABLE_MEMORY_LOGGING").is_some();

/// Current (free, used) heap bytes.
pub fn heap() -> (usize, usize) {
    // SAFETY: plain firmware queries with no arguments.
    unsafe { (pebble_sdk::sys::heap_bytes_free(), pebble_sdk::sys::heap_bytes_used()) }
}

/// Log a one-off heap snapshot as `MEM|<tag>|free=..|used=..`.
#[macro_export]
macro_rules! mem_log {
    ($tag:expr) => {
        if $crate::mem_log::ENABLED {
            let (free, used) = $crate::mem_log::heap();
            pebble_sdk::debug!("MEM|{}|free={}|used={}", $tag, free, used);
        }
    };
}
