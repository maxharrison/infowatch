//! Weather status row: UV index, air quality index, heart rate (emery only),
//! city name and the next
//! sunrise/sunset time with an up/down arrow. (The current temperature is
//! drawn in the forecast graph.) emery: each reading has a coloured dot, and
//! the city is in the status row instead.

use alloc::ffi::CString;

use pebble_sdk::{
    GPoint, GRect, GSize, Layer, TextAlignment, TextLayer,
    color::{GCOLOR_CHROME_YELLOW, GCOLOR_CLEAR, GCOLOR_RED, GCOLOR_VIVID_CERULEAN, GCOLOR_WHITE},
    fmt, sys,
};

use super::EMERY;
use crate::{
    clock, config,
    gfx::{self, Align, Font, Gfx, Overflow},
    global::Global,
    storage, system,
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
/// Width a reading's dot or heart takes up before its text.
const ICON_W: i16 = if EMERY { DOT_R * 2 + DOT_GAP } else { 0 };
const READING_GAP: i16 = if EMERY { 10 } else { MARGIN };
const MIN_READING_GAP: i16 = 4;
const READINGS_LEFT: i16 = if EMERY { MARGIN * 2 } else { MARGIN };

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
    shown: bool,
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
        Self { layer, frame, shown: false }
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
    heart_rate: Text,
    city: Text,
    sun_event: Text,
    /// x just past the readings, for laying out the city.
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
            let icon_center = |text: &Text| GPoint::new(text.frame.origin.x - DOT_GAP - DOT_R, DOT_Y);
            for (text, color) in [(&s.uv, GCOLOR_CHROME_YELLOW), (&s.air_quality, GCOLOR_VIVID_CERULEAN)] {
                if text.shown {
                    gfx.set_fill_color(color);
                    gfx.fill_circle(icon_center(text), DOT_R as u16);
                }
            }
            if s.heart_rate.shown {
                draw_heart(&mut gfx, icon_center(&s.heart_rate));
            }
        });
    }
    crate::mem_log!("weather_status_update:exit");
}

/// emery: a heart the size of the other readings' dots.
fn draw_heart(gfx: &mut Gfx, center: GPoint) {
    let GPoint { x, y } = center;
    gfx.set_fill_color(GCOLOR_RED);
    gfx.fill_circle(GPoint::new(x - 2, y - 1), 2);
    gfx.fill_circle(GPoint::new(x + 2, y - 1), 2);
    gfx.fill_polygon(&mut [GPoint::new(x - 4, y), GPoint::new(x + 4, y), GPoint::new(x, y + 4)]);
}

pub fn create(frame: GRect) -> Layer {
    let mut layer = gfx::custom_layer(frame, update);
    let w = frame.size.w;
    let mut state = State {
        layer: layer.clone(),
        width: w,
        uv: Text::new(GRect::new(MARGIN, SMALL_TEXT_Y, 40, 25), TextAlignment::Left, CITY_FONT),
        air_quality: Text::new(GRect::new(MARGIN, SMALL_TEXT_Y, 40, 25), TextAlignment::Left, CITY_FONT),
        heart_rate: Text::new(GRect::new(MARGIN, SMALL_TEXT_Y, 40, 25), TextAlignment::Left, CITY_FONT),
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
    if EMERY {
        layer.add_child(&mut state.heart_rate.layer);
    }
    layer.add_child(&mut state.sun_event.layer);
    STATE.set(state);
    crate::mem_log!("after_weather_status_layer_create");
    layer
}

fn measure(text: &CString, font: Font, w: i16, h: i16, align: Align) -> GSize {
    gfx::text_size(text, font, GRect::new(0, 0, w, h), Overflow::WordWrap, align)
}

/// UV, air quality and heart rate readings, left to right from the row's left
/// edge. Readings without a value are hidden.
fn refresh_readings(state: &mut State) {
    // When they would run into the sun event, first close up the gaps, then
    // drop the space after each label.
    if !EMERY || !lay_out_readings(state, " ") {
        lay_out_readings(state, "");
    }
}

/// Place the readings with `space` after each label. Returns whether they fit.
fn lay_out_readings(state: &mut State, space: &str) -> bool {
    let known = |value: i32| (value >= 0).then_some(value);
    let heart_rate = if EMERY { system::heart_rate() } else { None };
    let mut readings = [
        (&mut state.uv, known(storage::uv_index()).map(|v| fmt!("UV{}{}", space, v))),
        (&mut state.air_quality, known(storage::air_quality()).map(|v| fmt!("AQ{}{}", space, v))),
        (&mut state.heart_rate, heart_rate.map(|v| fmt!("{}", v))),
    ];

    let mut total_w = 0;
    let mut count = 0;
    for (text, content) in &mut readings {
        text.shown = content.is_some();
        text.layer.set_hidden(!text.shown);
        if let Some(content) = content.take() {
            let content = CString::new(content).unwrap_or_default();
            let size = measure(&content, CITY_FONT, 60, 30, Align::Left);
            text.layer.set_text(content);
            // Taller than measured, which would clip the tail of the "Q".
            text.frame.size = GSize::new(size.w, size.h + 4);
            total_w += ICON_W + size.w;
            count += 1;
        }
    }

    let spare = state.frame_sun_event.origin.x - READINGS_LEFT - total_w;
    let gap = (spare / count.max(1)).min(READING_GAP);
    let mut x = READINGS_LEFT;
    for (text, _) in readings {
        if text.shown {
            let size = text.frame.size;
            text.set_frame(GRect::new(x + ICON_W, SMALL_TEXT_Y, size.w, size.h));
            x += ICON_W + size.w + gap;
        }
    }
    state.readings_right = x - gap;
    gap >= MIN_READING_GAP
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
    // The readings fill the space the sun event leaves.
    refresh_sun_event(state);
    refresh_readings(state);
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
