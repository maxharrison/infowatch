//! The main clock, centred in the time row (as one group with the second
//! city's time when that is shown).

use pebble_sdk::{
    GRect, Layer, TextAlignment, TextLayer,
    color::{GCOLOR_CLEAR, GCOLOR_WHITE},
};

use super::{EMERY, if_color, second_city};
use crate::{
    clock,
    config::{self, TimeFont},
    gfx::{self, Align, Overflow},
    global::Global,
};

/// Approximate blank space above the digits in the time fonts.
const MARGIN_TOP: i16 = 14;
/// emery: extra upward nudge for LECO to keep it optically centred.
const MARGIN_TOP_LECO: i16 = 2;

/// Gap between the second city and the clock.
const SECOND_CITY_GAP: i16 = 12;

struct State {
    container: Layer,
    text: TextLayer,
}

static STATE: Global<State> = Global::new();

pub fn create(frame: GRect) -> Layer {
    let mut container = Layer::new(frame).expect("out of memory creating layer");
    let mut text =
        TextLayer::new(GRect::new(0, 0, frame.size.w, frame.size.h)).expect("out of memory creating text layer");
    text.set_background_color(GCOLOR_CLEAR);
    text.set_text_c_str(c"00:00");
    text.set_alignment(TextAlignment::Left);
    container.add_child(&mut text);
    STATE.set(State { container: container.clone(), text });
    crate::mem_log!("after_time_layer_create");
    container
}

/// Update the time text and re-centre it.
pub fn tick() {
    let config = config::get();
    let time = config::format_time(&clock::localtime());
    let font = config::time_font();
    STATE.with(|state| {
        let bounds = state.container.get_bounds();
        // Measured in the full row, as text_layer_get_content_size would be
        // after resetting the frame to the container.
        let size = gfx::text_size(
            &time,
            font,
            GRect::new(0, 0, bounds.size.w, bounds.size.h),
            Overflow::WordWrap,
            Align::Left,
        );
        state.text.set_text(time);

        // Space the second city takes to the left of the clock.
        let second_city_w = second_city::width().map_or(0, |w| w + SECOND_CITY_GAP);
        let left = ((bounds.size.w - second_city_w - size.w) / 2).max(0);
        let text_h = size.h - MARGIN_TOP;
        let mut text_top = -MARGIN_TOP + (bounds.size.h / 2 - text_h / 2);
        if EMERY && config.time_font == TimeFont::Leco {
            text_top -= MARGIN_TOP_LECO;
        }
        // A very long label gets covered rather than pushing the clock off screen.
        let clock_x = (left + second_city_w).min(bounds.size.w - size.w);
        state.text.set_frame(GRect::new(clock_x, text_top, size.w, size.h));
        second_city::place(left, text_top + MARGIN_TOP, text_top + size.h);
    });
}

/// Apply the font/colour settings, then update the time.
pub fn refresh() {
    let config = config::get();
    STATE.with(|state| {
        if let Some(font) = config::time_font().system().load() {
            state.text.set_font(&font);
        }
        state.text.set_text_color(if_color(config.color_time, GCOLOR_WHITE));
    });
    tick();
}

pub fn destroy() {
    STATE.take();
}
