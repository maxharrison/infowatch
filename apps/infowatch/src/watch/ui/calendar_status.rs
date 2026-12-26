//! Status row above the calendar: quiet-time and Bluetooth icons, the month
//! and year, and the battery widget. emery: the weekday if the calendar does
//! not show it, then the icons, the forecast city and the battery.

use alloc::{boxed::Box, ffi::CString};

use pebble_sdk::{
    APP, GRect, Layer,
    color::{GCOLOR_PICTON_BLUE, GCOLOR_RED, GCOLOR_WHITE},
    fmt, sys,
};

use super::{EMERY, battery, if_color, loading};
use crate::{
    clock, config,
    gfx::{self, Align, Font, Gfx, LazyBitmap, Overflow, Resource},
    global::Global,
    storage, system,
};

const PADDING: i16 = 4;
const MONTH_FONT_OFFSET: i16 = 7;
const ICON_SIZE: i16 = 10;
const DATE_FONT: Font = if EMERY { Font::Gothic18Bold } else { Font::Gothic18 };
const CITY_FONT: Font = Font::Gothic18Bold;
/// emery: top of the row's text, lined up with the icons.
const EMERY_TEXT_Y: i16 = -4;
/// Total width of the battery widget, including its percentage.
const BATTERY_W: i16 = if EMERY { 60 } else { 54 };

struct State {
    layer: Layer,
    date: CString,
    date_content: DateText,
    mute: LazyBitmap,
    bt: LazyBitmap,
    bt_disconnect: LazyBitmap,
    unsubscribe: Box<dyn FnOnce()>,
}

static STATE: Global<State> = Global::new();

fn icon_y(bounds_h: i16) -> i16 {
    // emery: centred on the text, which sits above the middle of the row.
    if EMERY { (bounds_h - ICON_SIZE) / 2 - 2 } else { 0 }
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

    STATE.with(|s| {
        s.mute.keep_if(show_qt);
        s.bt.keep_if(show_bt);
        s.bt_disconnect.keep_if(show_bt_disconnect);

        // Icons fill from the left. emery: they follow the date.
        let mut icon_x = PADDING;
        gfx.set_text_color(GCOLOR_WHITE);
        if EMERY {
            let size = gfx::text_size(&s.date, DATE_FONT, bounds, Overflow::Fill, Align::Left);
            gfx.draw_text(
                &s.date,
                DATE_FONT,
                GRect::new(PADDING, EMERY_TEXT_Y, size.w, bounds.size.h),
                Overflow::Fill,
                Align::Left,
            );
            if size.w > 0 {
                icon_x += size.w + PADDING;
            }
        } else {
            let rect = GRect::new(0, -MONTH_FONT_OFFSET, bounds.size.w, 25);
            gfx.draw_text(&s.date, DATE_FONT, rect, Overflow::Fill, Align::Center);
        }

        if show_qt && let Some(icon) = s.mute.get() {
            gfx.draw_bitmap_transparent(icon, GRect::new(icon_x, y, ICON_SIZE, ICON_SIZE));
            icon_x += ICON_SIZE + PADDING;
        }
        let bt_icon = if show_bt {
            s.bt.get()
        } else if show_bt_disconnect {
            s.bt_disconnect.get()
        } else {
            None
        };
        if let Some(icon) = bt_icon {
            gfx.draw_bitmap_transparent(icon, GRect::new(icon_x, y, ICON_SIZE, ICON_SIZE));
            icon_x += ICON_SIZE + PADDING;
        }

        if EMERY && loading::has_valid_data() {
            let mut buffer = [0u8; 20];
            let city = storage::city(&mut buffer);
            let right = bounds.size.w - PADDING - battery::width() - PADDING;
            // In the middle of the screen, unless it would run into its neighbours.
            let city_w = gfx::text_size(city, CITY_FONT, bounds, Overflow::Fill, Align::Left).w.min(right - icon_x);
            let city_x = ((bounds.size.w - city_w) / 2).min(right - city_w).max(icon_x);
            gfx.draw_text(
                city,
                CITY_FONT,
                GRect::new(city_x, EMERY_TEXT_Y, city_w, bounds.size.h),
                Overflow::Ellipsis,
                Align::Left,
            );
        }
    });
}

fn on_connection_change(connected: bool) {
    refresh_icons();
    if !connected && config::get().vibe {
        system::vibes_double_pulse();
    }
}

/// What the date in this row says. emery: only what the calendar row below
/// does not already show.
#[derive(Clone, Copy)]
pub enum DateText {
    /// "Jan 2026", or on emery nothing.
    Default,
    /// "Thu", while the calendar shows dates without weekdays.
    Weekday,
    /// "Thu 14", while the calendar is hidden.
    WeekdayAndDay,
}

fn date_text(content: DateText) -> CString {
    let tm = clock::localtime();
    let format = match content {
        DateText::Default if EMERY => return CString::default(),
        DateText::Default => CString::from(c"%b %Y"),
        DateText::Weekday => CString::from(c"%a"),
        DateText::WeekdayAndDay => CString::new(fmt!("%a {}", tm.tm_mday)).unwrap_or_default(),
    };
    let mut buffer = [0u8; 24];
    // SAFETY: the buffer and format are valid and the length bounds writes.
    let len = unsafe { sys::strftime(buffer.as_mut_ptr().cast(), buffer.len() as _, format.as_ptr(), &tm) };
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
        date: date_text(DateText::Default),
        date_content: DateText::Default,
        mute: LazyBitmap::new(Resource::Mute, GCOLOR_WHITE),
        bt: LazyBitmap::new(Resource::BtConnect, if_color(GCOLOR_PICTON_BLUE, GCOLOR_WHITE)),
        bt_disconnect: LazyBitmap::new(Resource::BtDisconnect, if_color(GCOLOR_RED, GCOLOR_WHITE)),
        unsubscribe: Box::new(move || handle.cancel()),
    });
    crate::mem_log!("after_calendar_status_layer_create");
    layer
}

/// Update the date text and redraw.
pub fn refresh() {
    STATE.with(|s| {
        s.date = date_text(s.date_content);
        s.layer.mark_dirty();
    });
}

/// Switch the date to suit what the calendar row shows.
pub fn set_date_content(content: DateText) {
    STATE.with(|s| s.date_content = content);
    refresh();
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
