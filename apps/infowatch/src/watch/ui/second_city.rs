//! A second city's time ("BKK" over "07:34") left of the clock, the label level
//! with the top of its digits and the time with the bottom.

use alloc::ffi::CString;

use pebble_sdk::{
    GRect, Layer,
    color::{GCOLOR_LIGHT_GRAY, GCOLOR_WHITE},
    sys,
};

use super::EMERY;
use crate::{
    clock,
    config::{self, Config},
    gfx::{self, Align, Font, Gfx, Overflow},
    global::Global,
};

const LABEL_FONT: Font = if EMERY { Font::Gothic18Bold } else { Font::Gothic14 };
const TIME_FONT: Font = if EMERY { Font::Gothic18 } else { Font::Gothic14 };
/// Blank space above the glyphs in the fonts, and the glyph height.
const GLYPH_TOP: i16 = if EMERY { 7 } else { 5 };
const GLYPH_H: i16 = if EMERY { 11 } else { 9 };
const TEXT_H: i16 = 24;
const MINUTES_PER_DAY: i32 = 24 * 60;

struct State {
    layer: Layer,
    /// Left edge, and the top and bottom of the main clock's digits.
    x: i16,
    top: i16,
    bottom: i16,
}

static STATE: Global<State> = Global::new();

/// The second city's wall-clock time as a fixed UTC offset from the real
/// UTC epoch, independent of the phone's timezone (and of fixtures).
fn second_city_time(offset_minutes: i16) -> CString {
    let shifted = clock::utc_now() as i32 + offset_minutes as i32 * 60;
    let minute_of_day = (shifted / 60).rem_euclid(MINUTES_PER_DAY);
    // SAFETY: tm is plain old data; all-zero is a valid value.
    let mut tm: sys::tm = unsafe { core::mem::zeroed() };
    tm.tm_hour = minute_of_day / 60;
    tm.tm_min = minute_of_day % 60;
    // Same formatter as the main clock, so the leading-zero setting matches.
    config::format_time(&tm)
}

fn label(config: &Config) -> CString {
    CString::new(config.second_city_label()).unwrap_or_default()
}

/// Width of the label and time, or `None` when the second city is off.
pub fn width() -> Option<i16> {
    let config = config::get();
    let measure =
        |text: &CString, font| gfx::text_size(text, font, GRect::new(0, 0, 200, TEXT_H), Overflow::Fill, Align::Left).w;
    config.second_city_enabled.then(|| {
        measure(&label(&config), LABEL_FONT).max(measure(&second_city_time(config.second_city_offset), TIME_FONT))
    })
}

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let config = config::get();
    if !config.second_city_enabled {
        return;
    }
    let w = gfx::layer_bounds(layer).size.w;
    STATE.with(|s| {
        let rect = |y| GRect::new(s.x, y - GLYPH_TOP, w - s.x, TEXT_H);
        gfx.set_text_color(if EMERY { GCOLOR_LIGHT_GRAY } else { GCOLOR_WHITE });
        gfx.draw_text(&label(&config), LABEL_FONT, rect(s.top), Overflow::Fill, Align::Left);
        gfx.set_text_color(GCOLOR_WHITE);
        let time = second_city_time(config.second_city_offset);
        gfx.draw_text(&time, TIME_FONT, rect(s.bottom - GLYPH_H), Overflow::Fill, Align::Left);
    });
}

pub fn create(frame: GRect) -> Layer {
    let layer = gfx::custom_layer(frame, update);
    STATE.set(State { layer: layer.clone(), x: 0, top: 0, bottom: 0 });
    crate::mem_log!("after_second_city_layer_create");
    layer
}

/// Move beside the main clock and redraw with the current time and settings.
pub fn place(x: i16, top: i16, bottom: i16) {
    STATE.with(|s| {
        (s.x, s.top, s.bottom) = (x, top, bottom);
        s.layer.mark_dirty();
    });
}

pub fn destroy() {
    STATE.take();
}
