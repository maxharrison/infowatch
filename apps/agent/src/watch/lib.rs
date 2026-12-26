//! Agent: records a question as soon as it opens, and hands the audio to the
//! phone (src/pkjs), which uploads it to the user's server.

#![no_std]
#![no_main]

extern crate alloc;

use pebble_sdk::{APP, MallocAllocator};

mod global;
mod message;
mod mic;
mod ui;

#[global_allocator]
static ALLOCATOR: MallocAllocator = MallocAllocator;

#[unsafe(no_mangle)]
fn main() -> i32 {
    message::init();
    ui::create();
    APP.event_loop();
    mic::stop();
    0
}
