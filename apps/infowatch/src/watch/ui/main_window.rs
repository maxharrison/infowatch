//! The watchface window: lays out the layers and drives the minute tick.

use alloc::boxed::Box;

use pebble_sdk::{APP, GRect, TimeUnits, Window, color::GCOLOR_BLACK};

use super::{EMERY, battery, calendar, calendar_status, forecast, loading, second_city, time, weather_status};
use crate::{clock, global::Global, message};

const FORECAST_HEIGHT: i16 = 51;
const WEATHER_STATUS_HEIGHT: i16 = 14;
const TIME_HEIGHT: i16 = 45;

const EMERY_WINDOW_PAD_X: i16 = 2;
const EMERY_WINDOW_PAD_TOP: i16 = 2;
const EMERY_WINDOW_PAD_BOTTOM: i16 = 4;

// emery: taller status row for the larger month text and icons. The calendar
// shows a single week, so its height is one fixed row.
const CALENDAR_STATUS_HEIGHT: i16 = if EMERY { 20 } else { 13 };
const CALENDAR_HEIGHT: i16 = if EMERY { 30 } else { 20 };

/// Hides the window at exit. pebble-sdk does not export its weak window
/// type, so the weak reference lives inside this closure.
static HIDE_WINDOW: Global<Box<dyn FnOnce()>> = Global::new();
/// (year, day of year) at the last tick, to spot day changes.
static LAST_DAY: Global<(i32, i32)> = Global::new();

/// Create the window, subscribe to minute ticks and show it.
pub fn create() {
    let window = Window::new().expect("out of memory creating window");
    let weak = window.downgrade();
    HIDE_WINDOW.set(Box::new(move || {
        if let Some(mut window) = weak.upgrade() {
            APP.hide_immediate(&mut window);
        }
    }));

    let weak = window.downgrade();
    window.set_load_handler(move || {
        if let Some(mut window) = weak.upgrade() {
            load(&mut window);
        }
    });
    let mut window = window;
    window.set_unload_handler(unload);

    let today = clock::localtime();
    LAST_DAY.set((today.tm_year, today.tm_yday));
    APP.set_tick_handler(TimeUnits::Minute | TimeUnits::Day, minute_tick);

    APP.show(window);
    time::refresh();
}

/// Rebuild everything that depends on settings.
pub fn refresh() {
    time::refresh();
    second_city::refresh();
    weather_status::refresh();
    forecast::refresh();
    calendar::refresh();
    calendar_status::refresh();
}

/// Take the window down (unloading its layers) at app exit.
pub fn destroy() {
    APP.clear_tick_handler();
    if let Some(hide) = HIDE_WINDOW.take() {
        hide();
    }
}

fn load(window: &mut Window) {
    window.set_background_color(GCOLOR_BLACK);
    let bounds = window.get_bounds();
    let (w, h) = (bounds.size.w, bounds.size.h);

    if EMERY {
        // emery: pad so content is not obscured by the screen edge, and split
        // the space left by the fixed-height bands between the time and the
        // forecast using their legacy weights.
        let content_x = EMERY_WINDOW_PAD_X;
        let content_y = EMERY_WINDOW_PAD_TOP;
        let content_w = w - EMERY_WINDOW_PAD_X * 2;
        let forecast_w = w - content_x;
        let content_h = h
            - EMERY_WINDOW_PAD_TOP
            - EMERY_WINDOW_PAD_BOTTOM
            - CALENDAR_STATUS_HEIGHT
            - CALENDAR_HEIGHT
            - WEATHER_STATUS_HEIGHT;
        let time_h = (content_h * TIME_HEIGHT) / (TIME_HEIGHT + FORECAST_HEIGHT);
        let forecast_h = content_h - time_h;
        let calendar_y = content_y + CALENDAR_STATUS_HEIGHT;
        let time_y = calendar_y + CALENDAR_HEIGHT;
        let weather_status_y = time_y + time_h;
        let forecast_y = weather_status_y + WEATHER_STATUS_HEIGHT;

        window.add_child(&mut forecast::create(GRect::new(content_x, forecast_y, forecast_w, forecast_h)));
        window.add_child(&mut weather_status::create(GRect::new(
            content_x,
            weather_status_y,
            content_w,
            WEATHER_STATUS_HEIGHT,
        )));
        // Second-city block: a fixed strip on the left of the time row.
        window.add_child(&mut second_city::create(GRect::new(content_x, time_y, second_city::BLOCK_W, time_h)));
        window.add_child(&mut time::create(GRect::new(content_x, time_y, content_w, time_h)));
        window.add_child(&mut calendar::create(GRect::new(content_x, calendar_y, content_w, CALENDAR_HEIGHT)));
        // +1 to stop text clipping
        window.add_child(&mut calendar_status::create(GRect::new(
            content_x,
            content_y,
            content_w,
            CALENDAR_STATUS_HEIGHT + 1,
        )));
        window.add_child(&mut loading::create(GRect::new(
            content_x,
            weather_status_y,
            content_w,
            h - EMERY_WINDOW_PAD_BOTTOM - weather_status_y,
        )));
    } else {
        let forecast_y = h - FORECAST_HEIGHT;
        let weather_status_y = forecast_y - WEATHER_STATUS_HEIGHT;
        let time_y = weather_status_y - TIME_HEIGHT;

        window.add_child(&mut forecast::create(GRect::new(0, forecast_y, w, FORECAST_HEIGHT)));
        window.add_child(&mut weather_status::create(GRect::new(0, weather_status_y, w, WEATHER_STATUS_HEIGHT)));
        window.add_child(&mut second_city::create(GRect::new(0, time_y, second_city::BLOCK_W, TIME_HEIGHT)));
        window.add_child(&mut time::create(GRect::new(0, time_y, w, TIME_HEIGHT)));
        window.add_child(&mut calendar::create(GRect::new(0, CALENDAR_STATUS_HEIGHT, w, CALENDAR_HEIGHT)));
        window.add_child(&mut calendar_status::create(GRect::new(0, 0, w, CALENDAR_STATUS_HEIGHT + 1)));
        window.add_child(&mut loading::create(GRect::new(
            0,
            weather_status_y,
            w,
            FORECAST_HEIGHT + WEATHER_STATUS_HEIGHT,
        )));
    }

    loading::refresh();
    message::send_startup_state(loading::has_valid_data());
    crate::mem_log!("after_window_load");
}

fn unload() {
    crate::mem_log!("before_window_unload");
    time::destroy();
    second_city::destroy();
    weather_status::destroy();
    forecast::destroy();
    calendar::destroy();
    battery::destroy();
    calendar_status::destroy();
    loading::destroy();
    crate::mem_log!("after_window_unload");
}

fn minute_tick() {
    time::tick();
    second_city::tick();
    // Compare dates rather than watching for midnight: emulator time jumps
    // can change the date without passing through hour 0.
    let now = clock::localtime();
    let today = (now.tm_year, now.tm_yday);
    if LAST_DAY.get() != Some(today) {
        LAST_DAY.set(today);
        calendar::refresh();
        calendar_status::refresh();
    }
    calendar_status::refresh_icons();
    loading::refresh();
}
