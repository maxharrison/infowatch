//! emery: the song playing on the phone, shown in place of the calendar: its
//! cover, with the title and artist beside it.

use alloc::ffi::CString;

use pebble_sdk::{
    GRect, Layer,
    color::{GCOLOR_LIGHT_GRAY, GCOLOR_WHITE},
    sys,
};

use crate::{
    gfx::{self, Align, Font, Gfx, Overflow, PaletteBitmap},
    global::Global,
};

/// Side of the square cover, as requested by src/pkjs/music.ts.
pub const COVER_SIZE: i16 = 48;
const COVER_GAP: i16 = 7;
const TITLE_Y: i16 = -4;
const TITLE_H: i16 = 28;
const ARTIST_Y: i16 = 21;
const ARTIST_H: i16 = 24;

pub struct Track {
    pub title: CString,
    pub artist: CString,
    pub cover: Option<PaletteBitmap>,
}

static LAYER: Global<Layer> = Global::new();
static TRACK: Global<Track> = Global::new();

/// Whether a song is playing.
pub fn playing() -> bool {
    TRACK.with(|_| ()).is_some()
}

/// Set the song, or `None` when nothing is playing.
pub fn set_track(track: Option<Track>) {
    TRACK.take();
    if let Some(track) = track {
        TRACK.set(track);
    }
    LAYER.with(|layer| layer.mark_dirty());
}

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let w = gfx::layer_bounds(layer).size.w;
    TRACK.with(|track| {
        let mut x = 0;
        if let Some(cover) = &track.cover {
            gfx.draw_bitmap(cover, GRect::new(0, 0, COVER_SIZE, COVER_SIZE));
            x = COVER_SIZE + COVER_GAP;
        }
        for (text, font, color, y, h) in [
            (&track.title, Font::Gothic24Bold, GCOLOR_WHITE, TITLE_Y, TITLE_H),
            (&track.artist, Font::Gothic18, GCOLOR_LIGHT_GRAY, ARTIST_Y, ARTIST_H),
        ] {
            gfx.set_text_color(color);
            gfx.draw_text(text, font, GRect::new(x, y, w - x, h), Overflow::Ellipsis, Align::Left);
        }
    });
}

pub fn create(frame: GRect) -> Layer {
    let layer = gfx::custom_layer(frame, update);
    LAYER.set(layer.clone());
    layer
}

pub fn destroy() {
    LAYER.take();
    TRACK.take();
}
