//! The app's one window: records on opening, then shows how sending went.

use core::time::Duration;

use alloc::ffi::CString;

use pebble_sdk::{
    APP, Button, GColor, GRect, SystemFont, TextAlignment, TextLayer, Timer, TouchEvent, Window,
    color::{
        GCOLOR_BLACK, GCOLOR_CHROME_YELLOW, GCOLOR_CLEAR, GCOLOR_GREEN, GCOLOR_SUNSET_ORANGE, GCOLOR_VIVID_CERULEAN,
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
/// How long the phone gets to start the stream.
const START_SECONDS: u32 = 10;
const MARGIN: i16 = 8;
const TITLE_Y: i16 = 8;
const TITLE_H: i16 = 48;
const BODY_Y: i16 = 62;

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
    /// Sent, or failed. Either way the next press records again.
    Finished,
}

struct Ui {
    state: State,
    phone_ready: bool,
    background: TextLayer,
    title: TextLayer,
    body: TextLayer,
}

static UI: Global<Ui> = Global::new();

fn state() -> State {
    UI.with(|ui| ui.state).unwrap_or(State::Finished)
}

fn show(state: State, color: GColor, title: CString, body: CString) {
    UI.with(|ui| {
        ui.state = state;
        let font = match state {
            State::Recording { .. } => SystemFont::Leco42Numbers,
            _ => SystemFont::Gothic28Bold,
        };
        if let Some(font) = font.load() {
            ui.title.set_font(&font);
        }
        ui.background.set_background_color(color);
        ui.title.set_text(title);
        ui.body.set_text(body);
    });
}

pub fn create() {
    let mut window = Window::new().expect("out of memory creating window");
    let bounds = window.get_bounds();
    let layer = |frame, font: SystemFont| {
        let mut layer = TextLayer::new(frame).expect("out of memory creating text layer");
        layer.set_background_color(GCOLOR_CLEAR);
        layer.set_text_color(GCOLOR_BLACK);
        layer.set_alignment(TextAlignment::Center);
        if let Some(font) = font.load() {
            layer.set_font(&font);
        }
        layer
    };
    let width = bounds.size.w - MARGIN * 2;
    let mut background = layer(bounds, SystemFont::Gothic14);
    let mut title = layer(GRect::new(MARGIN, TITLE_Y, width, TITLE_H), SystemFont::Gothic28Bold);
    let mut body = layer(GRect::new(MARGIN, BODY_Y, width, bounds.size.h - BODY_Y), SystemFont::Gothic24Bold);
    window.add_child(&mut background);
    window.add_child(&mut title);
    window.add_child(&mut body);
    UI.set(Ui { state: State::Finished, phone_ready: false, background, title, body });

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
        State::Recording { .. } | State::Interrupted => send(),
        State::Finished => start(),
        State::Starting { .. } | State::Sending => {}
    }
}

fn start() {
    show(State::Starting { seconds: 0 }, GCOLOR_VIVID_CERULEAN, CString::from(c"Starting"), CString::default());
    if UI.with(|ui| ui.phone_ready) == Some(true) {
        start_mic();
    }
}

fn start_mic() {
    if !mic::start() {
        fail(c"The microphone is not available.".into());
    }
}

pub fn phone_ready() {
    UI.with(|ui| ui.phone_ready = true);
    if matches!(state(), State::Starting { .. }) {
        start_mic();
    }
}

fn send() {
    mic::stop();
    show(State::Sending, GCOLOR_VIVID_CERULEAN, CString::from(c"Sending"), CString::default());
    if !message::send_recording() {
        fail(c"The phone is not connected.".into());
    }
}

fn fail(reason: CString) {
    show(State::Finished, GCOLOR_SUNSET_ORANGE, CString::from(c"Not sent"), reason);
}

fn show_recording(seconds: u32) {
    let time = fmt!("{}:{}{}", seconds / 60, seconds % 60 / 10, seconds % 10);
    show(
        State::Recording { seconds },
        GCOLOR_VIVID_CERULEAN,
        CString::new(time).unwrap_or_default(),
        c"Tap or press Select to send".into(),
    );
}

fn tick() {
    match state() {
        State::Recording { seconds } if seconds + 1 >= MAX_SECONDS => send(),
        State::Recording { seconds } => show_recording(seconds + 1),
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

pub fn mic_started() {
    mic::vibrate();
    show_recording(0);
}

pub fn mic_stopped(reason: Stopped) {
    match (reason, state()) {
        (Stopped::Interrupted, State::Recording { .. }) => show(
            State::Interrupted,
            GCOLOR_CHROME_YELLOW,
            CString::from(c"Interrupted"),
            c"Tap or press Select to send what you said".into(),
        ),
        (Stopped::Phone, _) => fail(c"Allow the microphone for Ask in the Pebble app.".into()),
        _ => fail(c"The microphone stopped.".into()),
    }
}

/// The phone's answer, with the transcript or the reason it failed.
pub fn finished(sent: bool, text: CString) {
    mic::vibrate();
    if sent {
        show(State::Finished, GCOLOR_GREEN, CString::from(c"Sent"), text);
    } else {
        fail(text);
    }
}
