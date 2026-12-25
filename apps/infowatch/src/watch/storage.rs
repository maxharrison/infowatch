//! Persistent storage for weather data and settings.
//!
//! Keys and value encodings match the original C app byte for byte, so data
//! persisted by earlier releases keeps working after an update.

use alloc::vec::Vec;
use core::ffi::{CStr, c_char};

use pebble_sdk::{APP, sys};

// Persist keys (the C app's `enum key`, in order). Values must never change.
static TEMP_LO: u32 = 0;
static TEMP_HI: u32 = 1;
static TEMP_TREND: u32 = 2;
static PRECIP_TREND: u32 = 3;
static FORECAST_START: u32 = 4;
static CITY: u32 = 5;
static SUN_EVENT_START_TYPE: u32 = 6;
static SUN_EVENT_TIMES: u32 = 7;
static NUM_ENTRIES: u32 = 8;
static CURRENT_TEMP: u32 = 9;
// 10 was BATTERY_LEVEL (deprecated, unused).
pub(crate) static CONFIG: u32 = 11;
static UV_INDEX: u32 = 12;
static HUMIDITY_TREND: u32 = 13;
static AIR_QUALITY: u32 = 14;
static EVENT_START: u32 = 15;
static EVENT_NAME: u32 = 16;

/// Largest number of hourly forecast entries the watch keeps.
pub const MAX_FORECAST_ENTRIES: usize = 24;
/// Size of the buffer the city name is read into (including the NUL).
const CITY_BUFFER_SIZE: usize = 20;
/// Size of the buffer the event name is read into (including the NUL).
pub const EVENT_NAME_SIZE: usize = 64;

/// Write first-run defaults for any key that has never been written.
pub fn init() {
    let persist = &APP.persist;
    let exists = |key: &'static u32| unsafe { sys::persist_exists(*key) };

    if !exists(&TEMP_LO) {
        persist.write_int(&TEMP_LO, 2);
    }
    if !exists(&TEMP_HI) {
        persist.write_int(&TEMP_HI, 12);
    }
    if !exists(&TEMP_TREND) {
        set_temp_trend(&[2, 2, 2, 4, 7, 9, 11, 12, 12, 12, 11, 9]);
    }
    if !exists(&PRECIP_TREND) {
        // The C app wrote this default to TEMP_TREND by mistake.
        set_precip_trend(&[0; 12]);
    }
    if !exists(&HUMIDITY_TREND) {
        set_humidity_trend(&[0; 12]);
    }
    if !exists(&FORECAST_START) {
        persist.write_int(&FORECAST_START, 0);
    }
    if !exists(&NUM_ENTRIES) {
        persist.write_int(&NUM_ENTRIES, 12);
    }
    if !exists(&CURRENT_TEMP) {
        persist.write_int(&CURRENT_TEMP, 1);
    }
    if !exists(&UV_INDEX) {
        persist.write_int(&UV_INDEX, -1); // -1 means "unknown / not provided"
    }
    if !exists(&AIR_QUALITY) {
        persist.write_int(&AIR_QUALITY, -1); // -1 means "unknown / not provided"
    }
    if !exists(&CITY) {
        set_city(c"Koji");
    }
    if !exists(&SUN_EVENT_START_TYPE) {
        persist.write_int(&SUN_EVENT_START_TYPE, 0);
    }
    if !exists(&SUN_EVENT_TIMES) {
        set_sun_event_times([0, 0]);
    }
    if !exists(&CONFIG) {
        crate::config::save(crate::config::Config::DEFAULT);
    }
}

fn read_int(key: &'static u32) -> i32 {
    APP.persist.read_int(key).unwrap_or(0)
}

/// Read up to `buffer.len()` bytes; returns how many were read.
pub(crate) fn read_bytes(key: &'static u32, buffer: &mut [u8]) -> usize {
    match APP.persist.read_bytes(key, buffer) {
        Ok(Some(read)) => read.len(),
        _ => 0,
    }
}

pub(crate) fn write_bytes(key: &'static u32, bytes: &[u8]) {
    if APP.persist.write_bytes(key, bytes).is_err() {
        pebble_sdk::error!("persist write failed for key {}", *key);
    }
}

pub fn temp_lo() -> i32 {
    read_int(&TEMP_LO)
}

pub fn temp_hi() -> i32 {
    read_int(&TEMP_HI)
}

pub fn forecast_start() -> sys::time_t {
    read_int(&FORECAST_START) as sys::time_t
}

pub fn num_entries() -> i32 {
    read_int(&NUM_ENTRIES)
}

pub fn current_temp() -> i32 {
    read_int(&CURRENT_TEMP)
}

pub fn uv_index() -> i32 {
    read_int(&UV_INDEX)
}

/// Air quality index, or -1 when the phone could not get one.
pub fn air_quality() -> i32 {
    read_int(&AIR_QUALITY)
}

pub fn sun_event_start_type() -> i32 {
    read_int(&SUN_EVENT_START_TYPE)
}

/// Read up to `out.len()` temperatures (°F); returns how many were stored.
pub fn temp_trend(out: &mut [i16]) -> usize {
    let mut bytes = [0u8; MAX_FORECAST_ENTRIES * 2];
    let len = (out.len() * 2).min(bytes.len());
    let read = read_bytes(&TEMP_TREND, &mut bytes[..len]) / 2;
    for (i, value) in out.iter_mut().take(read).enumerate() {
        *value = i16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]]);
    }
    read
}

/// Read up to `out.len()` precipitation probabilities (0-100).
pub fn precip_trend(out: &mut [u8]) -> usize {
    read_bytes(&PRECIP_TREND, out)
}

/// Read up to `out.len()` relative humidities (0-100).
pub fn humidity_trend(out: &mut [u8]) -> usize {
    read_bytes(&HUMIDITY_TREND, out)
}

/// Read the city name into `buffer`, returning it as a C string.
pub fn city(buffer: &mut [u8; CITY_BUFFER_SIZE]) -> &CStr {
    read_string(CITY, buffer)
}

fn read_string(key: u32, buffer: &mut [u8]) -> &CStr {
    // SAFETY: persist_read_string writes at most buffer.len() bytes and
    // always NUL-terminates within that size.
    unsafe { sys::persist_read_string(key, buffer.as_mut_ptr() as *mut c_char, buffer.len()) };
    if let Some(last) = buffer.last_mut() {
        *last = 0;
    }
    CStr::from_bytes_until_nul(buffer).unwrap_or(c"")
}

/// Start of the next calendar event (0 when there is none).
pub fn event_start() -> sys::time_t {
    read_int(&EVENT_START) as sys::time_t
}

/// Read the next calendar event's name into `buffer`.
pub fn event_name(buffer: &mut [u8; EVENT_NAME_SIZE]) -> &CStr {
    read_string(EVENT_NAME, buffer)
}

pub fn set_event(start: sys::time_t, name: &CStr) {
    APP.persist.write_int(&EVENT_START, start as i32);
    // SAFETY: name is NUL-terminated.
    unsafe { sys::persist_write_string(EVENT_NAME, name.as_ptr()) };
}

/// The next two sun events, or `None` if fewer than two are stored.
pub fn sun_event_times() -> Option<[sys::time_t; 2]> {
    let mut bytes = [0u8; 8];
    if read_bytes(&SUN_EVENT_TIMES, &mut bytes) < bytes.len() {
        return None;
    }
    Some([
        i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as sys::time_t,
        i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as sys::time_t,
    ])
}

/// Time of the first stored sun event (0 when none is stored).
pub fn first_sun_event_time() -> sys::time_t {
    let mut bytes = [0u8; 4];
    read_bytes(&SUN_EVENT_TIMES, &mut bytes);
    i32::from_le_bytes(bytes) as sys::time_t
}

pub fn set_temp_lo(value: i32) {
    APP.persist.write_int(&TEMP_LO, value);
}

pub fn set_temp_hi(value: i32) {
    APP.persist.write_int(&TEMP_HI, value);
}

pub fn set_temp_trend(temps: &[i16]) {
    let bytes: Vec<u8> = temps.iter().flat_map(|t| t.to_le_bytes()).collect();
    write_bytes(&TEMP_TREND, &bytes);
}

pub fn set_precip_trend(precips: &[u8]) {
    write_bytes(&PRECIP_TREND, precips);
}

pub fn set_humidity_trend(humidities: &[u8]) {
    write_bytes(&HUMIDITY_TREND, humidities);
}

pub fn set_forecast_start(value: sys::time_t) {
    APP.persist.write_int(&FORECAST_START, value as i32);
}

pub fn set_num_entries(value: i32) {
    APP.persist.write_int(&NUM_ENTRIES, value);
}

pub fn set_current_temp(value: i32) {
    APP.persist.write_int(&CURRENT_TEMP, value);
}

pub fn set_uv_index(value: i32) {
    APP.persist.write_int(&UV_INDEX, value);
}

pub fn set_air_quality(value: i32) {
    APP.persist.write_int(&AIR_QUALITY, value);
}

pub fn set_city(city: &CStr) {
    // SAFETY: city is NUL-terminated.
    unsafe { sys::persist_write_string(CITY, city.as_ptr()) };
}

pub fn set_sun_event_start_type(value: i32) {
    APP.persist.write_int(&SUN_EVENT_START_TYPE, value);
}

pub fn set_sun_event_times(times: [sys::time_t; 2]) {
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&(times[0] as i32).to_le_bytes());
    bytes[4..].copy_from_slice(&(times[1] as i32).to_le_bytes());
    write_bytes(&SUN_EVENT_TIMES, &bytes);
}
