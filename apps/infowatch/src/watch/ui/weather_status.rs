//! Weather status row: current temperature, UV index, city name and the next
//! sunrise/sunset time with an up/down arrow.

use alloc::ffi::CString;

use pebble_sdk::{
    GPoint, GRect, Layer, TextAlignment, TextLayer,
    color::{GCOLOR_CLEAR, GCOLOR_WHITE},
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
const CITY_FONT: Font = if EMERY { Font::Gothic18 } else { Font::Gothic14 };
const SUN_EVENT_FONT: Font = if EMERY { Font::Gothic18 } else { Font::Gothic14 };
const TEMP_FONT: Font = Font::Gothic18;
/// Vertical offset that lines the city/UV/sun text up with the temperature.
const SMALL_TEXT_Y: i16 = if EMERY { -FONT_18_OFFSET } else { -FONT_14_OFFSET };
const ARROW_H: i16 = if EMERY { 10 } else { 8 };
const ARROW_HEAD_H: i16 = if EMERY { 4 } else { 3 };
const ARROW_HEAD_W: i16 = if EMERY { 3 } else { 2 };
const ARROW_W: i16 = if EMERY { 8 } else { 6 };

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
    current_temp: Text,
    city: Text,
    sun_event: Text,
    uv: Text,
    /// Space each item took at the last refresh, for laying out the city.
    frame_curr_temp: GRect,
    frame_sun_event: GRect,
    frame_uv: GRect,
}

static STATE: Global<State> = Global::new();

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    crate::mem_log!("weather_status_update:enter");
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let bounds = gfx::layer_bounds(layer);
    let w = bounds.size.w;
    let angle = if storage::sun_event_start_type() == 0 { (sys::TRIG_MAX_ANGLE / 2) as i32 } else { 0 };
    // emery: lower, to centre the arrow in the taller row.
    let offset = if EMERY { GPoint::new(w - 4, bounds.size.h - ARROW_H / 2 - 4) } else { GPoint::new(w - 4, 6) };
    let mut points = ARROW_POINTS;
    gfx.draw_and_fill_shape(&mut points, angle, offset, GCOLOR_WHITE);
    crate::mem_log!("weather_status_update:exit");
}

pub fn create(frame: GRect) -> Layer {
    let mut layer = gfx::custom_layer(frame, update);
    let w = frame.size.w;
    let mut state = State {
        layer: layer.clone(),
        width: w,
        current_temp: Text::new(GRect::new(MARGIN, -FONT_18_OFFSET, 40, 25), TextAlignment::Left, TEMP_FONT),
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
        uv: Text::new(GRect::new(MARGIN, -FONT_14_OFFSET, 40, 25), TextAlignment::Left, CITY_FONT),
        frame_curr_temp: GRect::new(0, 0, 0, 0),
        frame_sun_event: GRect::new(0, 0, 0, 0),
        frame_uv: GRect::new(0, 0, 0, 0),
    };
    refresh_texts(&mut state);
    layer.add_child(&mut state.city.layer);
    layer.add_child(&mut state.current_temp.layer);
    layer.add_child(&mut state.uv.layer);
    layer.add_child(&mut state.sun_event.layer);
    STATE.set(state);
    crate::mem_log!("after_weather_status_layer_create");
    layer
}

fn measure(text: &CString, font: Font, w: i16, h: i16, align: Align) -> pebble_sdk::GSize {
    gfx::text_size(text, font, GRect::new(0, 0, w, h), Overflow::WordWrap, align)
}

fn refresh_current_temp(state: &mut State) {
    let text = CString::new(fmt!("• {}", config::localize_temp(storage::current_temp()))).unwrap_or_default();
    // Measured in a big box so nothing is clipped, then shrunk to fit.
    let size = measure(&text, TEMP_FONT, 100, 100, Align::Left);
    state.current_temp.layer.set_text(text);
    state.current_temp.set_frame(GRect::new(MARGIN, -FONT_18_OFFSET, size.w, size.h));
    state.frame_curr_temp = GRect::new(0, -FONT_18_OFFSET, size.w + MARGIN, size.h);
}

/// UV reading just right of the temperature; hidden (taking no space) when
/// the provider supplied none (stored value < 0).
fn refresh_uv(state: &mut State) {
    let uv = storage::uv_index();
    let show = uv >= 0;
    state.uv.layer.set_hidden(!show);
    let temp_right = state.frame_curr_temp.origin.x + state.frame_curr_temp.size.w;
    if !show {
        state.frame_uv = GRect::new(temp_right, 0, 0, 0);
        return;
    }
    let text = CString::new(fmt!("UV{}", uv)).unwrap_or_default();
    let size = measure(&text, CITY_FONT, 60, 30, Align::Left);
    state.uv.layer.set_text(text);
    let frame = GRect::new(temp_right + MARGIN, SMALL_TEXT_Y, size.w, size.h);
    state.uv.set_frame(frame);
    state.frame_uv = frame;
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

    let temp_right = state.frame_curr_temp.origin.x + state.frame_curr_temp.size.w;
    let uv_extent =
        if state.frame_uv.size.w > 0 { state.frame_uv.origin.x + state.frame_uv.size.w - temp_right } else { 0 };
    let x = temp_right + uv_extent + MARGIN * 2;
    let offset = if EMERY { FONT_18_OFFSET } else { FONT_14_OFFSET };
    let w = state.width - state.frame_curr_temp.size.w - uv_extent - state.frame_sun_event.size.w - MARGIN * 4;
    state.city.set_frame(GRect::new(x, -offset, w, size.h + offset));
}

fn refresh_texts(state: &mut State) {
    refresh_current_temp(state);
    refresh_uv(state);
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
