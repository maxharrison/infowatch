// Re-exports the bitmap resource IDs the Rust app draws (src/watch/gfx.rs).
//
// The SDK only generates resource IDs as a C enum in resource_ids.auto.h,
// which Rust cannot see, so they are copied into linkable constants here.
#include <pebble.h>

const uint32_t INFOWATCH_RESOURCE_ID_IMAGE_MUTE = RESOURCE_ID_IMAGE_MUTE;
const uint32_t INFOWATCH_RESOURCE_ID_IMAGE_BT_CONNECT = RESOURCE_ID_IMAGE_BT_CONNECT;
const uint32_t INFOWATCH_RESOURCE_ID_IMAGE_BT_DISCONNECT = RESOURCE_ID_IMAGE_BT_DISCONNECT;
const uint32_t INFOWATCH_RESOURCE_ID_IMAGE_BATTERY_CHARGING = RESOURCE_ID_IMAGE_BATTERY_CHARGING;
