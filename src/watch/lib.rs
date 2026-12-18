//! InfoWatch watch-side app: a Pebble watchface showing the time, a one-week
//! calendar, battery/connection status and a weather forecast graph fed by
//! the PebbleKit JS companion (src/pkjs).
//!
//! Built on the `pebble-sdk` crate. The few Pebble APIs it does not wrap yet
//! (GPath, text measurement, bitmap palettes, quiet time, vibes) are wrapped
//! in [`gfx`] and [`system`] so the rest of the app stays safe Rust.

#![no_std]
#![no_main]
// `time_t` is `i32` on Pebble; the casts keep the code correct if it widens.
#![allow(clippy::unnecessary_cast)]

extern crate alloc;

use pebble_sdk::{self as _, APP, MallocAllocator};

mod clock;
mod config;
mod gfx;
mod global;
mod mem_log;
mod message;
mod storage;
mod system;
mod ui;

#[global_allocator]
static ALLOCATOR: MallocAllocator = MallocAllocator;

#[unsafe(no_mangle)]
fn main() -> i32 {
    mem_log!("boot");
    message::init();
    storage::init();
    config::load();
    ui::main_window::create();
    mem_log!("after_main_window_create");

    APP.event_loop();

    mem_log!("before_teardown");
    ui::main_window::destroy();
    mem_log!("after_teardown");
    0
}
