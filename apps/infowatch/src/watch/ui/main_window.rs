//! The watchface window: lays out the layers and drives the minute tick.

use alloc::boxed::Box;

use pebble_sdk::{APP, GRect, Layer, TimeUnits, Window, color::GCOLOR_BLACK};

use super::calendar_status::DateText;
use super::{
    EMERY, battery, calendar, calendar_status, event, forecast, loading, music, second_city, time, weather_status,
};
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
// emery: while an event is shown, the calendar shrinks to just the dates and
// the event goes between them and the clock.
const EMERY_DATES_Y: i16 = 23;
const EMERY_DATES_HEIGHT: i16 = 21;
const EMERY_EVENT_X: i16 = 5;
const EMERY_EVENT_Y: i16 = 52;
const EMERY_EVENT_HEIGHT: i16 = 19;
// emery: while music plays, the song takes the place of the calendar. An event
// goes below it, and moves the clock down over the readings.
const EMERY_MUSIC_Y: i16 = 25;
const EMERY_MUSIC_EVENT_Y: i16 = 78;
const EMERY_MUSIC_EVENT_TIME_SHIFT: i16 = 27;

/// Hides the window at exit. pebble-sdk does not export its weak window
/// type, so the weak reference lives inside this closure.
static HIDE_WINDOW: Global<Box<dyn FnOnce()>> = Global::new();
/// (year, day of year) at the last tick, to spot day changes.
static LAST_DAY: Global<(i32, i32)> = Global::new();

/// emery: the layers that move when Timeline Quick View covers the bottom of
/// the screen, an event is coming up or music is playing.
struct Movable {
    calendar: Layer,
    /// The calendar's frame while no event is shown.
    calendar_frame: GRect,
    event: Layer,
    event_shown: bool,
    music: Layer,
    /// How far the time row is moved down to fit music and an event.
    time_shift: i16,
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
        let calendar_frame = GRect::new(content_x, calendar_y, content_w, CALENDAR_HEIGHT);
        let mut calendar = calendar::create(calendar_frame);
        let mut event =
            event::create(GRect::new(EMERY_EVENT_X, EMERY_EVENT_Y, w - EMERY_EVENT_X * 2, EMERY_EVENT_HEIGHT));
        let mut music =
            music::create(GRect::new(EMERY_EVENT_X, EMERY_MUSIC_Y, w - EMERY_EVENT_X * 2, music::COVER_SIZE));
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
            &mut event,
            &mut music,
            &mut calendar_status,
            &mut loading,
        ] {
            window.add_child(layer);
        }

        let handle = APP.unobstructed_area.subscribe(move |area: GRect| set_covered(h - area.size.h));
        MOVABLE.set(Movable {
            calendar,
            calendar_frame,
            event,
            event_shown: false,
            music,
            time_shift: 0,
            time_row: [second_city, time],
            below: [weather_status, forecast, loading],
            covered: 0,
            unsubscribe: Box::new(move || handle.cancel()),
        });
        // Quick View can already be up. Measured on a layer at the screen's
        // origin, because older firmware ignores a layer's position.
        let screen = Layer::new(bounds).expect("out of memory creating layer");
        set_covered(h - screen.get_unobstructed_bounds().size.h);
        refresh_top();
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
    refresh_top();
    time::tick();
}

/// emery: show the calendar or the song playing, and the next event, and make
/// them fit. Quick View leaves no room for them, and shows the event itself.
pub fn refresh_top() {
    let coming_up = event::start().is_some();
    let playing = music::playing() && APP.bluetooth_connection.peek();
    let Some((no_calendar, shown, changed)) = MOVABLE.with(|m| {
        let covered = m.covered > 0;
        let song = playing && !covered;
        let shown = coming_up && !covered;
        let dates = GRect::new(m.calendar_frame.origin.x, EMERY_DATES_Y, m.calendar_frame.size.w, EMERY_DATES_HEIGHT);
        m.calendar.set_hidden(covered || song);
        m.calendar.set_frame(if shown { dates } else { m.calendar_frame });
        m.event.set_hidden(!shown);
        let event_y = if song { EMERY_MUSIC_EVENT_Y } else { EMERY_EVENT_Y };
        let mut frame = m.event.get_frame();
        frame.origin.y = event_y;
        m.event.set_frame(frame);
        m.music.set_hidden(!song);

        let crowded = song && shown;
        let [weather_status, ..] = &mut m.below;
        weather_status.set_hidden(crowded);
        let time_shift = if crowded { EMERY_MUSIC_EVENT_TIME_SHIFT } else { 0 };
        for layer in &mut m.time_row {
            let mut frame = layer.get_frame();
            frame.origin.y += time_shift - m.time_shift;
            layer.set_frame(frame);
        }
        m.time_shift = time_shift;

        let changed = m.event_shown != shown;
        m.event_shown = shown;
        (covered || song, shown, changed)
    }) else {
        return;
    };
    calendar::set_letters(!shown);
    calendar_status::set_date_content(match (no_calendar, shown) {
        (true, _) => DateText::WeekdayAndDay,
        (_, true) => DateText::Weekday,
        _ => DateText::Default,
    });
    event::refresh();
    if changed {
        // The graph marks the event too.
        forecast::refresh();
    }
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
    event::destroy();
    music::destroy();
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
    refresh_top();
    loading::refresh();
}
