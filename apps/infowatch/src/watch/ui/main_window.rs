//! The watchface window: lays out the layers and drives the minute tick.

use alloc::boxed::Box;

use pebble_sdk::{APP, GRect, Layer, TimeUnits, Window, color::GCOLOR_BLACK};

use super::{EMERY, battery, calendar, calendar_status, forecast, loading, second_city, time, weather_status};
use crate::{clock, global::Global, message};

const FORECAST_HEIGHT: i16 = 51;
// emery: tall enough not to clip the tail of the "Q" in "AQ".
const WEATHER_STATUS_HEIGHT: i16 = if EMERY { 18 } else { 14 };
const TIME_HEIGHT: i16 = 45;

const EMERY_WINDOW_PAD_X: i16 = 2;
const EMERY_WINDOW_PAD_TOP: i16 = 2;
/// emery: gap between the readings row and the graph.
const EMERY_FORECAST_GAP: i16 = 1;
const EMERY_FORECAST_HEIGHT: i16 = 80;

// emery: taller status row for the larger text, and room for weekday letters
// above the dates. The calendar shows a single week, so its height is fixed.
const CALENDAR_STATUS_HEIGHT: i16 = if EMERY { 22 } else { 13 };
const CALENDAR_HEIGHT: i16 = if EMERY { 38 } else { 20 };

/// Hides the window at exit. pebble-sdk does not export its weak window
/// type, so the weak reference lives inside this closure.
static HIDE_WINDOW: Global<Box<dyn FnOnce()>> = Global::new();
/// (year, day of year) at the last tick, to spot day changes.
static LAST_DAY: Global<(i32, i32)> = Global::new();

/// emery: the layers that move when Timeline Quick View covers the bottom of
/// the screen.
struct Movable {
    calendar: Layer,
    /// The second city and the clock, which share the time row.
    time_row: [Layer; 2],
    /// Weather status, forecast and the "No data" panel.
    below: [Layer; 3],
    /// Height currently covered.
    covered: i16,
    unsubscribe: Box<dyn FnOnce()>,
}

static MOVABLE: Global<Movable> = Global::new();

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
        // emery: pad so text is not obscured by the screen edge. The graph
        // runs edge to edge, and the time gets the space the other bands leave.
        let content_x = EMERY_WINDOW_PAD_X;
        let content_y = EMERY_WINDOW_PAD_TOP;
        let content_w = w - EMERY_WINDOW_PAD_X * 2;
        let calendar_y = content_y + CALENDAR_STATUS_HEIGHT;
        let time_y = calendar_y + CALENDAR_HEIGHT;
        let forecast_y = h - EMERY_FORECAST_HEIGHT;
        let weather_status_y = forecast_y - EMERY_FORECAST_GAP - WEATHER_STATUS_HEIGHT;
        let time_h = weather_status_y - time_y;

        let mut forecast = forecast::create(GRect::new(0, forecast_y, w, EMERY_FORECAST_HEIGHT));
        let mut weather_status =
            weather_status::create(GRect::new(content_x, weather_status_y, content_w, WEATHER_STATUS_HEIGHT));
        let time_rect = GRect::new(content_x, time_y, content_w, time_h);
        let mut second_city = second_city::create(time_rect);
        let mut time = time::create(time_rect);
        let mut calendar = calendar::create(GRect::new(content_x, calendar_y, content_w, CALENDAR_HEIGHT));
        // +1 to stop text clipping
        let mut calendar_status =
            calendar_status::create(GRect::new(content_x, content_y, content_w, CALENDAR_STATUS_HEIGHT + 1));
        let mut loading = loading::create(GRect::new(0, weather_status_y, w, h - weather_status_y));
        for layer in [
            &mut forecast,
            &mut weather_status,
            &mut second_city,
            &mut time,
            &mut calendar,
            &mut calendar_status,
            &mut loading,
        ] {
            window.add_child(layer);
        }

        let handle = APP.unobstructed_area.subscribe(move |area: GRect| set_covered(h - area.size.h));
        MOVABLE.set(Movable {
            calendar,
            time_row: [second_city, time],
            below: [weather_status, forecast, loading],
            covered: 0,
            unsubscribe: Box::new(move || handle.cancel()),
        });
        // Quick View can already be up. Measured on a layer at the screen's
        // origin, because older firmware ignores a layer's position.
        let screen = Layer::new(bounds).expect("out of memory creating layer");
        set_covered(h - screen.get_unobstructed_bounds().size.h);
    } else {
        let forecast_y = h - FORECAST_HEIGHT;
        let weather_status_y = forecast_y - WEATHER_STATUS_HEIGHT;
        let time_y = weather_status_y - TIME_HEIGHT;

        window.add_child(&mut forecast::create(GRect::new(0, forecast_y, w, FORECAST_HEIGHT)));
        window.add_child(&mut weather_status::create(GRect::new(0, weather_status_y, w, WEATHER_STATUS_HEIGHT)));
        window.add_child(&mut second_city::create(GRect::new(0, time_y, w, TIME_HEIGHT)));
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

/// emery: make room for an overlay covering the bottom `covered` pixels by
/// hiding the calendar and shrinking the time row.
fn set_covered(covered: i16) {
    let change = MOVABLE.with(|m| {
        let change = covered - m.covered;
        m.covered = covered;
        change
    });
    let Some(change) = change.filter(|&change| change != 0) else { return };
    // Only two states: nothing covered, or the whole overlay.
    let calendar_change = if covered > 0 { CALENDAR_HEIGHT } else { -CALENDAR_HEIGHT };
    // Evens out the gaps around the clock in the tighter layout.
    let nudge = if covered > 0 { 3 } else { -3 };
    MOVABLE.with(|m| {
        m.calendar.set_hidden(covered > 0);
        for layer in &mut m.time_row {
            let mut frame = layer.get_frame();
            frame.origin.y -= calendar_change + nudge;
            frame.size.h -= change - calendar_change;
            layer.set_frame(frame);
        }
        for layer in &mut m.below {
            let mut frame = layer.get_frame();
            frame.origin.y -= change;
            layer.set_frame(frame);
        }
    });
    calendar_status::set_calendar_hidden(covered > 0);
    time::tick();
}

fn unload() {
    crate::mem_log!("before_window_unload");
    if let Some(movable) = MOVABLE.take() {
        (movable.unsubscribe)();
    }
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
    // The heart rate comes from the watch, so it changes between fetches.
    weather_status::refresh();
    loading::refresh();
}
