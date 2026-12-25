//! Wall-clock time and battery state, with build-time fixture overrides.
//!
//! Fixture builds (`FIXTURE=<name>`, see wscript) pin the clock and battery
//! so emulator screenshots are reproducible.

use pebble_sdk::{APP, BatteryChargeState, sys};

/// Parse a decimal integer at compile time (fixture values from env vars).
const fn parse_i32(s: &str) -> i32 {
    let bytes = s.as_bytes();
    let (negative, mut i) = if !bytes.is_empty() && bytes[0] == b'-' { (true, 1) } else { (false, 0) };
    let mut value = 0i32;
    while i < bytes.len() {
        let digit = bytes[i];
        assert!(digit.is_ascii_digit(), "fixture value must be an integer");
        value = value * 10 + (digit - b'0') as i32;
        i += 1;
    }
    if negative { -value } else { value }
}

const fn fixture(value: Option<&str>) -> Option<i32> {
    match value {
        Some(v) => Some(parse_i32(v)),
        None => None,
    }
}

/// Fixture "now" as (year, month 1-12, day, hour, minute, second).
const FIXTURE_NOW: Option<[i32; 6]> = match (
    fixture(option_env!("FCW2_FIXTURE_NOW_YEAR")),
    fixture(option_env!("FCW2_FIXTURE_NOW_MONTH")),
    fixture(option_env!("FCW2_FIXTURE_NOW_DAY")),
    fixture(option_env!("FCW2_FIXTURE_NOW_HOUR")),
    fixture(option_env!("FCW2_FIXTURE_NOW_MINUTE")),
    fixture(option_env!("FCW2_FIXTURE_NOW_SECOND")),
) {
    (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(s)) => Some([y, mo, d, h, mi, s]),
    _ => None,
};

/// Fixture battery as (percent, charging).
const FIXTURE_BATTERY: Option<(u8, bool)> =
    match (fixture(option_env!("FCW2_FIXTURE_BATTERY_PERCENT")), fixture(option_env!("FCW2_FIXTURE_BATTERY_CHARGING")))
    {
        (Some(percent), charging) => Some((percent as u8, matches!(charging, Some(c) if c != 0))),
        _ => None,
    };

const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

const fn day_of_year(year: i32, month: i32, day: i32) -> i32 {
    const DAYS_BEFORE_MONTH: [i32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let mut yday = DAYS_BEFORE_MONTH[(month - 1) as usize] + day - 1;
    if month > 2 && is_leap_year(year) {
        yday += 1;
    }
    yday
}

/// Day of week (0 = Sunday) by Zeller's congruence.
const fn weekday(mut year: i32, mut month: i32, day: i32) -> i32 {
    if month < 3 {
        month += 12;
        year -= 1;
    }
    let k = year % 100;
    let j = year / 100;
    let h = (day + (13 * (month + 1)) / 5 + k + k / 4 + j / 4 + 5 * j) % 7;
    (h + 6) % 7
}

fn fixture_tm([year, month, day, hour, minute, second]: [i32; 6]) -> sys::tm {
    // SAFETY: tm is plain old data; all-zero is a valid value.
    let mut tm: sys::tm = unsafe { core::mem::zeroed() };
    tm.tm_year = year - 1900;
    tm.tm_mon = month - 1;
    tm.tm_mday = day;
    tm.tm_hour = hour;
    tm.tm_min = minute;
    tm.tm_sec = second;
    tm.tm_wday = weekday(year, month, day);
    tm.tm_yday = day_of_year(year, month, day);
    tm.tm_isdst = 0;
    tm
}

/// Seconds since the epoch (the fixture time in fixture builds).
pub fn now() -> sys::time_t {
    match FIXTURE_NOW {
        Some(fixed) => mktime(fixture_tm(fixed)),
        None => utc_now(),
    }
}

/// The real UTC epoch, ignoring fixtures.
pub fn utc_now() -> sys::time_t {
    // SAFETY: NULL is allowed for the output pointer.
    unsafe { sys::time(core::ptr::null_mut()) }
}

/// Current local broken-down time.
pub fn localtime() -> sys::tm {
    match FIXTURE_NOW {
        Some(fixed) => fixture_tm(fixed),
        None => local(utc_now()),
    }
}

/// Local broken-down time for an epoch timestamp.
pub fn local(time: sys::time_t) -> sys::tm {
    // SAFETY: localtime returns a pointer to a static buffer, copied out at once.
    unsafe { *sys::localtime(&time) }
}

/// Epoch timestamp for a local broken-down time.
pub fn mktime(mut tm: sys::tm) -> sys::time_t {
    // SAFETY: tm is a valid, exclusively borrowed struct.
    unsafe { sys::mktime(&mut tm) }
}

/// Current battery state.
pub fn battery_state() -> BatteryChargeState {
    match FIXTURE_BATTERY {
        Some((percent, charging)) => {
            BatteryChargeState { charge_percent: percent, is_charging: charging, is_plugged: charging }
        }
        None => APP.battery_state.peek(),
    }
}

/// Whether the battery state is pinned by a fixture.
pub const fn battery_is_fixture() -> bool {
    FIXTURE_BATTERY.is_some()
}
