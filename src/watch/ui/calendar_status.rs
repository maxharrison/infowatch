//! Status row above the calendar: quiet-time and Bluetooth icons, the month
//! and year, and the battery widget.

use alloc::{boxed::Box, ffi::CString};

use pebble_sdk::{
    APP, GRect, Layer,
    color::{GCOLOR_PICTON_BLUE, GCOLOR_RED, GCOLOR_WHITE},
    sys,
};

use super::{EMERY, battery, if_color};
use crate::{
    clock, config,
    gfx::{self, Align, Font, Gfx, LazyBitmap, Overflow, Resource},
    global::Global,
    system,
};

const PADDING: i16 = 4;
const MONTH_FONT_OFFSET: i16 = 7;
const ICON_SIZE: i16 = 10;
const ICON_SLOT_1_X: i16 = PADDING;
const ICON_SLOT_2_X: i16 = PADDING * 2 + ICON_SIZE;
// emery: icons centred in the taller row, bigger month text, and more room for
// the battery percentage.
const MONTH_FONT: Font = if EMERY { Font::Gothic24 } else { Font::Gothic18 };
/// Total width of the battery widget, including its percentage.
const BATTERY_W: i16 = if EMERY { 66 } else { 54 };

struct State {
    layer: Layer,
    month: CString,
    mute: LazyBitmap,
    bt: LazyBitmap,
    bt_disconnect: LazyBitmap,
    unsubscribe: Box<dyn FnOnce()>,
}

static STATE: Global<State> = Global::new();

fn icon_y(bounds_h: i16) -> i16 {
    if EMERY { (bounds_h - ICON_SIZE) / 2 } else { 0 }
}

fn month_rect(bounds: GRect, month: &CString) -> GRect {
    if EMERY {
        // emery: centre on the measured height to suit the taller row.
        let size = gfx::text_size(
            month,
            MONTH_FONT,
            GRect::new(0, 0, bounds.size.w, bounds.size.h),
            Overflow::Fill,
            Align::Center,
        );
        GRect::new(0, (bounds.size.h - size.h) / 2 - 5, bounds.size.w, size.h + 3)
    } else {
        GRect::new(0, -MONTH_FONT_OFFSET, bounds.size.w, 25)
    }
}

fn show_qt_icon() -> bool {
    config::get().show_qt && system::quiet_time_is_active()
}

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let bounds = gfx::layer_bounds(layer);
    let config = config::get();
    let show_qt = show_qt_icon();
    let connected = APP.bluetooth_connection.peek();
    let show_bt = connected && config.show_bt;
    let show_bt_disconnect = !connected && config.show_bt_disconnect;
    let y = icon_y(bounds.size.h);
    let bt_rect = GRect::new(if show_qt { ICON_SLOT_2_X } else { ICON_SLOT_1_X }, y, ICON_SIZE, ICON_SIZE);

    STATE.with(|s| {
        s.mute.keep_if(show_qt);
        s.bt.keep_if(show_bt);
        s.bt_disconnect.keep_if(show_bt_disconnect);

        if show_qt && let Some(icon) = s.mute.get() {
            gfx.draw_bitmap_transparent(icon, GRect::new(ICON_SLOT_1_X, y, ICON_SIZE, ICON_SIZE));
        }
        let bt_icon = if show_bt {
            s.bt.get()
        } else if show_bt_disconnect {
            s.bt_disconnect.get()
        } else {
            None
        };
        if let Some(icon) = bt_icon {
            gfx.draw_bitmap_transparent(icon, bt_rect);
        }

        gfx.set_text_color(GCOLOR_WHITE);
        gfx.draw_text(&s.month, MONTH_FONT, month_rect(bounds, &s.month), Overflow::Fill, Align::Center);
    });
}

fn on_connection_change(connected: bool) {
    refresh_icons();
    if !connected && config::get().vibe {
        system::vibes_double_pulse();
    }
}

/// "Jan 2026" for the current month.
fn month_text() -> CString {
    let tm = clock::localtime();
    let mut buffer = [0u8; 10];
    // SAFETY: the buffer and format are valid and the length bounds writes.
    let len = unsafe { sys::strftime(buffer.as_mut_ptr().cast(), buffer.len() as _, c"%b %Y".as_ptr(), &tm) };
    CString::new(&buffer[..len as usize]).unwrap_or_default()
}

pub fn create(frame: GRect) -> Layer {
    let mut layer = gfx::custom_layer(frame, update);
    let bounds = layer.get_bounds();
    let handle = APP.bluetooth_connection.subscribe(on_connection_change);
    let mut battery_layer =
        battery::create(GRect::new(bounds.size.w - BATTERY_W - PADDING, 0, BATTERY_W, bounds.size.h));
    layer.add_child(&mut battery_layer);
    STATE.set(State {
        layer: layer.clone(),
        month: month_text(),
        mute: LazyBitmap::new(Resource::Mute, GCOLOR_WHITE),
        bt: LazyBitmap::new(Resource::BtConnect, if_color(GCOLOR_PICTON_BLUE, GCOLOR_WHITE)),
        bt_disconnect: LazyBitmap::new(Resource::BtDisconnect, if_color(GCOLOR_RED, GCOLOR_WHITE)),
        unsubscribe: Box::new(move || handle.cancel()),
    });
    crate::mem_log!("after_calendar_status_layer_create");
    layer
}

/// Update the month text and redraw.
pub fn refresh() {
    STATE.with(|s| {
        s.month = month_text();
        s.layer.mark_dirty();
    });
}

/// Redraw the quiet-time and Bluetooth icons.
pub fn refresh_icons() {
    STATE.with(|s| s.layer.mark_dirty());
}

/// Destroy the row; `battery::destroy` is called separately by the window.
pub fn destroy() {
    if let Some(state) = STATE.take() {
        (state.unsubscribe)();
    }
}
