//! "No data :(" panel covering the weather area until fresh data arrives.

use pebble_sdk::{
    GRect, Layer, TextAlignment, TextLayer,
    color::{GCOLOR_BLACK, GCOLOR_CLEAR, GCOLOR_WHITE},
    sys,
};

use crate::{
    clock,
    gfx::{self, Font, Gfx},
    global::Global,
    storage,
};

/// Forecasts older than this are treated as missing.
const MAX_FORECAST_AGE_SECONDS: sys::time_t = 60 * 60 * 12;

struct State {
    layer: Layer,
    _text: TextLayer,
}

static STATE: Global<State> = Global::new();

/// Whether the stored forecast is recent enough to show.
pub fn has_valid_data() -> bool {
    clock::now() - storage::forecast_start() <= MAX_FORECAST_AGE_SECONDS
}

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let bounds = gfx::layer_bounds(layer);
    // Black out the weather components.
    gfx.set_fill_color(GCOLOR_BLACK);
    gfx.fill_rect(GRect::new(0, 0, bounds.size.w, bounds.size.h));
}

pub fn create(frame: GRect) -> Layer {
    let mut layer = gfx::custom_layer(frame, update);
    let (w, h) = (frame.size.w, frame.size.h);
    let mut text = TextLayer::new(GRect::new(0, h / 3, w, h)).expect("out of memory creating text layer");
    text.set_background_color(GCOLOR_CLEAR);
    text.set_text_color(GCOLOR_WHITE);
    if let Some(font) = Font::Gothic18.system().load() {
        text.set_font(&font);
    }
    text.set_alignment(TextAlignment::Center);
    text.set_text_c_str(c"No data :(");
    layer.add_child(&mut text);
    STATE.set(State { layer: layer.clone(), _text: text });
    crate::mem_log!("after_loading_layer_create");
    layer
}

/// Show the panel only while there is no fresh forecast.
pub fn refresh() {
    let hidden = has_valid_data();
    STATE.with(|state| state.layer.set_hidden(hidden));
}

pub fn destroy() {
    STATE.take();
}
