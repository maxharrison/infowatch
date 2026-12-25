//! Weather status row: UV index, air quality index, city name and the next
//! sunrise/sunset time with an up/down arrow. (The current temperature is
//! drawn in the forecast graph.) emery: each reading has a coloured dot, and
//! the city is in the status row instead.

use alloc::ffi::CString;

use pebble_sdk::{
    GPoint, GRect, Layer, TextAlignment, TextLayer,
    color::{GCOLOR_CHROME_YELLOW, GCOLOR_CLEAR, GCOLOR_VIVID_CERULEAN, GCOLOR_WHITE},
    fmt, sys,
};

use super::EMERY;
use crate::{
    clock, config,
    gfx::{self, Align, Font, Gfx, Overflow},
    global::Global,
    storage,
};

const FONT_18_OFFSET: i16 = 7;
const FONT_14_OFFSET: i16 = 3;
const CITY_INIT_WIDTH: i16 = 100;
const MARGIN: i16 = 2;

// emery: larger text and arrow.
const CITY_FONT: Font = if EMERY { Font::Gothic18Bold } else { Font::Gothic14 };
const SUN_EVENT_FONT: Font = if EMERY { Font::Gothic18Bold } else { Font::Gothic14 };
/// Vertical offset that lines the row's text up.
const SMALL_TEXT_Y: i16 = if EMERY { -FONT_18_OFFSET } else { -FONT_14_OFFSET };
const ARROW_H: i16 = if EMERY { 10 } else { 8 };
const ARROW_HEAD_H: i16 = if EMERY { 4 } else { 3 };
const ARROW_HEAD_W: i16 = if EMERY { 3 } else { 2 };
const ARROW_W: i16 = if EMERY { 8 } else { 6 };

// emery: dots before the readings.
const DOT_R: i16 = 4;
const DOT_GAP: i16 = 4;
const DOT_Y: i16 = 6;
const READING_GAP: i16 = 10;

/// Downward arrow centred on the origin; rotated 180° to point up.
const ARROW_POINTS: [GPoint; 6] = [
    GPoint::new(0, -ARROW_H / 2),
    GPoint::new(0, ARROW_H / 2 - ARROW_HEAD_H),
    GPoint::new(-ARROW_HEAD_W, ARROW_H / 2 - ARROW_HEAD_H),
    GPoint::new(0, ARROW_H / 2),
    GPoint::new(ARROW_HEAD_W, ARROW_H / 2 - ARROW_HEAD_H),
    GPoint::new(0, ARROW_H / 2 - ARROW_HEAD_H),
];

/// A text layer plus the frame it currently has (TextLayer cannot report it).
struct Text {
    layer: TextLayer,
    frame: GRect,
}

impl Text {
    fn new(frame: GRect, align: TextAlignment, font: Font) -> Self {
        let mut layer = TextLayer::new(frame).expect("out of memory creating text layer");
        layer.set_background_color(GCOLOR_CLEAR);
        layer.set_alignment(align);
        layer.set_text_color(GCOLOR_WHITE);
        if let Some(font) = font.system().load() {
            layer.set_font(&font);
        }
        Self { layer, frame }
    }

    fn set_frame(&mut self, frame: GRect) {
        self.layer.set_frame(frame);
        self.frame = frame;
    }
}

struct State {
    layer: Layer,
    width: i16,
    uv: Text,
    air_quality: Text,
    city: Text,
    sun_event: Text,
    /// x just past the UV and air quality readings, for laying out the city.
    readings_right: i16,
    /// Space the sun event took at the last refresh.
    frame_sun_event: GRect,
}

static STATE: Global<State> = Global::new();

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    crate::mem_log!("weather_status_update:enter");
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let bounds = gfx::layer_bounds(layer);
    let w = bounds.size.w;
    let angle = if storage::sun_event_start_type() == 0 { (sys::TRIG_MAX_ANGLE / 2) as i32 } else { 0 };
    let offset = GPoint::new(w - 4, if EMERY { 5 } else { 6 });
    let mut points = ARROW_POINTS;
    gfx.draw_and_fill_shape(&mut points, angle, offset, if EMERY { GCOLOR_CHROME_YELLOW } else { GCOLOR_WHITE });
    if EMERY {
        STATE.with(|s| {
            for (text, value, color) in [
                (&s.uv, storage::uv_index(), GCOLOR_CHROME_YELLOW),
                (&s.air_quality, storage::air_quality(), GCOLOR_VIVID_CERULEAN),
            ] {
                if value >= 0 {
                    gfx.set_fill_color(color);
                    gfx.fill_circle(GPoint::new(text.frame.origin.x - DOT_GAP - DOT_R, DOT_Y), DOT_R as u16);
                }
            }
        });
    }
    crate::mem_log!("weather_status_update:exit");
}

pub fn create(frame: GRect) -> Layer {
    let mut layer = gfx::custom_layer(frame, update);
    let w = frame.size.w;
    let mut state = State {
        layer: layer.clone(),
        width: w,
        uv: Text::new(GRect::new(MARGIN, SMALL_TEXT_Y, 40, 25), TextAlignment::Left, CITY_FONT),
        air_quality: Text::new(GRect::new(MARGIN, SMALL_TEXT_Y, 40, 25), TextAlignment::Left, CITY_FONT),
        city: Text::new(
            GRect::new(w / 2 - CITY_INIT_WIDTH / 2, -FONT_14_OFFSET, CITY_INIT_WIDTH, 25),
            TextAlignment::Center,
            CITY_FONT,
        ),
        sun_event: Text::new(
            GRect::new(w - MARGIN - 6 - 40, 4 - FONT_18_OFFSET, 40, 25),
            TextAlignment::Left,
            SUN_EVENT_FONT,
        ),
        readings_right: 0,
        frame_sun_event: GRect::new(0, 0, 0, 0),
    };
    refresh_texts(&mut state);
    if !EMERY {
        layer.add_child(&mut state.city.layer);
    }
    layer.add_child(&mut state.uv.layer);
    layer.add_child(&mut state.air_quality.layer);
    layer.add_child(&mut state.sun_event.layer);
    STATE.set(state);
    crate::mem_log!("after_weather_status_layer_create");
    layer
}

fn measure(text: &CString, font: Font, w: i16, h: i16, align: Align) -> pebble_sdk::GSize {
    gfx::text_size(text, font, GRect::new(0, 0, w, h), Overflow::WordWrap, align)
}

/// A reading such as "UV3" placed at `left`; hidden (taking no space) when
/// the phone supplied none (stored value < 0). Returns its right edge.
fn place_reading(text: &mut Text, label: &str, value: i32, left: i16) -> i16 {
    let show = value >= 0;
    text.layer.set_hidden(!show);
    if !show {
        return left;
    }
    let content = CString::new(fmt!("{}{}{}", label, if EMERY { " " } else { "" }, value)).unwrap_or_default();
    let size = measure(&content, CITY_FONT, 60, 30, Align::Left);
    text.layer.set_text(content);
    let x = match (EMERY, left) {
        (true, 0) => MARGIN * 2 + DOT_R * 2 + DOT_GAP,
        (true, _) => left + READING_GAP + DOT_R * 2 + DOT_GAP,
        (false, _) => left + MARGIN,
    };
    // Taller than measured, which would clip the tail of the "Q".
    text.set_frame(GRect::new(x, SMALL_TEXT_Y, size.w, size.h + 4));
    x + size.w
}

/// UV and air quality readings, left to right from the row's left edge.
fn refresh_readings(state: &mut State) {
    let right = place_reading(&mut state.uv, "UV", storage::uv_index(), 0);
    state.readings_right = place_reading(&mut state.air_quality, "AQ", storage::air_quality(), right);
}

fn refresh_sun_event(state: &mut State) {
    let text = config::format_time(&clock::local(storage::first_sun_event_time()));
    let size = measure(&text, SUN_EVENT_FONT, 100, 100, Align::Left);
    state.sun_event.layer.set_text(text);
    let x = state.width - MARGIN - ARROW_W - size.w;
    state.sun_event.set_frame(GRect::new(x, SMALL_TEXT_Y, size.w + ARROW_W, size.h));
    state.frame_sun_event = GRect::new(x, SMALL_TEXT_Y, size.w + ARROW_W + MARGIN, size.h);
}

/// City name, centred in whatever space the other items leave.
fn refresh_city(state: &mut State) {
    let mut buffer = [0u8; 20];
    let text = CString::from(storage::city(&mut buffer));
    // Measured in the layer's current frame, as text_layer_get_content_size does.
    let size = measure(&text, CITY_FONT, state.city.frame.size.w, state.city.frame.size.h, Align::Center);
    state.city.layer.set_text(text);

    let x = state.readings_right + MARGIN * 2;
    let offset = if EMERY { FONT_18_OFFSET } else { FONT_14_OFFSET };
    let w = state.frame_sun_event.origin.x - x - MARGIN * 2;
    state.city.set_frame(GRect::new(x, -offset, w, size.h + offset));
}

fn refresh_texts(state: &mut State) {
    refresh_readings(state);
    refresh_sun_event(state);
    refresh_city(state);
}

pub fn refresh() {
    STATE.with(|state| {
        state.layer.mark_dirty();
        refresh_texts(state);
    });
    crate::mem_log!("after_weather_refresh");
}

pub fn destroy() {
    STATE.take();
}
