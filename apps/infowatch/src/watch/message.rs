//! AppMessage exchange with the PebbleKit JS companion.
//!
//! The phone sends four kinds of message: a weather payload, the Clay
//! settings, the next calendar event and the song playing. At startup the watch tells the phone whether it already holds
//! usable forecast data, so the phone can fetch immediately if not.

use alloc::ffi::CString;

use pebble_sdk::{APP, AppMessageError, DictionaryView, GSize, InboxSize, Value, error, info, message_keys, sys, warn};

use crate::{
    config,
    gfx::PaletteBitmap,
    storage,
    ui::{self, music},
};

message_keys!(keys);

/// Inbox size for the music payload: 1152 bytes of cover, 16 of palette, and a
/// title and artist of up to 121 bytes each, plus their headers.
const INBOX_SIZE: u32 = 1440;
/// Outbox for one uint8 tuple: 1-byte dictionary header + 7-byte tuple header + 1 byte.
const OUTBOX_SIZE: u32 = 9;

pub fn init() {
    APP.set_message_handler(inbox_received);
    info!("AppMessage buffer sizes: inbox={} outbox={}", INBOX_SIZE, OUTBOX_SIZE);
    if APP.open_inbox(InboxSize::Exact { inbox: INBOX_SIZE, outbox: OUTBOX_SIZE }).is_err() {
        error!("Unable to open AppMessage");
    }
    crate::mem_log!("after_app_message_open");
}

/// Tell the phone whether the watch has fresh forecast data.
pub fn send_startup_state(has_forecast_data: bool) {
    let result = APP.send_message(|dict| {
        dict.set(keys::WATCH_HAS_FORECAST_DATA, has_forecast_data as u8).map_err(|_| AppMessageError::BufferOverflow)
    });
    if result.is_err() {
        error!("Unable to send startup state");
    }
}

/// An integer tuple, however the phone chose to encode it.
fn int(value: Option<Value>) -> Option<i32> {
    match value? {
        Value::Int(v) => Some(v),
        Value::Uint(v) => Some(v as i32),
        _ => None,
    }
}

fn bytes<'a>(value: Option<Value<'a>>) -> Option<&'a [u8]> {
    match value? {
        Value::Bytes(b) => Some(b),
        _ => None,
    }
}

fn string(value: Option<Value>) -> Option<CString> {
    match value? {
        Value::Str(s) => Some(CString::from(s.as_c_str())),
        _ => None,
    }
}

fn inbox_received(dict: &mut DictionaryView) {
    info!("Message received!");
    if receive_weather(dict) {
        return;
    }
    if receive_settings(dict) {
        return;
    }
    if receive_event(dict) {
        return;
    }
    if receive_music(dict) {
        return;
    }
    warn!("Bad payload received");
}

/// Store a weather payload. Returns false if `dict` is not one.
fn receive_weather(dict: &DictionaryView) -> bool {
    let (
        Some(temps),
        Some(precips),
        Some(forecast_start),
        Some(num_entries),
        Some(city),
        Some(sun_events),
        Some(current_temp),
    ) = (
        bytes(dict.get(keys::TEMP_TREND_INT16)),
        bytes(dict.get(keys::PRECIP_TREND_UINT8)),
        int(dict.get(keys::FORECAST_START)),
        int(dict.get(keys::NUM_ENTRIES)),
        string(dict.get(keys::CITY)),
        bytes(dict.get(keys::SUN_EVENTS)),
        int(dict.get(keys::CURRENT_TEMP)),
    )
    else {
        return false;
    };
    // SUN_EVENTS: start type byte, then two little-endian int32 timestamps.
    if sun_events.len() < 9 {
        return false;
    }
    info!("All tuples received!");

    // Never read past what the phone actually sent.
    let entries = (num_entries.max(0) as usize).min(temps.len() / 2).min(storage::MAX_FORECAST_ENTRIES);
    let mut temp_values = [0i16; storage::MAX_FORECAST_ENTRIES];
    for (i, temp) in temp_values.iter_mut().take(entries).enumerate() {
        *temp = i16::from_le_bytes([temps[i * 2], temps[i * 2 + 1]]);
    }
    let temp_values = &temp_values[..entries];
    if crate::mem_log::ENABLED {
        let (free, used) = crate::mem_log::heap();
        pebble_sdk::debug!("MEM|forecast_payload|entries={}|free={}|used={}", num_entries, free, used);
    }

    storage::set_forecast_start(forecast_start as sys::time_t);
    storage::set_num_entries(num_entries);
    storage::set_temp_trend(temp_values);
    storage::set_precip_trend(&precips[..entries.min(precips.len())]);
    // Humidity is optional; without it the previously stored trend stays.
    if let Some(humidities) = bytes(dict.get(keys::HUMIDITY_TREND_UINT8)) {
        storage::set_humidity_trend(&humidities[..entries.min(humidities.len())]);
    }
    storage::set_city(&city);
    if let (Some(lo), Some(hi)) = (temp_values.iter().min(), temp_values.iter().max()) {
        storage::set_temp_lo(*lo as i32);
        storage::set_temp_hi(*hi as i32);
    }
    storage::set_current_temp(current_temp);
    // UV is optional; missing or -1 means "unknown".
    storage::set_uv_index(int(dict.get(keys::UV_INDEX)).unwrap_or(-1));
    // Air quality is optional too, with the same "unknown" value.
    storage::set_air_quality(int(dict.get(keys::AIR_QUALITY)).unwrap_or(-1));
    storage::set_sun_event_start_type(sun_events[0] as i32);
    storage::set_sun_event_times([
        i32::from_le_bytes([sun_events[1], sun_events[2], sun_events[3], sun_events[4]]) as sys::time_t,
        i32::from_le_bytes([sun_events[5], sun_events[6], sun_events[7], sun_events[8]]) as sys::time_t,
    ]);

    ui::loading::refresh();
    ui::forecast::refresh();
    ui::weather_status::refresh();
    ui::calendar::refresh();
    ui::calendar_status::refresh();
    true
}

/// Store the next calendar event. Returns false if `dict` is not one.
fn receive_event(dict: &DictionaryView) -> bool {
    let (Some(start), Some(name)) = (int(dict.get(keys::EVENT_START)), string(dict.get(keys::EVENT_NAME))) else {
        return false;
    };
    storage::set_event(start as sys::time_t, &name);
    ui::main_window::refresh_top();
    ui::forecast::refresh();
    true
}

/// Show the song playing. Returns false if `dict` is not one.
fn receive_music(dict: &DictionaryView) -> bool {
    let (Some(title), Some(artist)) = (string(dict.get(keys::MUSIC_TITLE)), string(dict.get(keys::MUSIC_ARTIST)))
    else {
        return false;
    };
    // Free the old cover before making room for the new one.
    music::set_track(None);
    if !title.is_empty() {
        // The cover is optional; not every song has one.
        let cover = bytes(dict.get(keys::MUSIC_COVER_PALETTE)).zip(bytes(dict.get(keys::MUSIC_COVER_PIXELS))).and_then(
            |(palette, pixels)| PaletteBitmap::new(GSize::new(music::COVER_SIZE, music::COVER_SIZE), palette, pixels),
        );
        music::set_track(Some(music::Track { title, artist, cover }));
    }
    ui::main_window::refresh_top();
    true
}

/// Store a Clay settings payload. Returns false if `dict` is not one.
fn receive_settings(dict: &DictionaryView) -> bool {
    let flag = |key| int(dict.get(key)).map(|v| v != 0);
    let color = |key| int(dict.get(key)).map(|v| config::color_from_hex(v as u32));
    let (
        Some(time_lead_zero),
        Some(prev_week),
        Some(color_today),
        Some(time_font),
        Some(vibe),
        Some(show_qt),
        Some(show_bt),
        Some(show_bt_disconnect),
        Some(show_am_pm),
        Some(color_saturday),
        Some(color_sunday),
        Some(color_time),
        Some(day_night_shading),
    ) = (
        flag(keys::CLAY_TIME_LEAD_ZERO),
        flag(keys::CLAY_PREV_WEEK),
        color(keys::CLAY_COLOR_TODAY),
        int(dict.get(keys::CLAY_TIME_FONT)),
        flag(keys::CLAY_VIBE),
        flag(keys::CLAY_SHOW_QT),
        flag(keys::CLAY_SHOW_BT),
        flag(keys::CLAY_SHOW_BT_DISCONNECT),
        flag(keys::CLAY_SHOW_AM_PM),
        color(keys::CLAY_COLOR_SATURDAY),
        color(keys::CLAY_COLOR_SUNDAY),
        color(keys::CLAY_COLOR_TIME),
        flag(keys::CLAY_DAY_NIGHT_SHADING),
    )
    else {
        return false;
    };

    let mut settings = config::Config {
        time_lead_zero,
        prev_week,
        show_qt,
        show_bt,
        show_bt_disconnect,
        vibe,
        show_am_pm,
        time_font: config::TimeFont::from_i16(time_font as i16),
        color_today,
        color_saturday,
        color_sunday,
        color_time,
        day_night_shading,
        // Second-city settings are optional so older payloads still parse.
        second_city_enabled: flag(keys::CLAY_SECOND_CITY_ENABLED).unwrap_or(false),
        second_city_offset: int(dict.get(keys::CLAY_SECOND_CITY_OFFSET)).unwrap_or(0) as i16,
        second_city_label: [0; config::SECOND_CITY_LABEL_MAX],
    };
    if let Some(label) = string(dict.get(keys::CLAY_SECOND_CITY_LABEL)) {
        settings.set_second_city_label(label.as_bytes());
    }
    config::save(settings);
    ui::main_window::refresh();
    true
}
