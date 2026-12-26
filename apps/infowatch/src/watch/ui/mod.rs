//! The watchface UI: one window made of the layers below.
//!
//! Layout branches on [`EMERY`] (Pebble Time 2, 200x228) the same way the C
//! app branched on `PBL_PLATFORM_EMERY`; the other branch keeps the original
//! 144x168 layout so more platforms can be re-enabled in package.json.

use pebble_sdk::{GColor, Platform};

pub mod battery;
pub mod calendar;
pub mod calendar_status;
pub mod event;
pub mod forecast;
pub mod loading;
pub mod main_window;
pub mod music;
pub mod second_city;
pub mod time;
pub mod weather_status;

/// Building for Emery (Pebble Time 2).
pub const EMERY: bool = matches!(Platform::current(), Platform::Emery);

/// The target has a colour display (`PBL_COLOR`).
pub const COLOR: bool = Platform::current().has_color();

/// `PBL_IF_COLOR_ELSE`.
pub const fn if_color(color: GColor, bw: GColor) -> GColor {
    if COLOR { color } else { bw }
}
