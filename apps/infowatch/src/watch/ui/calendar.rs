//! One-week calendar strip with today's date highlighted. emery: with the
//! weekday letter above each date, and today as the only colour.

use alloc::ffi::CString;
use core::ffi::CStr;

use pebble_sdk::{
    GColor, GRect, Layer,
    color::{GCOLOR_BLACK, GCOLOR_VIVID_CERULEAN, GCOLOR_WHITE},
    fmt, sys,
};

use super::{COLOR, EMERY};
use crate::{
    clock, config,
    gfx::{self, Align, Font, Gfx, Overflow},
    global::Global,
};

const NUM_WEEKS: i16 = 1;
const DAYS_PER_WEEK: i16 = 7;
const FONT_OFFSET: i16 = 5;
const EMERY_TEXT_SHIFT_Y: i16 = 5;
const EMERY_TEXT_SHIFT_X: i16 = 1;
/// Weekday letters, Monday first to match the strip.
const WEEKDAYS: [&CStr; DAYS_PER_WEEK as usize] = [c"M", c"T", c"W", c"T", c"F", c"S", c"S"];
/// emery: height of the weekday row, and how far its text sits above the cell.
const EMERY_WEEKDAY_H: i16 = 11;
const EMERY_WEEKDAY_SHIFT_Y: i16 = 2;
const EMERY_TODAY_RADIUS: u16 = 4;
const SECONDS_PER_DAY: sys::time_t = 24 * 60 * 60;

// emery: larger date fonts.
const FONT: Font = if EMERY { Font::Gothic24 } else { Font::Gothic18 };
const FONT_BOLD: Font = if EMERY { Font::Gothic24Bold } else { Font::Gothic18Bold };

struct State {
    layer: Layer,
    /// emery: whether the weekday letters are shown above the dates.
    letters: bool,
}

static STATE: Global<State> = Global::new();

/// Cell `i`, derived from column/row boundaries so the seven columns tile the
/// full width and the last one always reaches the right edge.
fn cell_rect(bounds: GRect, i: i16) -> GRect {
    let (col, row) = (i % DAYS_PER_WEEK, i / DAYS_PER_WEEK);
    let (w, h) = (bounds.size.w as i32, bounds.size.h as i32);
    let x0 = (col as i32 * w / DAYS_PER_WEEK as i32) as i16;
    let x1 = ((col as i32 + 1) * w / DAYS_PER_WEEK as i32) as i16;
    let y0 = (row as i32 * h / NUM_WEEKS as i32) as i16;
    let y1 = ((row as i32 + 1) * h / NUM_WEEKS as i32) as i16;
    GRect::new(x0, y0, x1 - x0, y1 - y0)
}

/// `letters_h` is the height the weekday letters take from the top of the cell.
fn text_rect(cell: GRect, letters_h: i16, text: &CString, font: Font) -> GRect {
    if EMERY {
        // emery: centre on the measured glyph height. Two-digit dates starting
        // with "1" are nudged left so they look centred.
        let size =
            gfx::text_size(text, font, GRect::new(0, 0, cell.size.w, cell.size.h), Overflow::Fill, Align::Center);
        let top = cell.origin.y + letters_h + (cell.size.h - letters_h - size.h) / 2 - EMERY_TEXT_SHIFT_Y;
        let bytes = text.as_bytes();
        let shift = if bytes.len() > 1 && bytes[0] == b'1' { EMERY_TEXT_SHIFT_X } else { 0 };
        GRect::new(cell.origin.x - shift, top, cell.size.w, size.h)
    } else {
        GRect::new(cell.origin.x, cell.origin.y - FONT_OFFSET, cell.size.w, cell.size.h + FONT_OFFSET)
    }
}

/// Local time `days` days from today, computed at 05:00 so daylight-saving
/// shifts never move it onto the wrong date.
fn relative_tm(days: i32) -> sys::tm {
    let mut base = clock::localtime();
    base.tm_hour = 5;
    clock::local(clock::mktime(base) + days as sys::time_t * SECONDS_PER_DAY)
}

fn date_color(tm: &sys::tm) -> GColor {
    let config = config::get();
    match tm.tm_wday {
        _ if EMERY => GCOLOR_WHITE,
        0 if COLOR => config.color_sunday,
        6 if COLOR => config.color_saturday,
        _ => GCOLOR_WHITE,
    }
}

/// The configured highlight, or the date's own colour when set to black.
fn today_color() -> GColor {
    if EMERY {
        return GCOLOR_VIVID_CERULEAN;
    }
    if !COLOR {
        return GCOLOR_WHITE;
    }
    let today = config::get().color_today;
    if today == GCOLOR_BLACK { date_color(&relative_tm(0)) } else { today }
}

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let bounds = gfx::layer_bounds(layer);
    let letters = EMERY && STATE.with(|s| s.letters).unwrap_or(true);
    let letters_h = if letters { EMERY_WEEKDAY_H } else { 0 };
    let i_today = config::n_today() as i16;
    let today_color = today_color();

    gfx.set_fill_color(today_color);
    gfx.fill_round_rect(cell_rect(bounds, i_today), if EMERY { EMERY_TODAY_RADIUS } else { 1 });

    for i in 0..NUM_WEEKS * DAYS_PER_WEEK {
        let tm = relative_tm((i - i_today) as i32);
        let is_today = i == i_today;
        let font = if is_today { FONT_BOLD } else { FONT };
        let color = if is_today { GColor::legible_over(today_color) } else { date_color(&tm) };
        let text = CString::new(fmt!("{}", tm.tm_mday)).unwrap_or_default();
        gfx.set_text_color(color);
        let cell = cell_rect(bounds, i);
        gfx.draw_text(&text, font, text_rect(cell, letters_h, &text, font), Overflow::Fill, Align::Center);

        if letters {
            gfx.draw_text(
                WEEKDAYS[(i % DAYS_PER_WEEK) as usize],
                Font::Gothic14,
                GRect::new(cell.origin.x, cell.origin.y - EMERY_WEEKDAY_SHIFT_Y, cell.size.w, 16),
                Overflow::Fill,
                Align::Center,
            );
        }
    }
}

pub fn create(frame: GRect) -> Layer {
    let layer = gfx::custom_layer(frame, update);
    STATE.set(State { layer: layer.clone(), letters: true });
    refresh();
    crate::mem_log!("after_calendar_layer_create");
    layer
}

/// Redraw (today's highlight moves at midnight).
pub fn refresh() {
    STATE.with(|s| s.layer.mark_dirty());
}

/// emery: show or hide the weekday letters.
pub fn set_letters(letters: bool) {
    STATE.with(|s| s.letters = letters);
    refresh();
}

pub fn destroy() {
    STATE.take();
}
