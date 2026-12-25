//! A second city's time ("BKK" over "07:34") in a strip left of the clock.

use alloc::{ffi::CString, vec::Vec};

use pebble_sdk::{
    GRect, TextAlignment, TextLayer,
    color::{GCOLOR_CLEAR, GCOLOR_WHITE},
    sys,
};

use super::EMERY;
use crate::{
    clock, config,
    gfx::{self, Align, Font, Overflow},
    global::Global,
};

/// Width of the strip. emery: wider, for the larger font on the taller screen.
pub const BLOCK_W: i16 = if EMERY { 60 } else { 44 };
const FONT: Font = if EMERY { Font::Gothic18 } else { Font::Gothic14 };
const MINUTES_PER_DAY: i32 = 24 * 60;

struct State {
    text: TextLayer,
    /// The strip; the text is vertically centred within it.
    frame: GRect,
}

static STATE: Global<State> = Global::new();

pub fn create(frame: GRect) -> TextLayer {
    let mut text = TextLayer::new(frame).expect("out of memory creating text layer");
    text.set_background_color(GCOLOR_CLEAR);
    text.set_text_color(GCOLOR_WHITE);
    text.set_alignment(TextAlignment::Left);
    if let Some(font) = FONT.system().load() {
        text.set_font(&font);
    }
    STATE.set(State { text: text.clone(), frame });
    tick();
    crate::mem_log!("after_second_city_layer_create");
    text
}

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

pub fn tick() {
    let config = config::get();
    STATE.with(|state| {
        state.text.set_hidden(!config.second_city_enabled);
        if !config.second_city_enabled {
            return;
        }

        let time = second_city_time(config.second_city_offset);
        let label = config.second_city_label();
        let mut text: Vec<u8> = Vec::with_capacity(label.len() + 1 + time.as_bytes().len());
        if !label.is_empty() {
            text.extend_from_slice(label);
            text.push(b'\n');
        }
        text.extend_from_slice(time.as_bytes());
        let text = CString::new(text).unwrap_or_default();

        let frame = state.frame;
        let content =
            gfx::text_size(&text, FONT, GRect::new(0, 0, frame.size.w, frame.size.h), Overflow::WordWrap, Align::Left);
        state.text.set_text(text);
        let top = (frame.origin.y + (frame.size.h - content.h) / 2).max(frame.origin.y);
        state.text.set_frame(GRect::new(frame.origin.x, top, frame.size.w, content.h));
    });
}

pub fn refresh() {
    tick();
}

pub fn destroy() {
    STATE.take();
}
