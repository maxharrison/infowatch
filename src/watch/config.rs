//! User settings (from the Clay config page) and settings-derived helpers.

use alloc::{ffi::CString, string::String};

use pebble_sdk::{
    GColor,
    color::{GCOLOR_BLACK, GCOLOR_ORANGE, GCOLOR_RED, GCOLOR_WHITE},
    fmt, sys,
};

use crate::{clock, gfx::Font, global::Global, storage, ui::EMERY};

/// Max length (including the NUL) of the second-city label.
pub const SECOND_CITY_LABEL_MAX: usize = 8;

/// Main time font choice; values match `CLAY_TIME_FONT`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimeFont {
    Roboto = 0,
    Leco = 1,
    Bitham = 2,
}

impl TimeFont {
    /// Out-of-range values fall back to Roboto, as in the C app.
    pub const fn from_i16(value: i16) -> Self {
        match value {
            1 => Self::Leco,
            2 => Self::Bitham,
            _ => Self::Roboto,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Config {
    pub time_lead_zero: bool,
    pub prev_week: bool,
    pub show_qt: bool,
    pub show_bt: bool,
    pub show_bt_disconnect: bool,
    pub vibe: bool,
    pub show_am_pm: bool,
    pub time_font: TimeFont,
    pub color_today: GColor,
    pub color_saturday: GColor,
    pub color_sunday: GColor,
    pub color_time: GColor,
    pub day_night_shading: bool,
    pub second_city_enabled: bool,
    /// Minutes from UTC (e.g. Bangkok = +420).
    pub second_city_offset: i16,
    /// NUL-padded label bytes.
    pub second_city_label: [u8; SECOND_CITY_LABEL_MAX],
}

impl Config {
    pub const DEFAULT: Self = Self {
        time_lead_zero: false,
        prev_week: true,
        show_qt: true,
        show_bt: true,
        show_bt_disconnect: true,
        vibe: false,
        show_am_pm: false,
        time_font: TimeFont::Roboto,
        color_today: GCOLOR_BLACK,
        color_saturday: GCOLOR_ORANGE,
        color_sunday: GCOLOR_RED,
        color_time: GCOLOR_WHITE,
        day_night_shading: true,
        second_city_enabled: false,
        second_city_offset: 0,
        second_city_label: [0; SECOND_CITY_LABEL_MAX],
    };

    /// The label bytes up to (not including) the first NUL.
    pub fn second_city_label(&self) -> &[u8] {
        let len = self.second_city_label.iter().position(|&b| b == 0).unwrap_or(SECOND_CITY_LABEL_MAX);
        &self.second_city_label[..len]
    }

    /// Store `label`, truncated to fit with a terminating NUL (like `strncpy`).
    pub fn set_second_city_label(&mut self, label: &[u8]) {
        self.second_city_label = [0; SECOND_CITY_LABEL_MAX];
        let len = label.len().min(SECOND_CITY_LABEL_MAX - 1);
        self.second_city_label[..len].copy_from_slice(&label[..len]);
    }

    // Persisted encoding: the C app's `Config` struct (ARM EABI layout), so
    // settings saved by older releases load unchanged. Configs saved before a
    // field existed are shorter; missing trailing bytes keep their defaults.
    //
    //  0..7  bools: lead_zero, prev_week, show_qt, show_bt, show_bt_disconnect, vibe, show_am_pm
    //  7     padding
    //  8..10 time_font (i16)
    // 10..14 GColor: today, saturday, sunday, time
    // 14,15  bools: day_night_shading, second_city_enabled
    // 16..18 second_city_offset (i16)
    // 18..26 second_city_label (char[8])
    const ENCODED_LEN: usize = 26;

    fn encode(&self) -> [u8; Self::ENCODED_LEN] {
        let mut b = [0u8; Self::ENCODED_LEN];
        b[0] = self.time_lead_zero as u8;
        b[1] = self.prev_week as u8;
        b[2] = self.show_qt as u8;
        b[3] = self.show_bt as u8;
        b[4] = self.show_bt_disconnect as u8;
        b[5] = self.vibe as u8;
        b[6] = self.show_am_pm as u8;
        b[8..10].copy_from_slice(&(self.time_font as i16).to_le_bytes());
        b[10] = self.color_today.argb();
        b[11] = self.color_saturday.argb();
        b[12] = self.color_sunday.argb();
        b[13] = self.color_time.argb();
        b[14] = self.day_night_shading as u8;
        b[15] = self.second_city_enabled as u8;
        b[16..18].copy_from_slice(&self.second_city_offset.to_le_bytes());
        b[18..26].copy_from_slice(&self.second_city_label);
        b
    }

    fn decode(b: &[u8; Self::ENCODED_LEN]) -> Self {
        let mut label = [0u8; SECOND_CITY_LABEL_MAX];
        label.copy_from_slice(&b[18..26]);
        label[SECOND_CITY_LABEL_MAX - 1] = 0;
        Self {
            time_lead_zero: b[0] != 0,
            prev_week: b[1] != 0,
            show_qt: b[2] != 0,
            show_bt: b[3] != 0,
            show_bt_disconnect: b[4] != 0,
            vibe: b[5] != 0,
            show_am_pm: b[6] != 0,
            time_font: TimeFont::from_i16(i16::from_le_bytes([b[8], b[9]])),
            color_today: GColor { argb: b[10] },
            color_saturday: GColor { argb: b[11] },
            color_sunday: GColor { argb: b[12] },
            color_time: GColor { argb: b[13] },
            day_night_shading: b[14] != 0,
            second_city_enabled: b[15] != 0,
            second_city_offset: i16::from_le_bytes([b[16], b[17]]),
            second_city_label: label,
        }
    }
}

static CONFIG: Global<Config> = Global::new();

/// Load settings from storage (defaults for anything never saved).
pub fn load() {
    let mut bytes = Config::DEFAULT.encode();
    storage::read_bytes(&storage::CONFIG, &mut bytes);
    CONFIG.set(Config::decode(&bytes));
    crate::mem_log!("after_config_load");
}

/// Persist settings and make them current.
pub fn save(config: Config) {
    storage::write_bytes(&storage::CONFIG, &config.encode());
    load();
}

/// The current settings.
pub fn get() -> Config {
    CONFIG.get().unwrap_or(Config::DEFAULT)
}

/// Temperatures arrive in Fahrenheit and are always shown in Celsius.
pub fn localize_temp(temp_f: i32) -> i32 {
    f_to_c(temp_f)
}

/// Fahrenheit to Celsius, rounded half away from zero. Integer-only so no
/// soft-float code is linked.
pub const fn f_to_c(temp_f: i32) -> i32 {
    let num = (temp_f - 32) * 5;
    if num >= 0 { (num + 4) / 9 } else { (num - 4) / 9 }
}

/// Format `tm` as a 24-hour "HH:MM" clock, dropping the leading zero unless
/// the user asked for it.
pub fn format_time(tm: &sys::tm) -> CString {
    let lead_zero = get().time_lead_zero;
    let hour = tm.tm_hour;
    let minute = tm.tm_min;
    let text: String = if hour < 10 && !lead_zero {
        fmt!("{}:{}{}", hour, minute / 10, minute % 10)
    } else {
        fmt!("{}{}:{}{}", hour / 10, hour % 10, minute / 10, minute % 10)
    };
    CString::new(text).unwrap_or_default()
}

/// Hour label for the forecast axis (always a 24-hour axis).
pub const fn axis_hour(hour: i32) -> i32 {
    hour % 24
}

/// Index of today's box in the one-week calendar (weeks start on Monday).
pub fn n_today() -> i32 {
    (clock::localtime().tm_wday + 6) % 7
}

/// The configured main time font.
pub fn time_font() -> Font {
    match get().time_font {
        TimeFont::Roboto => Font::RobotoBoldSubset49,
        // emery: use the larger LECO size on the taller screen.
        TimeFont::Leco if EMERY => Font::Leco60NumbersAmPm,
        TimeFont::Leco => Font::Leco42Numbers,
        TimeFont::Bitham => Font::Bitham42MediumNumbers,
    }
}

pub fn highlight_sundays() -> bool {
    get().color_sunday != GCOLOR_WHITE
}

pub fn highlight_saturdays() -> bool {
    get().color_saturday != GCOLOR_WHITE
}

/// `GColorFromHEX`: reduce a 0xRRGGBB colour to Pebble's 2-bit channels.
pub const fn color_from_hex(hex: u32) -> GColor {
    let r = ((hex >> 16) & 0xFF) as u8;
    let g = ((hex >> 8) & 0xFF) as u8;
    let b = (hex & 0xFF) as u8;
    GColor { argb: 0b1100_0000 | ((r >> 6) << 4) | ((g >> 6) << 2) | (b >> 6) }
}
