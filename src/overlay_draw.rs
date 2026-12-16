//! Cairo drawing for Lalia's L3 Radial Medallion and Liquid Glass text capsule.
//! Uses an analytical right-edge contour, 3-pass Fresnel rim, and 4-bucket radial bars
//! so frame rendering stays light even when the machine is under heavy load.

use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU};

use gtk4::cairo;
use pickforge_ui_tokens::VOICE_BAR_COUNT;

use crate::calliope_art::{self, Pose};

pub const CANVAS_WIDTH: i32 = 592;
pub const CANVAS_HEIGHT: i32 = 148;
pub const PILL_Y: f64 = 12.0;
pub const PILL_HEIGHT: f64 = 38.0;
pub const MEDALLION_CY: f64 = 96.0;
pub const MEDALLION_R: f64 = 26.0;
pub const CHIN_CY: f64 = 123.0;
pub const CHIN_HEIGHT: f64 = 19.0;

pub type Rgb = (f64, f64, f64);

pub const EMBER: Rgb = (1.0, 122.0 / 255.0, 26.0 / 255.0);
pub const MARBLE: Rgb = (233.0 / 255.0, 230.0 / 255.0, 223.0 / 255.0);
pub const MINT: Rgb = (52.0 / 255.0, 211.0 / 255.0, 153.0 / 255.0);
pub const AMBER: Rgb = (245.0 / 255.0, 158.0 / 255.0, 11.0 / 255.0);

pub const MARBLE_U8: (u8, u8, u8) = (233, 230, 223);
pub const EMBER_U8: (u8, u8, u8) = (255, 122, 26);
pub const MINT_U8: (u8, u8, u8) = (52, 211, 153);
pub const AMBER_U8: (u8, u8, u8) = (245, 158, 11);

const FLEX_START_U: f64 = 0.68;
const SHOULDER_STEPS: usize = 3;
const CAP_STEPS: usize = 11;
const RIGHT_CURVE_LEN: usize = SHOULDER_STEPS + (CAP_STEPS + 1) + SHOULDER_STEPS;

/// Precomputed unit vectors for 24 radial bars (`angle = i * 15deg - 90deg`).
const RADIAL_DIR: [(f64, f64); 24] = [
    (0.0, -1.0),
    (0.25881904510252074, -0.9659258262890683),
    (0.5, -0.8660254037844386),
    (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    (0.8660254037844386, -0.5),
    (0.9659258262890683, -0.25881904510252074),
    (1.0, 0.0),
    (0.9659258262890683, 0.25881904510252074),
    (0.8660254037844386, 0.5),
    (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (0.5, 0.8660254037844386),
    (0.25881904510252074, 0.9659258262890683),
    (0.0, 1.0),
    (-0.25881904510252074, 0.9659258262890683),
    (-0.5, 0.8660254037844386),
    (-FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (-0.8660254037844386, 0.5),
    (-0.9659258262890683, 0.25881904510252074),
    (-1.0, 0.0),
    (-0.9659258262890683, -0.25881904510252074),
    (-0.8660254037844386, -0.5),
    (-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    (-0.5, -0.8660254037844386),
    (-0.25881904510252074, -0.9659258262890683),
];

/// Four alpha tiers for batched radial bar strokes (1-4 strokes instead of 24).
const BAR_BUCKET_ALPHA: [f64; 4] = [0.34, 0.54, 0.74, 0.94];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualMode {
    Hidden,
    Listening { raw: bool },
    Thinking { raw: bool },
    Ready { raw: bool },
    Notice,
}

pub struct DrawFrame<'a> {
    pub mode: VisualMode,
    pub reduced_motion: bool,
    pub anim_secs: f64,
    pub entrance: f64,
    pub shake_x: f64,
    pub pill_width: f64,
    pub has_pill: bool,
    pub surface_energy: f64,
    pub bars: &'a [f32; VOICE_BAR_COUNT],
    pub processing_arc: f32,
    pub chin_width: f64,
    pub bust: Option<&'a cairo::ImageSurface>,
}

pub fn accent_rgb(mode: VisualMode) -> Rgb {
    match mode {
        VisualMode::Listening { raw: true } | VisualMode::Thinking { raw: true } => MARBLE,
        VisualMode::Listening { raw: false } | VisualMode::Thinking { raw: false } => EMBER,
        VisualMode::Ready { .. } => MINT,
        VisualMode::Notice => AMBER,
        VisualMode::Hidden => MARBLE,
    }
}

pub fn bust_spec(mode: VisualMode) -> (Pose, Option<(u8, u8, u8)>) {
    match mode {
        VisualMode::Listening { raw: true } => (Pose::Speaking, None),
        VisualMode::Listening { raw: false } => (Pose::Speaking, Some(EMBER_U8)),
        VisualMode::Thinking { raw: true } => (Pose::Thinking, None),
        VisualMode::Thinking { raw: false } => (Pose::Thinking, Some(EMBER_U8)),
        VisualMode::Ready { .. } => (Pose::Base, Some(MINT_U8)),
        VisualMode::Notice => (Pose::Thinking, Some(AMBER_U8)),
        VisualMode::Hidden => (Pose::Base, None),
    }
}

pub fn render(cr: &cairo::Context, width: f64, frame: &DrawFrame<'_>) {
    if frame.mode == VisualMode::Hidden {
        return;
    }
    let cx = width / 2.0;
    let rise = if frame.reduced_motion {
        0.0
    } else {
        (1.0 - frame.entrance) * 10.0
    };
    let _ = cr.save();
    cr.translate(frame.shake_x, rise);

    if frame.has_pill {
        let bx = cx - frame.pill_width / 2.0;
        draw_liquid_glass_pill(cr, bx, PILL_Y, frame.pill_width, PILL_HEIGHT, frame);
    }
    draw_radial_medallion(cr, cx, MEDALLION_CY, frame);
    draw_chin_chip(cr, cx, CHIN_CY, frame);
    let _ = cr.restore();
}

#[derive(Clone, Copy)]
struct PillGeom {
    bx: f64,
    by: f64,
    bw: f64,
    bh: f64,
    r: f64,
    cx_l: f64,
    cx_r: f64,
    cy: f64,
    flex_x: f64,
}

impl PillGeom {
    fn new(bx: f64, by: f64, bw: f64, bh: f64) -> Self {
        let r = (bh * 0.5).min(19.0);
        let cx_l = bx + r;
        let cx_r = (bx + bw - r).max(cx_l);
        let flex_x = (bx + bw * FLEX_START_U).clamp(cx_l, cx_r);
        Self {
            bx,
            by,
            bw: bw.max(1.0),
            bh,
            r,
            cx_l,
            cx_r,
            cy: by + bh * 0.5,
            flex_x,
        }
    }
}

fn right_mask(u: f64) -> f64 {
    let m = ((u - FLEX_START_U) / (1.0 - FLEX_START_U)).clamp(0.0, 1.0);
    m * m * (3.0 - 2.0 * m)
}

fn right_displacement(ang: f64, u: f64, energy: f64, anim_secs: f64) -> f64 {
    if energy <= 0.001 {
        return 0.0;
    }
    let mask = right_mask(u);
    if mask <= 0.001 {
        return 0.0;
    }
    let ripple = (ang * 2.0 - anim_secs * 5.8).sin() * (1.20 * energy);
    let swell = 1.45 * energy + 0.45 * (anim_secs * 4.2).sin() * energy;
    (swell + ripple) * mask
}

fn compute_right_curve(g: &PillGeom, energy: f64, anim_secs: f64) -> [(f64, f64); RIGHT_CURVE_LEN] {
    let mut pts = [(0.0, 0.0); RIGHT_CURVE_LEN];
    let mut idx = 0usize;

    // Top shoulder from flex_x to cx_r
    for i in 0..SHOULDER_STEPS {
        let frac = i as f64 / SHOULDER_STEPS as f64;
        let x = g.flex_x + (g.cx_r - g.flex_x) * frac;
        let u = (x - g.bx) / g.bw;
        let disp = right_displacement(-FRAC_PI_2, u, energy, anim_secs);
        pts[idx] = (x, g.by - disp);
        idx += 1;
    }

    // Polar right cap (-PI/2 .. +PI/2)
    for i in 0..=CAP_STEPS {
        let ang = -FRAC_PI_2 + (i as f64 / CAP_STEPS as f64) * PI;
        let (ca, sa) = (ang.cos(), ang.sin());
        let base_u = ((g.cx_r + ca * g.r) - g.bx) / g.bw;
        let rad = g.r + right_displacement(ang, base_u, energy, anim_secs);
        pts[idx] = (g.cx_r + ca * rad, g.cy + sa * rad);
        idx += 1;
    }

    // Bottom shoulder from cx_r back to flex_x
    for i in 1..=SHOULDER_STEPS {
        let frac = i as f64 / SHOULDER_STEPS as f64;
        let x = g.cx_r - (g.cx_r - g.flex_x) * frac;
        let u = (x - g.bx) / g.bw;
        let disp = right_displacement(FRAC_PI_2, u, energy, anim_secs);
        pts[idx] = (x, g.by + g.bh + disp);
        idx += 1;
    }

    pts
}

/// Samples the analytical contour (left/middle straight, right end `u > 0.68` flexing).
#[cfg(test)]
pub fn sample_right_mercury_contour(
    bx: f64,
    by: f64,
    bw: f64,
    bh: f64,
    energy: f64,
    anim_secs: f64,
) -> Vec<(f64, f64, f64)> {
    let g = PillGeom::new(bx, by, bw, bh);
    let mut out = Vec::with_capacity(40);
    for i in 0..=8 {
        let ang = FRAC_PI_2 + (i as f64 / 8.0) * PI;
        let x = g.cx_l + ang.cos() * g.r;
        let y = g.cy + ang.sin() * g.r;
        out.push((x, y, (x - g.bx) / g.bw));
    }
    let mid_x = (g.cx_l + g.flex_x) * 0.5;
    out.push((mid_x, g.by, (mid_x - g.bx) / g.bw));
    for (x, y) in compute_right_curve(&g, energy, anim_secs) {
        out.push((x, y, (x - g.bx) / g.bw));
    }
    out.push((mid_x, g.by + g.bh, (mid_x - g.bx) / g.bw));
    out
}

fn trace_curve_points(cr: &cairo::Context, pts: &[(f64, f64)], move_first: bool) {
    if pts.is_empty() {
        return;
    }
    if move_first {
        cr.move_to(pts[0].0, pts[0].1);
    } else {
        cr.line_to(pts[0].0, pts[0].1);
    }
    for i in 1..pts.len().saturating_sub(1) {
        let p = pts[i];
        let nxt = pts[i + 1];
        cr.curve_to(p.0, p.1, p.0, p.1, (p.0 + nxt.0) * 0.5, (p.1 + nxt.1) * 0.5);
    }
    if let Some(&(lx, ly)) = pts.last() {
        cr.line_to(lx, ly);
    }
}

fn trace_pill_path(cr: &cairo::Context, g: &PillGeom, right_pts: Option<&[(f64, f64)]>) {
    cr.new_sub_path();
    if let Some(pts) = right_pts {
        cr.arc(g.cx_l, g.cy, g.r, FRAC_PI_2, 3.0 * FRAC_PI_2);
        trace_curve_points(cr, pts, false);
        cr.line_to(g.cx_l, g.by + g.bh);
    } else {
        cr.arc(g.cx_r, g.cy, g.r, -FRAC_PI_2, FRAC_PI_2);
        cr.arc(g.cx_l, g.cy, g.r, FRAC_PI_2, 3.0 * FRAC_PI_2);
    }
    cr.close_path();
}

fn draw_liquid_glass_pill(
    cr: &cairo::Context,
    bx: f64,
    by: f64,
    bw: f64,
    bh: f64,
    frame: &DrawFrame<'_>,
) {
    let active_energy = if frame.reduced_motion {
        0.0
    } else {
        match frame.mode {
            VisualMode::Listening { .. } => frame.surface_energy,
            VisualMode::Thinking { .. } => 0.38,
            _ => 0.0,
        }
    };
    let g = PillGeom::new(bx, by, bw, bh);
    let curve_buf = compute_right_curve(&g, active_energy, frame.anim_secs);
    let active_curve = (active_energy > 0.001).then_some(curve_buf.as_slice());
    let (ar, ag, ab) = accent_rgb(frame.mode);

    // 1. Dark translucent Liquid Glass body
    trace_pill_path(cr, &g, active_curve);
    let body = cairo::LinearGradient::new(bx, by, bx, by + bh);
    body.add_color_stop_rgba(0.0, 38.0 / 255.0, 38.0 / 255.0, 48.0 / 255.0, 0.84);
    body.add_color_stop_rgba(0.45, 18.0 / 255.0, 18.0 / 255.0, 24.0 / 255.0, 0.90);
    body.add_color_stop_rgba(1.0, 12.0 / 255.0, 12.0 / 255.0, 17.0 / 255.0, 0.94);
    let _ = cr.set_source(&body);
    let _ = cr.fill();

    // 2. Clipped top glass lens sheen + right-edge internal refraction tint
    let _ = cr.save();
    trace_pill_path(cr, &g, active_curve);
    cr.clip();

    let sheen = cairo::LinearGradient::new(bx, by - 1.0, bx, by + bh * 0.44);
    sheen.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.20);
    sheen.add_color_stop_rgba(0.40, 1.0, 1.0, 1.0, 0.04);
    sheen.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.0);
    let _ = cr.set_source(&sheen);
    cr.rectangle(bx - 6.0, by - 6.0, bw + 18.0, bh * 0.50);
    let _ = cr.fill();

    let refr = cairo::RadialGradient::new(bx + bw, g.cy, 1.0, bx + bw - 6.0, g.cy, 34.0);
    let refr_alpha = 0.20 * (0.35 + 0.65 * active_energy.max(0.25));
    refr.add_color_stop_rgba(0.0, ar, ag, ab, refr_alpha);
    refr.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
    let _ = cr.set_source(&refr);
    cr.rectangle(bx + bw - 42.0, by - 6.0, 56.0, bh + 12.0);
    let _ = cr.fill();
    let _ = cr.restore();

    // 3. 3-pass Fresnel Liquid Glass rim (replaces 120 per-segment strokes)
    draw_fresnel_rim(cr, &g, &curve_buf, frame.mode, active_energy);
}

fn draw_fresnel_rim(
    cr: &cairo::Context,
    g: &PillGeom,
    right_pts: &[(f64, f64); RIGHT_CURVE_LEN],
    mode: VisualMode,
    energy: f64,
) {
    let (ar, ag, ab) = accent_rgb(mode);
    let is_confirm = matches!(mode, VisualMode::Ready { .. } | VisualMode::Notice);
    let mid = RIGHT_CURVE_LEN / 2;
    cr.set_line_cap(cairo::LineCap::Round);

    if is_confirm {
        trace_pill_path(cr, g, None);
        cr.set_source_rgba(ar, ag, ab, 0.44);
        cr.set_line_width(1.15);
        let _ = cr.stroke();
    } else {
        // Pass 1: crisp white top specular rim
        cr.new_sub_path();
        cr.arc(g.cx_l, g.cy, g.r, PI, 3.0 * FRAC_PI_2);
        trace_curve_points(cr, &right_pts[..=mid], false);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.28);
        cr.set_line_width(1.15);
        let _ = cr.stroke();

        // Pass 2: subtle white bottom rim
        cr.new_sub_path();
        trace_curve_points(cr, &right_pts[mid..], true);
        cr.arc(g.cx_l, g.cy, g.r, FRAC_PI_2, PI);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    }

    // Pass 3: accent Fresnel rim strictly on the right end (u > 0.68)
    let rim_grad = cairo::LinearGradient::new(g.flex_x - 4.0, g.cy, g.bx + g.bw + 3.0, g.cy);
    let hot = if is_confirm {
        0.96
    } else {
        0.34 + 0.64 * (0.40 + 0.60 * energy)
    };
    rim_grad.add_color_stop_rgba(0.0, ar, ag, ab, 0.0);
    rim_grad.add_color_stop_rgba(0.35, ar, ag, ab, hot * 0.48);
    rim_grad.add_color_stop_rgba(1.0, ar, ag, ab, hot);
    cr.new_sub_path();
    trace_curve_points(cr, right_pts, true);
    let _ = cr.set_source(&rim_grad);
    cr.set_line_width(1.65 + 0.35 * energy);
    let _ = cr.stroke();
}

fn draw_radial_medallion(cr: &cairo::Context, cx: f64, cy: f64, frame: &DrawFrame<'_>) {
    let (ar, ag, ab) = accent_rgb(frame.mode);

    // 1. 24 radial acoustic bars around Calliope's rim (batched in 1-4 strokes)
    if !matches!(frame.mode, VisualMode::Notice | VisualMode::Hidden) {
        draw_radial_bars(cr, cx, cy, frame, (ar, ag, ab));
    }

    // 2. Liquid Glass circular medallion disc
    let disc = cairo::RadialGradient::new(cx - 4.0, cy - 6.0, 2.0, cx, cy, MEDALLION_R);
    disc.add_color_stop_rgba(0.0, 44.0 / 255.0, 44.0 / 255.0, 56.0 / 255.0, 0.88);
    disc.add_color_stop_rgba(0.80, 16.0 / 255.0, 16.0 / 255.0, 22.0 / 255.0, 0.94);
    disc.add_color_stop_rgba(1.0, 12.0 / 255.0, 12.0 / 255.0, 16.0 / 255.0, 0.96);
    cr.arc(cx, cy, MEDALLION_R, 0.0, TAU);
    let _ = cr.set_source(&disc);
    let _ = cr.fill();

    // 3. Crisp 1-bit Bayer 4x4 Calliope bust inside the disc
    if let Some(bust) = frame.bust {
        draw_calliope_bust(cr, cx, cy, bust, frame);
    }

    // 4. Orbital glass rim + comet arc while thinking
    cr.set_line_width(1.5);
    cr.set_source_rgba(ar, ag, ab, 0.82);
    cr.arc(cx, cy, MEDALLION_R - 0.75, 0.0, TAU);
    let _ = cr.stroke();

    if matches!(frame.mode, VisualMode::Thinking { .. }) && !frame.reduced_motion {
        let a0 = f64::from(frame.processing_arc);
        cr.set_line_width(2.4);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_source_rgba(ar, ag, ab, 0.98);
        cr.arc(cx, cy, MEDALLION_R - 0.75, a0, a0 + PI * 0.85);
        let _ = cr.stroke();
    }
}

fn draw_radial_bars(
    cr: &cairo::Context,
    cx: f64,
    cy: f64,
    frame: &DrawFrame<'_>,
    (ar, ag, ab): Rgb,
) {
    let base_r = MEDALLION_R + 3.0;
    cr.set_line_width(2.0);
    cr.set_line_cap(cairo::LineCap::Round);

    if frame.reduced_motion || matches!(frame.mode, VisualMode::Ready { .. }) {
        let len = if frame.reduced_motion { 3.2 } else { 3.8 };
        let alpha = if frame.reduced_motion { 0.42 } else { 0.62 };
        cr.set_source_rgba(ar, ag, ab, alpha);
        for &(dx, dy) in &RADIAL_DIR {
            cr.move_to(cx + dx * base_r, cy + dy * base_r);
            cr.line_to(cx + dx * (base_r + len), cy + dy * (base_r + len));
        }
        let _ = cr.stroke();
        return;
    }

    let mut buckets = [0u32; 4];
    let mut lengths = [0.0_f64; 24];
    for (i, len_slot) in lengths.iter_mut().enumerate() {
        let b = f64::from(frame.bars[i % VOICE_BAR_COUNT]);
        *len_slot = 2.4 + b * 9.5;
        let bucket = (b * 3.99).clamp(0.0, 3.0) as usize;
        buckets[bucket] |= 1u32 << i;
    }

    for (bucket, &mask) in buckets.iter().enumerate() {
        if mask == 0 {
            continue;
        }
        cr.set_source_rgba(ar, ag, ab, BAR_BUCKET_ALPHA[bucket]);
        stroke_bar_bucket(cr, cx, cy, base_r, mask, &lengths);
    }
}

fn stroke_bar_bucket(
    cr: &cairo::Context,
    cx: f64,
    cy: f64,
    base_r: f64,
    mask: u32,
    lengths: &[f64; 24],
) {
    for (i, &(dx, dy)) in RADIAL_DIR.iter().enumerate() {
        if (mask & (1u32 << i)) == 0 {
            continue;
        }
        let r1 = base_r + lengths[i];
        cr.move_to(cx + dx * base_r, cy + dy * base_r);
        cr.line_to(cx + dx * r1, cy + dy * r1);
    }
    let _ = cr.stroke();
}

fn draw_calliope_bust(
    cr: &cairo::Context,
    cx: f64,
    cy: f64,
    bust: &cairo::ImageSurface,
    frame: &DrawFrame<'_>,
) {
    let _ = cr.save();
    cr.arc(cx, cy, MEDALLION_R - 1.5, 0.0, TAU);
    cr.clip();

    let lift = if frame.reduced_motion {
        0.0
    } else if matches!(frame.mode, VisualMode::Listening { .. }) {
        let avg = frame.bars.iter().copied().sum::<f32>() / VOICE_BAR_COUNT as f32;
        -0.8 - f64::from(avg) * 2.0
    } else {
        (frame.anim_secs * 2.0).sin() * 0.8
    };

    let target_w = 40.0;
    let scale = target_w / f64::from(calliope_art::WIDTH);
    let target_h = f64::from(calliope_art::HEIGHT) * scale;
    cr.translate(cx - target_w / 2.0, cy - target_h / 2.0 + lift + 1.0);
    cr.scale(scale, scale);
    let _ = cr.set_source_surface(bust, 0.0, 0.0);
    cr.source().set_filter(cairo::Filter::Nearest);
    let _ = cr.paint();
    let _ = cr.restore();
}

fn draw_chin_chip(cr: &cairo::Context, cx: f64, cy: f64, frame: &DrawFrame<'_>) {
    let (ar, ag, ab) = accent_rgb(frame.mode);
    let w = frame.chin_width.max(28.0);
    let h = CHIN_HEIGHT;
    let x = cx - w / 2.0;
    let r = h / 2.0;

    cr.new_sub_path();
    cr.arc(x + w - r, cy, r, -FRAC_PI_2, FRAC_PI_2);
    cr.arc(x + r, cy, r, FRAC_PI_2, 3.0 * FRAC_PI_2);
    cr.close_path();

    if frame.mode == VisualMode::Notice {
        cr.set_source_rgba(42.0 / 255.0, 30.0 / 255.0, 12.0 / 255.0, 0.95);
    } else {
        cr.set_source_rgba(16.0 / 255.0, 16.0 / 255.0, 22.0 / 255.0, 0.94);
    }
    let _ = cr.fill_preserve();
    cr.set_source_rgba(ar, ag, ab, 0.56);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    match frame.mode {
        VisualMode::Thinking { .. } => {
            let ix = x + 10.5;
            let a0 = if frame.reduced_motion {
                0.0
            } else {
                f64::from(frame.processing_arc)
            };
            cr.set_source_rgba(ar, ag, ab, 0.95);
            cr.set_line_width(1.5);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.arc(ix, cy, 4.0, a0, a0 + PI * 1.25);
            let _ = cr.stroke();
        }
        VisualMode::Ready { .. } => {
            let ix = x + 10.5;
            cr.set_source_rgba(MINT.0, MINT.1, MINT.2, 0.98);
            cr.set_line_width(1.7);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);
            cr.move_to(ix - 3.2, cy + 0.3);
            cr.line_to(ix - 0.8, cy + 2.8);
            cr.line_to(ix + 3.6, cy - 2.6);
            let _ = cr.stroke();
        }
        VisualMode::Notice => {
            cr.set_source_rgba(AMBER.0, AMBER.1, AMBER.2, 0.98);
            cr.set_line_width(1.7);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.move_to(cx, cy - 3.8);
            cr.line_to(cx, cy + 0.5);
            let _ = cr.stroke();
            cr.arc(cx, cy + 3.2, 0.95, 0.0, TAU);
            let _ = cr.fill();
        }
        VisualMode::Listening { .. } | VisualMode::Hidden => {}
    }
}
