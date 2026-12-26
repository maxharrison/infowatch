//! Drawing helpers over the raw Pebble graphics API.
//!
//! `pebble-sdk` does not wrap GPath, text measurement or bitmap palettes yet,
//! and its safe types keep their raw pointers private. Custom-drawn layers
//! therefore use raw update procs and draw through [`Gfx`]; this module holds
//! all of the app's graphics `unsafe`.

use alloc::boxed::Box;
use core::{ffi::CStr, ptr::NonNull};

use pebble_sdk::{GColor, GPoint, GRect, GSize, Layer, SystemFont, color::GCOLOR_CLEAR, sys};

/// System fonts the app uses, usable both for raw drawing and for TextLayers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Gothic14,
    Gothic14Bold,
    Gothic18,
    Gothic18Bold,
    Gothic24,
    Gothic24Bold,
    RobotoBoldSubset49,
    Leco42Numbers,
    Bitham42MediumNumbers,
}

impl Font {
    fn key(self) -> &'static [u8] {
        match self {
            Self::Gothic14 => sys::FONT_KEY_GOTHIC_14,
            Self::Gothic14Bold => sys::FONT_KEY_GOTHIC_14_BOLD,
            Self::Gothic18 => sys::FONT_KEY_GOTHIC_18,
            Self::Gothic18Bold => sys::FONT_KEY_GOTHIC_18_BOLD,
            Self::Gothic24 => sys::FONT_KEY_GOTHIC_24,
            Self::Gothic24Bold => sys::FONT_KEY_GOTHIC_24_BOLD,
            Self::RobotoBoldSubset49 => sys::FONT_KEY_ROBOTO_BOLD_SUBSET_49,
            Self::Leco42Numbers => sys::FONT_KEY_LECO_42_NUMBERS,
            Self::Bitham42MediumNumbers => sys::FONT_KEY_BITHAM_42_MEDIUM_NUMBERS,
        }
    }

    /// The firmware font handle. System fonts are owned by the firmware and
    /// never freed, so the handle can be used freely.
    fn raw(self) -> sys::GFont {
        // SAFETY: the key is a NUL-terminated firmware font name.
        unsafe { sys::fonts_get_system_font(self.key().as_ptr()) }
    }

    /// The same font as a `pebble-sdk` [`SystemFont`], for TextLayers.
    pub fn system(self) -> SystemFont {
        match self {
            Self::Gothic14 => SystemFont::Gothic14,
            Self::Gothic14Bold => SystemFont::Gothic14Bold,
            Self::Gothic18 => SystemFont::Gothic18,
            Self::Gothic18Bold => SystemFont::Gothic18Bold,
            Self::Gothic24 => SystemFont::Gothic24,
            Self::Gothic24Bold => SystemFont::Gothic24Bold,
            Self::RobotoBoldSubset49 => SystemFont::RobotoBoldSubset49,
            Self::Leco42Numbers => SystemFont::Leco42Numbers,
            Self::Bitham42MediumNumbers => SystemFont::Bitham42MediumNumbers,
        }
    }
}

/// Text overflow behaviour (mirrors `GTextOverflowMode`).
#[derive(Clone, Copy)]
pub enum Overflow {
    WordWrap,
    Fill,
    Ellipsis,
}

impl Overflow {
    const fn raw(self) -> sys::GTextOverflowMode {
        match self {
            Self::WordWrap => sys::GTextOverflowMode_GTextOverflowModeWordWrap,
            Self::Fill => sys::GTextOverflowMode_GTextOverflowModeFill,
            Self::Ellipsis => sys::GTextOverflowMode_GTextOverflowModeTrailingEllipsis,
        }
    }
}

/// Text alignment (mirrors `GTextAlignment`).
#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Align {
    const fn raw(self) -> sys::GTextAlignment {
        match self {
            Self::Left => sys::GTextAlignment_GTextAlignmentLeft,
            Self::Center => sys::GTextAlignment_GTextAlignmentCenter,
            Self::Right => sys::GTextAlignment_GTextAlignmentRight,
        }
    }
}

/// Size of `text` laid out in `bounds` (`graphics_text_layout_get_content_size`).
///
/// With [`Overflow::WordWrap`] and the layer's frame as `bounds`, this matches
/// what `text_layer_get_content_size` reports for a TextLayer.
pub fn text_size(text: &CStr, font: Font, bounds: GRect, overflow: Overflow, align: Align) -> GSize {
    // SAFETY: text is NUL-terminated and the font handle is a valid system font.
    unsafe {
        sys::graphics_text_layout_get_content_size(text.as_ptr(), font.raw(), bounds, overflow.raw(), align.raw())
    }
}

/// Bounds of a layer handed to a raw update proc.
pub fn layer_bounds(layer: *mut sys::Layer) -> GRect {
    // SAFETY: called with the live layer pointer Pebble passed to the update proc.
    unsafe { sys::layer_get_bounds(layer) }
}

/// Signature of a raw layer update proc.
pub type UpdateProc = unsafe extern "C" fn(layer: *mut sys::Layer, ctx: *mut sys::GContext);

/// Create a plain layer drawn by a raw update proc.
pub fn custom_layer(frame: GRect, update: UpdateProc) -> Layer {
    let mut layer = Layer::new(frame).expect("out of memory creating layer");
    layer.set_raw_update_handler(update);
    layer
}

/// Graphics context for one redraw of a custom layer.
pub struct Gfx {
    ctx: NonNull<sys::GContext>,
}

impl Gfx {
    /// Wrap the context passed to a raw update proc.
    ///
    /// # Safety
    /// `ctx` must be the context Pebble passed to the currently running update
    /// proc, and the `Gfx` must not outlive that call.
    pub unsafe fn from_raw(ctx: *mut sys::GContext) -> Option<Self> {
        NonNull::new(ctx).map(|ctx| Self { ctx })
    }

    fn ptr(&mut self) -> *mut sys::GContext {
        self.ctx.as_ptr()
    }

    pub fn set_fill_color(&mut self, color: GColor) {
        unsafe { sys::graphics_context_set_fill_color(self.ptr(), color) }
    }

    pub fn set_stroke_color(&mut self, color: GColor) {
        unsafe { sys::graphics_context_set_stroke_color(self.ptr(), color) }
    }

    pub fn set_text_color(&mut self, color: GColor) {
        unsafe { sys::graphics_context_set_text_color(self.ptr(), color) }
    }

    pub fn set_stroke_width(&mut self, width: u8) {
        unsafe { sys::graphics_context_set_stroke_width(self.ptr(), width) }
    }

    pub fn fill_rect(&mut self, rect: GRect) {
        unsafe { sys::graphics_fill_rect(self.ptr(), rect, 0, sys::GCornerMask_GCornerNone) }
    }

    /// Fill a rectangle with all four corners rounded.
    pub fn fill_round_rect(&mut self, rect: GRect, radius: u16) {
        unsafe { sys::graphics_fill_rect(self.ptr(), rect, radius, sys::GCornerMask_GCornersAll) }
    }

    pub fn fill_circle(&mut self, center: GPoint, radius: u16) {
        unsafe { sys::graphics_fill_circle(self.ptr(), center, radius) }
    }

    pub fn draw_rect(&mut self, rect: GRect) {
        unsafe { sys::graphics_draw_rect(self.ptr(), rect) }
    }

    pub fn draw_line(&mut self, from: GPoint, to: GPoint) {
        unsafe { sys::graphics_draw_line(self.ptr(), from, to) }
    }

    pub fn draw_pixel(&mut self, point: GPoint) {
        unsafe { sys::graphics_draw_pixel(self.ptr(), point) }
    }

    pub fn draw_text(&mut self, text: &CStr, font: Font, bounds: GRect, overflow: Overflow, align: Align) {
        // SAFETY: text is NUL-terminated; NULL attributes are allowed.
        unsafe {
            sys::graphics_draw_text(
                self.ptr(),
                text.as_ptr(),
                font.raw(),
                bounds,
                overflow.raw(),
                align.raw(),
                core::ptr::null_mut(),
            )
        }
    }

    /// Draw a bitmap with `GCompOpSet`, so its clear palette entries stay
    /// transparent, then restore the default `GCompOpAssign`.
    pub fn draw_bitmap_transparent(&mut self, bitmap: &TintedBitmap, rect: GRect) {
        unsafe {
            sys::graphics_context_set_compositing_mode(self.ptr(), sys::GCompOp_GCompOpSet);
            sys::graphics_draw_bitmap_in_rect(self.ptr(), bitmap.raw.as_ptr(), rect);
            sys::graphics_context_set_compositing_mode(self.ptr(), sys::GCompOp_GCompOpAssign);
        }
    }

    pub fn draw_bitmap(&mut self, bitmap: &PaletteBitmap, rect: GRect) {
        unsafe { sys::graphics_draw_bitmap_in_rect(self.ptr(), bitmap.raw.as_ptr(), rect) }
    }

    /// Stroke the open polyline through `points` (`gpath_draw_outline_open`).
    pub fn draw_polyline(&mut self, points: &mut [GPoint]) {
        let mut path = raw_path(points, 0, GPoint::new(0, 0));
        unsafe { sys::gpath_draw_outline_open(self.ptr(), &mut path) }
    }

    /// Fill the polygon through `points` (`gpath_draw_filled`).
    pub fn fill_polygon(&mut self, points: &mut [GPoint]) {
        let mut path = raw_path(points, 0, GPoint::new(0, 0));
        unsafe { sys::gpath_draw_filled(self.ptr(), &mut path) }
    }

    /// Stroke (open) and fill a path after rotating it by `angle`
    /// (`TRIG_MAX_ANGLE` = 360°) about the origin and moving it to `offset`.
    pub fn draw_and_fill_shape(&mut self, points: &mut [GPoint], angle: i32, offset: GPoint, color: GColor) {
        let mut path = raw_path(points, angle, offset);
        unsafe {
            sys::graphics_context_set_stroke_color(self.ptr(), color);
            sys::gpath_draw_outline_open(self.ptr(), &mut path);
            sys::graphics_context_set_fill_color(self.ptr(), color);
            sys::gpath_draw_filled(self.ptr(), &mut path);
        }
    }
}

/// A stack GPath over `points`; Pebble applies rotation/offset while drawing.
fn raw_path(points: &mut [GPoint], rotation: i32, offset: GPoint) -> sys::GPath {
    sys::GPath { num_points: points.len() as u32, points: points.as_mut_ptr(), rotation, offset }
}

/// A 1-bit palettized bitmap resource recoloured to a single foreground
/// colour on a transparent background.
pub struct TintedBitmap {
    raw: NonNull<sys::GBitmap>,
    // The bitmap keeps a pointer to this palette, so it must stay put (boxed)
    // and outlive the bitmap.
    _palette: Box<[GColor; 2]>,
}

impl TintedBitmap {
    /// Load a `1BitPalette` bitmap resource and tint it `color`.
    pub fn load(resource: Resource, color: GColor) -> Option<Self> {
        // SAFETY: the ID comes from the SDK-generated resource table.
        let raw = NonNull::new(unsafe { sys::gbitmap_create_with_resource(resource.id()) })?;
        let mut palette = Box::new([color, GCOLOR_CLEAR]);
        // SAFETY: the palette lives in a Box owned alongside the bitmap and is
        // not freed by the bitmap (free_on_destroy = false).
        unsafe { sys::gbitmap_set_palette(raw.as_ptr(), palette.as_mut_ptr(), false) };
        Some(Self { raw, _palette: palette })
    }

    pub fn bounds(&self) -> GRect {
        unsafe { sys::gbitmap_get_bounds(self.raw.as_ptr()) }
    }
}

impl Drop for TintedBitmap {
    fn drop(&mut self) {
        unsafe { sys::gbitmap_destroy(self.raw.as_ptr()) }
    }
}

/// A 16-colour bitmap built from pixels sent by the phone.
pub struct PaletteBitmap {
    raw: NonNull<sys::GBitmap>,
    // The bitmap keeps a pointer to this palette, as in `TintedBitmap`.
    _palette: Box<[GColor; 16]>,
}

impl PaletteBitmap {
    /// `pixels` holds two pixels per byte, in rows without padding. Returns
    /// `None` if there are too few for the size, or no memory.
    pub fn new(size: GSize, colors: &[u8], pixels: &[u8]) -> Option<Self> {
        let row = (size.w as usize).div_ceil(2);
        if pixels.len() < row * size.h as usize {
            return None;
        }
        let mut palette = Box::new([GCOLOR_CLEAR; 16]);
        for (entry, &argb) in palette.iter_mut().zip(colors) {
            *entry = GColor { argb };
        }
        // SAFETY: the palette is owned alongside the bitmap and not freed by it
        // (free_on_destroy = false). The bitmap holds size.h rows of `stride`
        // bytes, each at least as long as `row`.
        unsafe {
            let raw = NonNull::new(sys::gbitmap_create_blank_with_palette(
                size,
                sys::GBitmapFormat_GBitmapFormat4BitPalette,
                palette.as_mut_ptr(),
                false,
            ))?;
            let stride = sys::gbitmap_get_bytes_per_row(raw.as_ptr()) as usize;
            let data = sys::gbitmap_get_data(raw.as_ptr());
            for (y, source) in pixels.chunks_exact(row).take(size.h as usize).enumerate() {
                core::ptr::copy_nonoverlapping(source.as_ptr(), data.add(y * stride), row);
            }
            Some(Self { raw, _palette: palette })
        }
    }
}

impl Drop for PaletteBitmap {
    fn drop(&mut self) {
        unsafe { sys::gbitmap_destroy(self.raw.as_ptr()) }
    }
}

/// Bitmap resources from package.json.
///
/// The SDK only emits resource IDs as a C enum, so `src/c/resources.c`
/// re-exports the ones the app draws as linkable constants.
#[derive(Clone, Copy)]
pub enum Resource {
    Mute,
    BtConnect,
    BtDisconnect,
    BatteryCharging,
}

unsafe extern "C" {
    static INFOWATCH_RESOURCE_ID_IMAGE_MUTE: u32;
    static INFOWATCH_RESOURCE_ID_IMAGE_BT_CONNECT: u32;
    static INFOWATCH_RESOURCE_ID_IMAGE_BT_DISCONNECT: u32;
    static INFOWATCH_RESOURCE_ID_IMAGE_BATTERY_CHARGING: u32;
}

impl Resource {
    fn id(self) -> u32 {
        // SAFETY: immutable constants defined in src/c/resources.c.
        unsafe {
            match self {
                Self::Mute => INFOWATCH_RESOURCE_ID_IMAGE_MUTE,
                Self::BtConnect => INFOWATCH_RESOURCE_ID_IMAGE_BT_CONNECT,
                Self::BtDisconnect => INFOWATCH_RESOURCE_ID_IMAGE_BT_DISCONNECT,
                Self::BatteryCharging => INFOWATCH_RESOURCE_ID_IMAGE_BATTERY_CHARGING,
            }
        }
    }
}

/// A [`TintedBitmap`] loaded on first use and freed once no longer shown,
/// as the C app did to keep heap use down.
pub struct LazyBitmap {
    resource: Resource,
    color: GColor,
    bitmap: Option<TintedBitmap>,
}

impl LazyBitmap {
    pub const fn new(resource: Resource, color: GColor) -> Self {
        Self { resource, color, bitmap: None }
    }

    /// Free the bitmap unless it is about to be shown.
    pub fn keep_if(&mut self, shown: bool) {
        if !shown {
            self.bitmap = None;
        }
    }

    /// Load (if needed) and return the bitmap.
    pub fn get(&mut self) -> Option<&TintedBitmap> {
        if self.bitmap.is_none() {
            self.bitmap = TintedBitmap::load(self.resource, self.color);
        }
        self.bitmap.as_ref()
    }
}
