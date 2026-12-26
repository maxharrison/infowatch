//! AppMessage exchange with the phone: the phone says when it is ready, the
//! watch says when to send the recording, and the phone answers with the result.

use alloc::ffi::CString;

use pebble_sdk::{APP, AppMessageError, DictionaryView, InboxSize, Value, error, message_keys};

use crate::ui;

message_keys!(keys);

/// A result code plus up to 200 characters of UTF-8 text.
const INBOX_SIZE: u32 = 1024;
/// One uint8 tuple: 1-byte dictionary header + 7-byte tuple header + 1 byte.
const OUTBOX_SIZE: u32 = 9;
/// Values of `RESULT` (see src/pkjs/index.js).
const RESULT_SENT: i32 = 1;

pub fn init() {
    APP.set_message_handler(received);
    if APP.open_inbox(InboxSize::Exact { inbox: INBOX_SIZE, outbox: OUTBOX_SIZE }).is_err() {
        error!("Unable to open AppMessage");
    }
}

fn received(dict: &mut DictionaryView) {
    if dict.get(keys::READY).is_some() {
        ui::phone_ready(matches!(dict.get(keys::BUZZ), Some(Value::Int(1))));
        return;
    }
    let result = match dict.get(keys::RESULT) {
        Some(Value::Int(value)) => value,
        _ => return,
    };
    let text = match dict.get(keys::TEXT) {
        Some(Value::Str(text)) => CString::from(text.as_c_str()),
        _ => CString::default(),
    };
    ui::finished(result == RESULT_SENT, text);
}

/// Tell the phone to upload the recording. Returns false if it cannot be
/// reached.
pub fn send_recording() -> bool {
    APP.send_message(|dict| dict.set(keys::SEND, 1u8).map_err(|_| AppMessageError::BufferOverflow)).is_ok()
}
