//! emery: a bar with the next calendar event, shown between the dates and the
//! clock while an event is coming up.

use alloc::ffi::CString;

use pebble_sdk::{
    GRect, Layer,
    color::{GCOLOR_BLACK, GCOLOR_VIVID_CERULEAN},
    fmt, sys,
};

use crate::{
    clock, config,
    gfx::{self, Align, Font, Gfx, Overflow},
    global::Global,
    storage,
};

/// How far ahead an event can be and still show.
const MAX_AHEAD_SECONDS: sys::time_t = 12 * 60 * 60;
const RADIUS: u16 = 4;
const PADDING: i16 = 6;
const TEXT_Y: i16 = -3;
const TEXT_H: i16 = 24;

static LAYER: Global<Layer> = Global::new();

/// Start of the next event, if it is soon enough to show.
pub fn start() -> Option<sys::time_t> {
    let start = storage::event_start();
    let ahead = start - clock::now();
    (ahead > 0 && ahead <= MAX_AHEAD_SECONDS).then_some(start)
}

/// "25m" within the hour, then the nearest hour as "2h".
fn countdown(start: sys::time_t) -> CString {
    let minutes = (start - clock::now() + 59) / 60;
    let text = if minutes < 60 { fmt!("{}m", minutes) } else { fmt!("{}h", (minutes + 30) / 60) };
    CString::new(text).unwrap_or_default()
}

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let Some(start) = start() else { return };
    let bounds = gfx::layer_bounds(layer);
    let width = |text: &CString, font| {
        gfx::text_size(text, font, GRect::new(0, 0, bounds.size.w, TEXT_H), Overflow::Fill, Align::Left).w
    };

    gfx.set_fill_color(GCOLOR_VIVID_CERULEAN);
    gfx.fill_round_rect(bounds, RADIUS);
    gfx.set_text_color(GCOLOR_BLACK);

    let time = config::format_time(&clock::local(start));
    let time_w = width(&time, Font::Gothic18Bold);
    let countdown = countdown(start);
    let countdown_x = bounds.size.w - PADDING - width(&countdown, Font::Gothic18);
    let name_x = PADDING + time_w + PADDING;
    let mut buffer = [0u8; storage::EVENT_NAME_SIZE];
    let name = storage::event_name(&mut buffer);
    for (text, font, x, right) in [
        (time.as_c_str(), Font::Gothic18Bold, PADDING, name_x),
        (name, Font::Gothic18Bold, name_x, countdown_x - PADDING),
        (countdown.as_c_str(), Font::Gothic18, countdown_x, bounds.size.w),
    ] {
        gfx.draw_text(text, font, GRect::new(x, TEXT_Y, right - x, TEXT_H), Overflow::Ellipsis, Align::Left);
    }
}

pub fn create(frame: GRect) -> Layer {
    let layer = gfx::custom_layer(frame, update);
    LAYER.set(layer.clone());
    layer
}

/// Redraw (the countdown changes every minute).
pub fn refresh() {
    LAYER.with(|layer| layer.mark_dirty());
}

pub fn destroy() {
    LAYER.take();
}
