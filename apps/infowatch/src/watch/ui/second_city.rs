//! A second city's time ("BKK" over "07:34") in a strip left of the clock.

use alloc::ffi::CString;

use pebble_sdk::{
    GRect, Layer,
    color::{GCOLOR_LIGHT_GRAY, GCOLOR_WHITE},
    sys,
};

use super::EMERY;
use crate::{
    clock, config,
    gfx::{self, Align, Font, Gfx, Overflow},
    global::Global,
};

/// Width of the strip. emery: wider, for the larger font on the taller screen.
pub const BLOCK_W: i16 = if EMERY { 60 } else { 44 };
const LABEL_FONT: Font = if EMERY { Font::Gothic18Bold } else { Font::Gothic14 };
const TIME_FONT: Font = if EMERY { Font::Gothic18 } else { Font::Gothic14 };
const LINE_H: i16 = if EMERY { 18 } else { 14 };
/// Blank space above the glyphs, taken off so the lines look centred.
const FONT_OFFSET: i16 = 3;
const PADDING: i16 = if EMERY { 4 } else { 0 };
const MINUTES_PER_DAY: i32 = 24 * 60;

static LAYER: Global<Layer> = Global::new();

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

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let config = config::get();
    if !config.second_city_enabled {
        return;
    }
    let bounds = gfx::layer_bounds(layer);
    let label = CString::new(config.second_city_label()).unwrap_or_default();
    let lines = if label.is_empty() { 1 } else { 2 };
    let mut rect = GRect::new(
        PADDING,
        (bounds.size.h - LINE_H * lines) / 2 - FONT_OFFSET,
        bounds.size.w - PADDING,
        LINE_H + FONT_OFFSET * 2,
    );

    if !label.is_empty() {
        gfx.set_text_color(if EMERY { GCOLOR_LIGHT_GRAY } else { GCOLOR_WHITE });
        gfx.draw_text(&label, LABEL_FONT, rect, Overflow::Fill, Align::Left);
        rect.origin.y += LINE_H;
    }
    gfx.set_text_color(GCOLOR_WHITE);
    gfx.draw_text(&second_city_time(config.second_city_offset), TIME_FONT, rect, Overflow::Fill, Align::Left);
}

pub fn create(frame: GRect) -> Layer {
    let layer = gfx::custom_layer(frame, update);
    LAYER.set(layer.clone());
    crate::mem_log!("after_second_city_layer_create");
    layer
}

/// Redraw with the current time and settings.
pub fn refresh() {
    LAYER.with(|layer| layer.mark_dirty());
}

pub fn destroy() {
    LAYER.take();
}
