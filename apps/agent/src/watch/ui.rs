//! The app's one window: records on opening, then shows how sending went.

use core::time::Duration;

use alloc::ffi::CString;

use pebble_sdk::{
    APP, Button, GColor, GContext, GPoint, GRect, Layer, LocalTime, SystemFont, TextAlignment, TextLayer, Timer,
    TouchEvent, Window,
    color::{
        GCOLOR_BLACK, GCOLOR_CHROME_YELLOW, GCOLOR_CLEAR, GCOLOR_COBALT_BLUE, GCOLOR_LIGHT_GRAY,
        GCOLOR_MEDIUM_AQUAMARINE, GCOLOR_SUNSET_ORANGE, GCOLOR_VIVID_CERULEAN, GCOLOR_WHITE,
    },
    fmt,
};

use crate::{
    global::Global,
    message,
    mic::{self, Stopped},
};

/// Longest recording, sent by itself when reached.
const MAX_SECONDS: u32 = 60;
/// Taps do nothing before this, so a double tap cannot send an empty recording.
/// The clock can reach 1 at once, so 2 gives at least a full second.
const MIN_SECONDS: u32 = 2;
/// How long the phone gets to start the stream.
const START_SECONDS: u32 = 10;
/// Time for the buzz to end before the microphone can record it.
const BUZZ_DELAY: Duration = Duration::from_millis(500);
/// How long "Sent" shows before the app closes.
const CLOSE_DELAY: Duration = Duration::from_millis(1500);

const HEADER: GRect = GRect::new(4, 6, 192, 24);
const HEADER_RADIUS: u16 = 5;
const HEADER_PADDING: i16 = 8;
/// Gothic 18 sits this far below the top of its box.
const HEADER_TEXT_RISE: i16 = 1;
const CLOCK: GRect = GRect::new(0, 68, 200, 60);
const BAR: GRect = GRect::new(8, 132, 184, 22);
const BAR_HATCH_SPACING: i16 = 5;
const BODY: GRect = GRect::new(10, 42, 184, 150);
/// Clear of the microphone the system draws in the bottom left corner.
const HINT: GRect = GRect::new(44, 197, 148, 24);

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Waiting for the app's code on the phone to run, then for the phone to
    /// accept the audio.
    Starting {
        seconds: u32,
    },
    Recording {
        seconds: u32,
    },
    /// Cut off, for example by a notification. The phone has what was said.
    Interrupted,
    Sending,
    Sent,
    Failed,
}

struct Ui {
    state: State,
    /// Whether to buzz before recording. Unknown until the phone is ready.
    buzz: Option<bool>,
    color: GColor,
    /// Length of the recording, which the clock and bar show.
    recorded: u32,
    shapes: Layer,
    title: TextLayer,
    corner: TextLayer,
    clock: TextLayer,
    body: TextLayer,
    hint: TextLayer,
}

static UI: Global<Ui> = Global::new();

fn state() -> State {
    UI.with(|ui| ui.state).unwrap_or(State::Failed)
}

fn minutes(seconds: u32) -> CString {
    CString::new(fmt!("{}:{}{}", seconds / 60, seconds % 60 / 10, seconds % 10)).unwrap_or_default()
}

/// Show the clock and bar under a header.
fn show_recording(state: State, color: GColor, title: CString, hint: CString) {
    UI.with(|ui| {
        ui.state = state;
        ui.color = color;
        match state {
            State::Starting { .. } => ui.recorded = 0,
            State::Recording { seconds } => ui.recorded = seconds,
            _ => {}
        }
        ui.title.set_text(title);
        ui.corner.set_text(minutes(MAX_SECONDS));
        ui.clock.set_text(minutes(ui.recorded));
        ui.body.set_text(CString::default());
        ui.hint.set_text(hint);
        ui.shapes.mark_dirty();
    });
}

fn fail(reason: CString) {
    UI.with(|ui| {
        ui.state = State::Failed;
        ui.color = GCOLOR_SUNSET_ORANGE;
        ui.title.set_text(CString::from(c"Not sent"));
        ui.corner.set_text(LocalTime::now().format_hh_mm());
        ui.clock.set_text(CString::default());
        ui.body.set_text(reason);
        ui.hint.set_text(CString::from(c"Tap to ask again"));
        ui.shapes.mark_dirty();
    });
}

/// The header, and the bar that fills up to `MAX_SECONDS`.
fn draw_shapes(mut context: GContext) {
    let Some((state, color, recorded)) = UI.with(|ui| (ui.state, ui.color, ui.recorded)) else { return };
    context.set_fill_color(color);
    context.fill_round_rect(HEADER, HEADER_RADIUS);
    if state == State::Failed {
        return;
    }

    context.set_stroke_color(GCOLOR_COBALT_BLUE);
    for y in 0..BAR.size.h {
        for x in (0..BAR.size.w).filter(|x| (x + y) % BAR_HATCH_SPACING == 0) {
            context.draw_pixel(GPoint::new(BAR.origin.x + x, BAR.origin.y + y));
        }
    }
    let filled = BAR.size.w * recorded as i16 / MAX_SECONDS as i16;
    context.fill_rect(GRect::new(BAR.origin.x, BAR.origin.y, filled, BAR.size.h));
    context.set_stroke_color(color);
    context.draw_rect(BAR);
}

pub fn create() {
    let mut window = Window::new().expect("out of memory creating window");
    window.set_background_color(GCOLOR_BLACK);
    let mut shapes = Layer::new(window.get_bounds()).expect("out of memory creating layer");
    shapes.set_update_handler(|_, context| draw_shapes(context));
    window.add_child(&mut shapes);

    let mut text = |frame, font: SystemFont, color, alignment| {
        let mut layer = TextLayer::new(frame).expect("out of memory creating text layer");
        layer.set_background_color(GCOLOR_CLEAR);
        layer.set_text_color(color);
        layer.set_alignment(alignment);
        if let Some(font) = font.load() {
            layer.set_font(&font);
        }
        window.add_child(&mut layer);
        layer
    };
    let header = GRect::new(
        HEADER.origin.x + HEADER_PADDING,
        HEADER.origin.y - HEADER_TEXT_RISE,
        HEADER.size.w - HEADER_PADDING * 2,
        HEADER.size.h,
    );
    let title = text(header, SystemFont::Gothic18Bold, GCOLOR_BLACK, TextAlignment::Left);
    let corner = text(header, SystemFont::Gothic18, GCOLOR_BLACK, TextAlignment::Right);
    let clock = text(CLOCK, SystemFont::Leco42Numbers, GCOLOR_WHITE, TextAlignment::Center);
    let body = text(BODY, SystemFont::Gothic28Bold, GCOLOR_WHITE, TextAlignment::Left);
    let hint = text(HINT, SystemFont::Gothic18, GCOLOR_LIGHT_GRAY, TextAlignment::Right);
    UI.set(Ui {
        state: State::Failed,
        buzz: None,
        color: GCOLOR_BLACK,
        recorded: 0,
        shapes,
        title,
        corner,
        clock,
        body,
        hint,
    });

    window.set_click_provider(|clicks| clicks.single(Button::Select, |_| press(), None));
    let _ = APP.touch.subscribe(|event| {
        if matches!(event, TouchEvent::TouchUp(_)) {
            press();
        }
    });

    Timer::repeat(Duration::from_secs(1), || {
        tick();
        true
    });
    APP.show(window);
    start();
}

/// Select, or a tap anywhere.
fn press() {
    match state() {
        State::Recording { seconds } if seconds >= MIN_SECONDS => send(),
        State::Interrupted => send(),
        State::Failed => start(),
        State::Starting { .. } | State::Recording { .. } | State::Sending | State::Sent => {}
    }
}

fn start() {
    show_recording(State::Starting { seconds: 0 }, GCOLOR_VIVID_CERULEAN, c"Starting".into(), CString::default());
    if let Some(buzz) = UI.with(|ui| ui.buzz).flatten() {
        prepare_mic(buzz);
    }
}

fn prepare_mic(buzz: bool) {
    if buzz {
        mic::vibrate();
        Timer::once(BUZZ_DELAY, start_mic);
    } else {
        start_mic();
    }
}

fn start_mic() {
    if !mic::start() {
        fail(c"The microphone is not available.".into());
    }
}

pub fn phone_ready(buzz: bool) {
    UI.with(|ui| ui.buzz = Some(buzz));
    if matches!(state(), State::Starting { .. }) {
        prepare_mic(buzz);
    }
}

fn send() {
    mic::stop();
    show_recording(State::Sending, GCOLOR_VIVID_CERULEAN, c"Sending".into(), CString::default());
    if !message::send_recording() {
        fail(c"The phone is not connected.".into());
    }
}

fn listening(seconds: u32) {
    let hint = if seconds >= MIN_SECONDS { c"Tap to send" } else { c"" };
    show_recording(State::Recording { seconds }, GCOLOR_VIVID_CERULEAN, c"Listening".into(), hint.into());
}

fn tick() {
    match state() {
        State::Recording { seconds } if seconds + 1 >= MAX_SECONDS => send(),
        State::Recording { seconds } => listening(seconds + 1),
        State::Starting { seconds } if seconds + 1 >= START_SECONDS => {
            mic::stop();
            fail(c"The phone did not answer.".into());
        }
        State::Starting { seconds } => {
            UI.with(|ui| ui.state = State::Starting { seconds: seconds + 1 });
        }
        _ => {}
    }
}

/// Does not buzz: the microphone would record it, louder than the speech.
pub fn mic_started() {
    listening(0);
}

pub fn mic_stopped(reason: Stopped) {
    match (reason, state()) {
        (Stopped::Interrupted, State::Recording { .. }) => {
            show_recording(State::Interrupted, GCOLOR_CHROME_YELLOW, c"Interrupted".into(), c"Tap to send".into())
        }
        (Stopped::Phone, _) => fail(c"Allow the microphone for Agent in the Pebble app.".into()),
        _ => fail(c"The microphone stopped.".into()),
    }
}

/// The phone's answer, with the reason if it failed.
pub fn finished(sent: bool, reason: CString) {
    mic::vibrate();
    if sent {
        show_recording(State::Sent, GCOLOR_MEDIUM_AQUAMARINE, c"Sent".into(), CString::default());
        Timer::once(CLOSE_DELAY, mic::close_app);
    } else {
        fail(reason);
    }
}
