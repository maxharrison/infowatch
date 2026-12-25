//! 24-hour forecast graph: temperature (red; orange on emery), precipitation probability
//! (filled blue), humidity (green), optional night shading, hour labels and
//! the hi/lo temperature labels on the left axis, with the current
//! temperature (bold) centred vertically between them. emery: no humidity or
//! left axis; the temperatures are written on the line instead.

use alloc::ffi::CString;

use pebble_sdk::{
    GColor, GPoint, GRect, GSize, Layer,
    color::{
        GCOLOR_BLACK, GCOLOR_BLUE, GCOLOR_CHROME_YELLOW, GCOLOR_COBALT_BLUE, GCOLOR_DARK_GRAY, GCOLOR_DUKE_BLUE,
        GCOLOR_LIGHT_GRAY, GCOLOR_MALACHITE, GCOLOR_ORANGE, GCOLOR_PICTON_BLUE, GCOLOR_RED, GCOLOR_VIVID_CERULEAN,
        GCOLOR_WHITE,
    },
    fmt, sys,
};

use super::{COLOR, EMERY, event, if_color};
use crate::{
    clock, config,
    gfx::{self, Align, Font, Gfx, Overflow},
    global::Global,
    storage::{self, MAX_FORECAST_ENTRIES},
};

const LEFT_AXIS_LABEL_STRIP_MIN_W: i16 = 15;
const LEFT_AXIS_LABEL_TO_GRAPH_GAP: i16 = 2;
const TEMP_LABEL_PAD: i16 = 2;
const TEMP_LABEL_FONT: Font = Font::Gothic18;
const CURRENT_TEMP_FONT: Font = Font::Gothic18Bold;
const BOTTOM_AXIS_FONT_OFFSET: i16 = 4; // whitespace at the top of the font
const BOTTOM_AXIS_H: i16 = 10; // height of the hour-label axis
// Margins above/below the temperature plot. emery: room for the labels.
const MARGIN_TEMP_TOP: i16 = if EMERY { 18 } else { 7 };
const MARGIN_TEMP_BOTTOM: i16 = if EMERY { 10 } else { 7 };
// emery: extra bottom space for larger hour labels.
const HOUR_LABEL_MIN_SPACING: i32 = if EMERY { 30 } else { 20 };
const BOTTOM_PAD: i16 = if EMERY { 6 } else { 0 };
const EMERY_AXIS_LABEL_H: i16 = 16;
// emery: temperature labels on the line.
const LINE_LABEL_FONT: Font = Font::Gothic18Bold;
const LINE_LABEL_W: i16 = 40;
const LINE_LABEL_H: i16 = 22;
/// Offset from the line to the top of a label drawn above it.
const LINE_LABEL_ABOVE: i16 = -23;
const NOW_DOT_R: u16 = 5;
/// Space kept between the event marker and a label moved aside for it.
const MARKER_GAP: i16 = 5;

const NIGHT_HATCH_SPACING: i16 = if COLOR { 6 } else { 7 };
const NIGHT_HATCH_COLOR: GColor = if_color(GCOLOR_COBALT_BLUE, GCOLOR_WHITE);
const PRECIP_FILL_COLOR: GColor = if_color(GCOLOR_COBALT_BLUE, GCOLOR_LIGHT_GRAY);
const NIGHT_PRECIP_FILL_COLOR: GColor = if_color(GCOLOR_DUKE_BLUE, GCOLOR_LIGHT_GRAY);
const NIGHT_HATCH_COLOR_PRECIP: GColor = if_color(GCOLOR_BLUE, GCOLOR_WHITE);
const NIGHT_BOUNDARY_COLOR: GColor = if_color(GCOLOR_COBALT_BLUE, GCOLOR_LIGHT_GRAY);
const NIGHT_BOUNDARY_COLOR_PRECIP: GColor = if_color(GCOLOR_VIVID_CERULEAN, GCOLOR_WHITE);
const HUMIDITY_LINE_COLOR: GColor = if_color(GCOLOR_MALACHITE, GCOLOR_WHITE);
const STEP_SECONDS: sys::time_t = 60 * 60;
const DAY_SECONDS: sys::time_t = 24 * 60 * 60;
const MAX_NIGHT_SEGMENTS: usize = 3;

struct State {
    layer: Layer,
    hi: CString,
    lo: CString,
    current: CString,
    /// Width of the hi/lo label strip, and the graph's left inset after it.
    label_strip_w: i16,
    axis_left_w: i16,
}

static STATE: Global<State> = Global::new();

#[derive(Clone, Copy, Default)]
struct NightSegment {
    start: sys::time_t,
    end: sys::time_t,
}

#[derive(Default)]
struct NightSegments {
    count: usize,
    segments: [NightSegment; MAX_NIGHT_SEGMENTS],
}

impl NightSegments {
    fn add(&mut self, start: sys::time_t, end: sys::time_t) {
        if self.count < MAX_NIGHT_SEGMENTS && end > start {
            self.segments[self.count] = NightSegment { start, end };
            self.count += 1;
        }
    }

    fn iter(&self) -> impl Iterator<Item = &NightSegment> {
        self.segments[..self.count].iter()
    }
}

/// The time span the graph covers, and where it is drawn.
struct Graph {
    start: sys::time_t,
    end: sys::time_t,
    /// Plot area (above the hour axis).
    plot: GRect,
}

impl Graph {
    fn x_for_time(&self, t: sys::time_t) -> i16 {
        let left = self.plot.origin.x;
        let right = left + self.plot.size.w;
        if t <= self.start {
            return left;
        }
        if t >= self.end {
            return right;
        }
        // The window is at most 23 hours, so this fits in i32 (and avoids
        // 64-bit division helpers in the binary).
        let elapsed = (t - self.start) as i32;
        let total = (self.end - self.start) as i32;
        left + (elapsed * self.plot.size.w as i32 / total) as i16
    }

    /// Clamped x range of a night segment, if it is visible.
    fn segment_x_range(&self, segment: &NightSegment) -> Option<(i16, i16)> {
        let x0 = self.x_for_time(segment.start).max(self.plot.origin.x);
        let x1 = self.x_for_time(segment.end).min(self.plot.origin.x + self.plot.size.w);
        (x1 > x0).then_some((x0, x1))
    }

    /// x positions of the segment edges that fall strictly inside the graph.
    fn boundary_xs(&self, segment: &NightSegment) -> impl Iterator<Item = i16> {
        [segment.start, segment.end].into_iter().filter(|&t| t > self.start && t < self.end).map(|t| self.x_for_time(t))
    }
}

/// The two stored sun events and the type of the first (0 sunrise, 1
/// sunset), if they are present and consistent.
fn valid_sun_events() -> Option<([sys::time_t; 2], i32)> {
    let times = storage::sun_event_times()?;
    let start_type = storage::sun_event_start_type();
    let valid = (start_type == 0 || start_type == 1) && times[0] > 0 && times[1] > times[0];
    valid.then_some((times, start_type))
}

/// Sunset→sunrise spans overlapping the graph, from the stored sun events
/// repeated a day either side.
fn night_segments(start: sys::time_t, end: sys::time_t) -> NightSegments {
    let mut segments = NightSegments::default();
    if end <= start {
        return segments;
    }
    let Some((times, start_type)) = valid_sun_events() else { return segments };

    // (timestamp, type) for yesterday, today and tomorrow, sorted by time.
    let mut events = [(0 as sys::time_t, 0i32); 6];
    let mut n = 0;
    for day in -1..=1 {
        let offset = day as sys::time_t * DAY_SECONDS;
        events[n] = (times[0] + offset, start_type);
        events[n + 1] = (times[1] + offset, 1 - start_type);
        n += 2;
    }
    events.sort_unstable_by_key(|&(t, _)| t);

    for pair in events.windows(2) {
        if pair[0].1 == 1 && pair[1].1 == 0 {
            segments.add(pair[0].0, pair[1].0);
        }
    }
    segments
}

/// First y at or below `y_start` on the diagonal hatch grid for column `x`,
/// so hatching lines up across separately drawn regions.
fn aligned_hatch_start_y(x: i16, y_start: i16) -> i16 {
    let modulo = (x + y_start).rem_euclid(NIGHT_HATCH_SPACING);
    if modulo == 0 { y_start } else { y_start + (NIGHT_HATCH_SPACING - modulo) }
}

fn draw_hatch_column(gfx: &mut Gfx, x: i16, y_start: i16, y_end: i16) {
    let mut y = aligned_hatch_start_y(x, y_start);
    while y < y_end {
        gfx.draw_pixel(GPoint::new(x, y));
        y += NIGHT_HATCH_SPACING;
    }
}

fn draw_night_regions(gfx: &mut Gfx, graph: &Graph, nights: &NightSegments) {
    gfx.set_stroke_color(NIGHT_HATCH_COLOR);
    let (top, bottom) = (graph.plot.origin.y, graph.plot.origin.y + graph.plot.size.h);
    for (x0, x1) in nights.iter().filter_map(|s| graph.segment_x_range(s)) {
        for x in x0..x1 {
            draw_hatch_column(gfx, x, top, bottom);
        }
    }
}

fn draw_night_boundaries(gfx: &mut Gfx, graph: &Graph, nights: &NightSegments) {
    gfx.set_stroke_color(NIGHT_BOUNDARY_COLOR);
    gfx.set_stroke_width(1);
    let (y0, y1) = (graph.plot.origin.y, graph.plot.origin.y + graph.plot.size.h - 1);
    for segment in nights.iter() {
        for x in graph.boundary_xs(segment) {
            gfx.draw_line(GPoint::new(x, y0), GPoint::new(x, y1));
        }
    }
}

/// y at column `x` of the line through `points`, interpolated between entries
/// and clamped to the top of the plot.
fn line_y(graph: &Graph, points: &[GPoint], x: i16) -> i16 {
    let y = if x <= points[0].x {
        points[0].y
    } else {
        points
            .windows(2)
            .find(|pair| x <= pair[1].x)
            .map(|pair| {
                let (p0, p1) = (pair[0], pair[1]);
                if p1.x == p0.x {
                    p0.y.min(p1.y)
                } else {
                    p0.y + ((p1.y - p0.y) as i32 * (x - p0.x) as i32 / (p1.x - p0.x) as i32) as i16
                }
            })
            .unwrap_or(points[points.len() - 1].y)
    };
    y.max(graph.plot.origin.y)
}

/// Night shading inside the precipitation area: a darker fill (colour only)
/// and a contrasting hatch.
fn draw_night_hatch_over_precip(gfx: &mut Gfx, graph: &Graph, nights: &NightSegments, precip: &[GPoint]) {
    let bottom_exclusive = graph.plot.origin.y + graph.plot.size.h;
    let bottom = bottom_exclusive - 1;
    for (x0, x1) in nights.iter().filter_map(|s| graph.segment_x_range(s)) {
        if COLOR {
            gfx.set_stroke_color(NIGHT_PRECIP_FILL_COLOR);
            for x in x0..x1 {
                let y = line_y(graph, precip, x);
                if y <= bottom {
                    gfx.draw_line(GPoint::new(x, y), GPoint::new(x, bottom));
                }
            }
        }
        gfx.set_stroke_color(NIGHT_HATCH_COLOR_PRECIP);
        for x in x0..x1 {
            draw_hatch_column(gfx, x, line_y(graph, precip, x), bottom_exclusive);
        }
    }
}

fn draw_night_boundaries_over_precip(gfx: &mut Gfx, graph: &Graph, nights: &NightSegments, precip: &[GPoint]) {
    gfx.set_stroke_color(NIGHT_BOUNDARY_COLOR_PRECIP);
    gfx.set_stroke_width(1);
    let bottom = graph.plot.origin.y + graph.plot.size.h - 1;
    for segment in nights.iter() {
        for x in graph.boundary_xs(segment) {
            gfx.draw_line(GPoint::new(x, line_y(graph, precip, x)), GPoint::new(x, bottom));
        }
    }
}

fn label_size(text: &CString, font: Font) -> GSize {
    gfx::text_size(text, font, GRect::new(0, 0, 200, 40), Overflow::Fill, Align::Right)
}

fn temp_label_size(text: &CString) -> GSize {
    label_size(text, TEMP_LABEL_FONT)
}

fn hour_label(hour: i32) -> CString {
    CString::new(fmt!("{}", config::axis_hour(hour))).unwrap_or_default()
}

unsafe extern "C" fn update(layer: *mut sys::Layer, ctx: *mut sys::GContext) {
    crate::mem_log!("forecast_update:enter");
    let Some(mut gfx) = (unsafe { Gfx::from_raw(ctx) }) else { return };
    let bounds = gfx::layer_bounds(layer);
    STATE.with(|state| draw(&mut gfx, bounds, state));
    crate::mem_log!("forecast_update:exit");
}

fn draw(gfx: &mut Gfx, bounds: GRect, state: &State) {
    let num_entries = (storage::num_entries().max(0) as usize).min(MAX_FORECAST_ENTRIES);
    if num_entries < 2 {
        gfx.set_fill_color(GCOLOR_BLACK);
        gfx.fill_rect(bounds);
        return;
    }

    let config = config::get();
    let shading = config.day_night_shading;
    let axis_color = match (COLOR, shading) {
        _ if EMERY => GCOLOR_DARK_GRAY,
        (false, _) => GCOLOR_WHITE,
        (true, true) => GCOLOR_RED,
        (true, false) => GCOLOR_ORANGE,
    };
    let axis_left_w = if EMERY { 0 } else { state.axis_left_w };

    let graph_bounds = GRect::new(axis_left_w, 0, bounds.size.w - axis_left_w, bounds.size.h - BOTTOM_PAD);
    let w = graph_bounds.size.w;
    let h = graph_bounds.size.h;
    let start = storage::forecast_start();
    let graph = Graph {
        start,
        end: start + (num_entries as sys::time_t - 1) * STEP_SECONDS,
        plot: GRect::new(graph_bounds.origin.x, 0, w, h - BOTTOM_AXIS_H),
    };
    let start_hour = clock::local(start).tm_hour;

    let mut temps = [0i16; MAX_FORECAST_ENTRIES];
    let mut precips = [0u8; MAX_FORECAST_ENTRIES];
    let mut humidities = [0u8; MAX_FORECAST_ENTRIES];
    storage::temp_trend(&mut temps[..num_entries]);
    storage::precip_trend(&mut precips[..num_entries]);
    storage::humidity_trend(&mut humidities[..num_entries]);
    let temps = &temps[..num_entries];

    let lo = *temps.iter().min().unwrap_or(&0) as i32;
    let hi = *temps.iter().max().unwrap_or(&0) as i32;
    let range = hi - lo;
    let temp_plot_h = (h - MARGIN_TEMP_TOP - MARGIN_TEMP_BOTTOM - BOTTOM_AXIS_H) as i32;

    let nights = if shading { night_segments(graph.start, graph.end) } else { NightSegments::default() };
    if shading {
        draw_night_regions(gfx, &graph, &nights);
        draw_night_boundaries(gfx, &graph, &nights);
    }

    gfx.set_text_color(if EMERY { GCOLOR_LIGHT_GRAY } else { GCOLOR_WHITE });
    gfx.set_stroke_color(GCOLOR_LIGHT_GRAY);
    gfx.set_stroke_width(1);

    // Entry positions use integer multiply-before-divide on the exact
    // graph_w/span ratio, keeping soft-float out of the binary.
    let graph_w = w as i32;
    let span = num_entries as i32 - 1;
    let entry_x = |i: i32| graph_bounds.origin.x + (i * graph_w / span) as i16;
    // Rounded up: at least HOUR_LABEL_MIN_SPACING pixels between labels.
    let entries_per_label = (((HOUR_LABEL_MIN_SPACING - 1) * span + graph_w) / graph_w).max(1);
    let axis_y = h - BOTTOM_AXIS_H;
    let percent_y = |value: u8| axis_y - (value as i32 * (h - BOTTOM_AXIS_H) as i32 / 100) as i16;

    // Precipitation needs two extra points to close the area underneath.
    let mut points_precip = [GPoint::new(0, 0); MAX_FORECAST_ENTRIES + 2];
    let mut points_humidity = [GPoint::new(0, 0); MAX_FORECAST_ENTRIES];
    let mut points_temp = [GPoint::new(0, 0); MAX_FORECAST_ENTRIES];
    for i in 0..num_entries {
        let x = entry_x(i as i32);
        points_precip[i] = GPoint::new(x, percent_y(precips[i]));
        points_humidity[i] = GPoint::new(x, percent_y(humidities[i]));
        let temp_h = if range > 0 { (temps[i] as i32 - lo) * temp_plot_h / range } else { temp_plot_h / 2 };
        points_temp[i] = GPoint::new(x, h - temp_h as i16 - MARGIN_TEMP_BOTTOM - BOTTOM_AXIS_H);
    }

    // Hour labels (and, off emery, a tick midway between labels).
    let (label_y, label_h) =
        if EMERY { (axis_y, EMERY_AXIS_LABEL_H) } else { (axis_y - BOTTOM_AXIS_FONT_OFFSET, BOTTOM_AXIS_H) };
    for label_i in (0..num_entries as i32).step_by(entries_per_label as usize) {
        let x = entry_x(label_i);
        // emery: the first label would run off the left edge if centred.
        let (label_x, align) = if EMERY && label_i == 0 { (1, Align::Left) } else { (x - 20, Align::Center) };
        gfx.draw_text(
            &hour_label(start_hour + label_i),
            if EMERY { Font::Gothic14Bold } else { Font::Gothic14 },
            GRect::new(label_x, label_y, 40, label_h),
            Overflow::WordWrap,
            align,
        );
        if EMERY {
            gfx.draw_line(GPoint::new(x, axis_y), GPoint::new(x, axis_y + 2));
        } else {
            let midpoint = label_i + entries_per_label / 2;
            if midpoint > label_i && midpoint < label_i + entries_per_label && midpoint < num_entries as i32 {
                let tick_x = entry_x(midpoint);
                gfx.draw_line(GPoint::new(tick_x, axis_y), GPoint::new(tick_x, axis_y + 4));
            }
        }
    }

    // Precipitation area.
    points_precip[num_entries] = GPoint::new(graph_bounds.origin.x + w, axis_y);
    points_precip[num_entries + 1] = GPoint::new(graph_bounds.origin.x, axis_y);
    gfx.set_fill_color(PRECIP_FILL_COLOR);
    gfx.fill_polygon(&mut points_precip[..num_entries + 2]);
    crate::mem_log!("forecast_update:after_precip_area");

    let precip_line = &mut points_precip[..num_entries];
    if shading {
        draw_night_hatch_over_precip(gfx, &graph, &nights, precip_line);
        draw_night_boundaries_over_precip(gfx, &graph, &nights, precip_line);
    }

    // Lines: precipitation, humidity, then temperature on top.
    gfx.set_stroke_color(GCOLOR_PICTON_BLUE);
    gfx.set_stroke_width(1);
    gfx.draw_polyline(precip_line);
    if !EMERY {
        gfx.set_stroke_color(HUMIDITY_LINE_COLOR);
        gfx.draw_polyline(&mut points_humidity[..num_entries]);
    }
    gfx.set_stroke_color(if EMERY { GCOLOR_CHROME_YELLOW } else { if_color(GCOLOR_RED, GCOLOR_WHITE) });
    gfx.set_stroke_width(if EMERY { 5 } else { 3 }); // only odd widths are supported
    gfx.draw_polyline(&mut points_temp[..num_entries]);

    // Axes; off emery the strip left of the graph is painted over to hide plot
    // bleed.
    gfx.set_stroke_color(axis_color);
    gfx.set_stroke_width(1);
    gfx.draw_line(GPoint::new(graph_bounds.origin.x, axis_y), GPoint::new(graph_bounds.origin.x + w, axis_y));
    if EMERY {
        let line = &points_temp[..num_entries];
        let marker_x = event::start().filter(|&t| t > graph.start && t < graph.end).map(|t| graph.x_for_time(t));
        if let Some(x) = marker_x {
            draw_event_marker(gfx, x, line_y(&graph, line, x));
        }
        draw_line_labels(gfx, state, temps, line, w, axis_y, marker_x);
        return;
    }
    gfx.set_fill_color(GCOLOR_BLACK);
    gfx.fill_rect(GRect::new(0, 0, axis_left_w, axis_y));
    gfx.draw_line(GPoint::new(graph_bounds.origin.x, 0), GPoint::new(graph_bounds.origin.x, axis_y));

    // Hi/lo labels.
    gfx.set_text_color(GCOLOR_WHITE);
    let hi_size = temp_label_size(&state.hi);
    let lo_size = temp_label_size(&state.lo);
    let (hi_y, lo_y) = (-3, 22);
    gfx.draw_text(
        &state.hi,
        TEMP_LABEL_FONT,
        GRect::new(0, hi_y, state.label_strip_w, hi_size.h),
        Overflow::Fill,
        Align::Right,
    );
    gfx.draw_text(
        &state.lo,
        TEMP_LABEL_FONT,
        GRect::new(0, lo_y, state.label_strip_w, lo_size.h),
        Overflow::Fill,
        Align::Right,
    );

    // Current temperature, centred halfway between the hi and lo labels.
    let current_size = label_size(&state.current, CURRENT_TEMP_FONT);
    let middle = (hi_y + hi_size.h / 2 + lo_y + lo_size.h / 2) / 2;
    gfx.draw_text(
        &state.current,
        CURRENT_TEMP_FONT,
        GRect::new(0, middle - current_size.h / 2, state.label_strip_w, current_size.h),
        Overflow::Fill,
        Align::Right,
    );
}

/// emery: a dotted line from the top of the graph down to the temperature line.
fn draw_event_marker(gfx: &mut Gfx, x: i16, bottom: i16) {
    gfx.set_fill_color(GCOLOR_VIVID_CERULEAN);
    gfx.fill_round_rect(GRect::new(x - 3, 0, 7, 4), 1);
    for y in (5..bottom - 3).step_by(4) {
        gfx.fill_rect(GRect::new(x, y, 1, 2));
    }
}

/// Left edge for a label drawn above the line, moved from `left` to the side of
/// the event marker if they would overlap.
fn clear_of_marker(left: i16, text: &CString, w: i16, marker_x: Option<i16>) -> i16 {
    let text_w = label_size(text, LINE_LABEL_FONT).w;
    match marker_x {
        Some(x) if x > left - MARKER_GAP && x < left + text_w + MARKER_GAP => {
            let right_side = x + MARKER_GAP;
            if right_side + text_w <= w { right_side } else { x - MARKER_GAP - text_w }
        }
        _ => left,
    }
}

/// emery: a dot and the current temperature at the start of the line, and the
/// hi and lo above their points.
fn draw_line_labels(
    gfx: &mut Gfx,
    state: &State,
    temps: &[i16],
    points: &[GPoint],
    w: i16,
    axis_y: i16,
    marker_x: Option<i16>,
) {
    gfx.set_text_color(GCOLOR_WHITE);
    let now = points[0];
    gfx.set_fill_color(GCOLOR_WHITE);
    gfx.fill_circle(GPoint::new(now.x + 3, now.y), NOW_DOT_R);

    // Below the line if it rises and there is room, otherwise above it.
    let below = temps[2.min(temps.len() - 1)] >= temps[0] && now.y + LINE_LABEL_H <= axis_y + 4;
    let now_y = if below {
        now.y
    } else {
        // Clear the highest part of the line that passes under the label.
        let passed = points.iter().take_while(|p| p.x < LINE_LABEL_W);
        passed.map(|p| p.y).min().unwrap_or(now.y) + LINE_LABEL_ABOVE
    };
    let now_x = if below { 5 } else { clear_of_marker(5, &state.current, w, marker_x) };
    let now_rect = GRect::new(now_x, now_y, LINE_LABEL_W, LINE_LABEL_H);
    gfx.draw_text(&state.current, LINE_LABEL_FONT, now_rect, Overflow::Fill, Align::Left);

    let hi = (0..temps.len()).max_by_key(|&i| (temps[i], core::cmp::Reverse(i))).unwrap_or(0);
    let lo = (0..temps.len()).min_by_key(|&i| temps[i]).unwrap_or(0);
    for (i, text) in [(hi, &state.hi), (lo, &state.lo)] {
        let x = (points[i].x - LINE_LABEL_W / 2).clamp(0, w - LINE_LABEL_W);
        // Skip a label that would cover the current temperature.
        if !below && x < LINE_LABEL_W {
            continue;
        }
        // Centred in the label's box, then moved off the marker.
        let text_x = x + (LINE_LABEL_W - label_size(text, LINE_LABEL_FONT).w) / 2;
        let text_x = clear_of_marker(text_x, text, w, marker_x);
        let rect = GRect::new(text_x, points[i].y + LINE_LABEL_ABOVE, LINE_LABEL_W, LINE_LABEL_H);
        gfx.draw_text(text, LINE_LABEL_FONT, rect, Overflow::Fill, Align::Left);
    }
}

/// A temperature label. emery: with a degree sign.
fn temp_text(temp_f: i32) -> CString {
    CString::new(fmt!("{}{}", config::localize_temp(temp_f), if EMERY { "°" } else { "" })).unwrap_or_default()
}

/// Format the hi/lo labels and size the left strip to fit them.
fn refresh_labels(state: &mut State) {
    state.hi = temp_text(storage::temp_hi());
    state.lo = temp_text(storage::temp_lo());
    state.current = temp_text(storage::current_temp());
    let content_w = temp_label_size(&state.hi)
        .w
        .max(temp_label_size(&state.lo).w)
        .max(label_size(&state.current, CURRENT_TEMP_FONT).w)
        + TEMP_LABEL_PAD;
    state.label_strip_w = content_w.max(LEFT_AXIS_LABEL_STRIP_MIN_W);
    state.axis_left_w = state.label_strip_w + LEFT_AXIS_LABEL_TO_GRAPH_GAP;
}

pub fn create(frame: GRect) -> Layer {
    let layer = gfx::custom_layer(frame, update);
    let mut state = State {
        layer: layer.clone(),
        hi: CString::default(),
        lo: CString::default(),
        current: CString::default(),
        label_strip_w: LEFT_AXIS_LABEL_STRIP_MIN_W,
        axis_left_w: LEFT_AXIS_LABEL_STRIP_MIN_W + LEFT_AXIS_LABEL_TO_GRAPH_GAP,
    };
    refresh_labels(&mut state);
    STATE.set(state);
    crate::mem_log!("after_forecast_layer_create");
    layer
}

pub fn refresh() {
    STATE.with(|state| {
        refresh_labels(state);
        state.layer.mark_dirty();
    });
    crate::mem_log!("after_forecast_refresh");
}

pub fn destroy() {
    STATE.take();
}
