//! Battery widget: percentage, charging bolt and a battery outline filled to
//! the charge level. Lives inside the calendar status row.

use alloc::{boxed::Box, ffi::CString};

use pebble_sdk::{
    APP, BatteryChargeState, GColor, GRect, Layer,
    color::{GCOLOR_GREEN, GCOLOR_RED, GCOLOR_WHITE, GCOLOR_YELLOW},
    fmt, sys,
};

use super::{COLOR, EMERY};
use crate::{
    clock,
    gfx::{self, Align, Font, Gfx, LazyBitmap, Overflow, Resource},
    global::Global,
};

const NUB_W: i16 = 2;
const NUB_H: i16 = 6;
const STROKE: i16 = 1;
const FILL_PADDING: i16 = 1;
const ICON_SPACING: i16 = 3;
const POWER_ICON_W: i16 = 7;
/// Size of the [charge icon][gap][outline][nub] cluster; the percentage is
/// drawn in whatever space is left to its left.
const GFX_W: i16 = 29;
const GFX_H: i16 = 10;
const PERCENT_GAP: i16 = 3;

const PERCENT_FONT: Font = if EMERY { Font::Gothic18Bold } else { Font::Gothic14 };
const PERCENT_TEXT_Y: i16 = if EMERY { -4 } else { -3 };

struct State {
    layer: Layer,
    power_icon: LazyBitmap,
    /// Cancels the battery service subscription (pebble-sdk does not export
    /// its handle type, so it is kept as a closure).
    unsubscribe: Option<Box<dyn FnOnce()>>,
}

static STATE: Global<State> = Global::new();

fn level_color(level: i16) -> GColor {
    if !COLOR {
        GCOLOR_WHITE
    } else if level >= 50 {
        // emery: colour only as a warning.
        if EMERY { GCOLOR_WHITE } else { GCOLOR_GREEN }
    } else if level >= 30 {
        GCOLOR_YELLOW
    } else {
        GCOLOR_RED
    }
}

fn percent_text(level: i16) -> CString {
    CString::new(fmt!("{}", level)).unwrap_or_default()
}

/// Width the widget takes up now, from its right edge.
pub fn width() -> i16 {
    let state = clock::battery_state();
    let text = percent_text(state.charge_percent as i16);
    let text_w = gfx::text_size(&text, PERCENT_FONT, GRect::new(0, 0, 60, 24), Overflow::Fill, Align::Right).w;
    let icon_w = if state.is_charging || state.is_plugged { GFX_W } else { GFX_W - POWER_ICON_W - ICON_SPACING };
    icon_w + PERCENT_GAP + text_w
}

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let bounds = gfx::layer_bounds(layer);
    let (w, h) = (bounds.size.w, bounds.size.h);
    let state = clock::battery_state();
    let level = state.charge_percent as i16;
    let show_power_icon = state.is_charging || state.is_plugged;

    // The graphic is right-aligned and vertically centred. emery: centred on
    // the text, which sits above the middle of the row.
    let gfx_x = w - GFX_W;
    let gfx_y = (h - GFX_H) / 2 - if EMERY { 2 } else { 0 };
    let battery_x = gfx_x + POWER_ICON_W + ICON_SPACING;
    let battery_w = (w - battery_x) - NUB_W;

    // Charge level fill.
    let inset = STROKE + FILL_PADDING;
    let fill_w = battery_w - inset * 2;
    gfx.set_fill_color(level_color(level));
    gfx.fill_rect(GRect::new(battery_x + inset, gfx_y + inset, fill_w * (level + 10) / 110, GFX_H - inset * 2));

    STATE.with(|s| {
        s.power_icon.keep_if(show_power_icon);
        if show_power_icon && let Some(icon) = s.power_icon.get() {
            let size = icon.bounds().size;
            gfx.draw_bitmap_transparent(icon, GRect::new(gfx_x, gfx_y + (GFX_H - size.h) / 2, size.w, size.h));
        }
    });

    // Outline and nub.
    gfx.set_stroke_color(GCOLOR_WHITE);
    gfx.set_stroke_width(STROKE as u8);
    gfx.draw_rect(GRect::new(battery_x, gfx_y, battery_w, GFX_H));
    gfx.draw_rect(GRect::new(battery_x + battery_w - 1, gfx_y + GFX_H / 2 - NUB_H / 2, NUB_W + 1, NUB_H));

    // Percentage snug against the outline, or left of the bolt when charging.
    let percent_right = (if show_power_icon { gfx_x } else { battery_x }) - PERCENT_GAP;
    let text = percent_text(level);
    gfx.set_text_color(GCOLOR_WHITE);
    gfx.draw_text(&text, PERCENT_FONT, GRect::new(0, PERCENT_TEXT_Y, percent_right, h), Overflow::Fill, Align::Right);
}

/// Create the battery layer; the caller adds it to its parent.
pub fn create(frame: GRect) -> Layer {
    let layer = gfx::custom_layer(frame, update);
    let unsubscribe: Option<Box<dyn FnOnce()>> = if clock::battery_is_fixture() {
        None
    } else {
        let handle = APP.battery_state.subscribe(|_: BatteryChargeState| refresh());
        Some(Box::new(move || handle.cancel()))
    };
    STATE.set(State {
        layer: layer.clone(),
        power_icon: LazyBitmap::new(Resource::BatteryCharging, GCOLOR_WHITE),
        unsubscribe,
    });
    crate::mem_log!("after_battery_layer_create");
    layer
}

pub fn refresh() {
    STATE.with(|s| s.layer.mark_dirty());
}

pub fn destroy() {
    if let Some(state) = STATE.take()
        && let Some(unsubscribe) = state.unsubscribe
    {
        unsubscribe();
    }
}
