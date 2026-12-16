//! Cairo drawing for Lalia's L3 Radial Medallion and Liquid Glass text capsule.
//! Keeps every helper focused so `overlay.rs` owns only state, GTK wiring, and animation ticks.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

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

struct ContourPoint {
    x: f64,
    y: f64,
    u: f64,
}

struct PillGeom {
    bx: f64,
    bw: f64,
    cx: f64,
    cy: f64,
    hw: f64,
    hh: f64,
    r: f64,
}

impl PillGeom {
    fn new(bx: f64, by: f64, bw: f64, bh: f64) -> Self {
        Self {
            bx,
            bw,
            cx: bx + bw * 0.5,
            cy: by + bh * 0.5,
            hw: bw * 0.5,
            hh: bh * 0.5,
            r: (bh / 2.0).min(19.0),
        }
    }
}

fn sd_round_box(px: f64, py: f64, g: &PillGeom) -> f64 {
    let qx = (px - g.cx).abs() - (g.hw - g.r);
    let qy = (py - g.cy).abs() - (g.hh - g.r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - g.r
}

/// Samples a closed contour where the left/center stay rock-solid straight and only the right
/// end (`u > 0.68`) carries subtle G2 mercury surface tension (`~1.6..2.4 px`).
pub fn sample_right_mercury_contour(
    bx: f64,
    by: f64,
    bw: f64,
    bh: f64,
    energy: f64,
    anim_secs: f64,
) -> Vec<(f64, f64, f64)> {
    let geom = PillGeom::new(bx, by, bw, bh);
    let spine_half = (geom.hw - geom.r).max(0.0);
    let count = 120usize;
    let mut pts = Vec::with_capacity(count);

    for i in 0..count {
        let theta = (i as f64 / count as f64) * TAU;
        let (ux, uy) = (theta.cos(), theta.sin());
        let ox = geom.cx + (ux * 1.45).clamp(-1.0, 1.0) * spine_half;
        let oy = geom.cy;
        let mut lo = 0.0_f64;
        let mut hi = geom.hh.max(geom.r) + 12.0;
        for _ in 0..11 {
            let mid = (lo + hi) * 0.5;
            let px = ox + ux * mid;
            let py = oy + uy * mid;
            let d = mercury_field(px, py, &geom, energy, anim_secs);
            if d < 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let px = ox + ux * lo;
        let py = oy + uy * lo;
        let u = ((px - bx) / bw.max(1.0)).clamp(0.0, 1.1);
        pts.push((px, py, u));
    }
    pts
}

fn mercury_field(px: f64, py: f64, g: &PillGeom, energy: f64, anim_secs: f64) -> f64 {
    let mut d = sd_round_box(px, py, g);
    if energy <= 0.001 {
        return d;
    }
    let u = ((px - g.bx) / g.bw.max(1.0)).clamp(0.0, 1.08);
    let m = ((u - 0.68) / 0.32).clamp(0.0, 1.0);
    let right_mask = m * m * (3.0 - 2.0 * m);
    if right_mask > 0.001 {
        let ang = (py - g.cy).atan2(px - (g.bx + g.bw - g.r));
        let ripple = (ang * 2.0 - anim_secs * 5.8).sin() * (1.20 * energy);
        let swell = 1.45 * energy + 0.45 * (anim_secs * 4.2).sin() * energy;
        d -= (swell + ripple) * right_mask;
    }
    d
}

fn trace_closed_contour(cr: &cairo::Context, pts: &[ContourPoint]) {
    if pts.len() < 3 {
        return;
    }
    let last = &pts[pts.len() - 1];
    let first = &pts[0];
    cr.new_sub_path();
    cr.move_to((last.x + first.x) * 0.5, (last.y + first.y) * 0.5);
    for i in 0..pts.len() {
        let p = &pts[i];
        let nxt = &pts[(i + 1) % pts.len()];
        let mx = (p.x + nxt.x) * 0.5;
        let my = (p.y + nxt.y) * 0.5;
        cr.curve_to(p.x, p.y, p.x, p.y, mx, my);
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
    let raw_pts = sample_right_mercury_contour(bx, by, bw, bh, active_energy, frame.anim_secs);
    let pts: Vec<ContourPoint> = raw_pts
        .into_iter()
        .map(|(x, y, u)| ContourPoint { x, y, u })
        .collect();

    let (ar, ag, ab) = accent_rgb(frame.mode);
    let cy = by + bh * 0.5;

    // 1. Dark translucent Liquid Glass body
    trace_closed_contour(cr, &pts);
    let body = cairo::LinearGradient::new(bx, by, bx, by + bh);
    body.add_color_stop_rgba(0.0, 38.0 / 255.0, 38.0 / 255.0, 48.0 / 255.0, 0.84);
    body.add_color_stop_rgba(0.45, 18.0 / 255.0, 18.0 / 255.0, 24.0 / 255.0, 0.90);
    body.add_color_stop_rgba(1.0, 12.0 / 255.0, 12.0 / 255.0, 17.0 / 255.0, 0.94);
    let _ = cr.set_source(&body);
    let _ = cr.fill();

    // 2. Clipped top glass lens sheen + right-edge internal refraction tint
    let _ = cr.save();
    trace_closed_contour(cr, &pts);
    cr.clip();

    let sheen = cairo::LinearGradient::new(bx, by - 1.0, bx, by + bh * 0.44);
    sheen.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.20);
    sheen.add_color_stop_rgba(0.40, 1.0, 1.0, 1.0, 0.04);
    sheen.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.0);
    let _ = cr.set_source(&sheen);
    cr.rectangle(bx - 6.0, by - 6.0, bw + 18.0, bh * 0.50);
    let _ = cr.fill();

    let refr = cairo::RadialGradient::new(bx + bw, cy, 1.0, bx + bw - 6.0, cy, 34.0);
    let refr_alpha = 0.20 * (0.35 + 0.65 * active_energy.max(0.25));
    refr.add_color_stop_rgba(0.0, ar, ag, ab, refr_alpha);
    refr.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
    let _ = cr.set_source(&refr);
    cr.rectangle(bx, by - 8.0, bw + 16.0, bh + 16.0);
    let _ = cr.fill();
    let _ = cr.restore();

    // 3. Fresnel Liquid Glass rim: crisp white specular on top/left, accent only on right flex
    draw_fresnel_rim(cr, &pts, cy, (ar, ag, ab), frame.mode, active_energy);
}

fn draw_fresnel_rim(
    cr: &cairo::Context,
    pts: &[ContourPoint],
    cy: f64,
    (ar, ag, ab): Rgb,
    mode: VisualMode,
    energy: f64,
) {
    let is_ready = matches!(mode, VisualMode::Ready { .. });
    let is_notice = mode == VisualMode::Notice;
    cr.set_line_cap(cairo::LineCap::Round);
    for i in 0..pts.len() {
        let p0 = &pts[i];
        let p1 = &pts[(i + 1) % pts.len()];
        let u = (p0.u + p1.u) * 0.5;
        let is_top = (p0.y + p1.y) * 0.5 < cy;
        let m = ((u - 0.66) / 0.34).clamp(0.0, 1.0);
        let hot = if is_ready || is_notice {
            0.35 + 0.65 * m * m
        } else {
            m * m * (0.40 + 0.60 * energy)
        };
        cr.move_to(p0.x, p0.y);
        cr.line_to(p1.x, p1.y);
        if hot > 0.06 {
            cr.set_source_rgba(ar, ag, ab, 0.26 + hot * 0.72);
            cr.set_line_width(1.15 + hot * 0.95);
        } else if is_top {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.28);
            cr.set_line_width(1.15);
        } else {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
            cr.set_line_width(1.0);
        }
        let _ = cr.stroke();
    }
}

fn draw_radial_medallion(cr: &cairo::Context, cx: f64, cy: f64, frame: &DrawFrame<'_>) {
    let (ar, ag, ab) = accent_rgb(frame.mode);

    // 1. 24 radial acoustic bars around Calliope's rim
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
    let count = 24usize;
    let base_r = MEDALLION_R + 3.0;
    cr.set_line_width(2.0);
    cr.set_line_cap(cairo::LineCap::Round);
    for i in 0..count {
        let ang = (i as f64 / count as f64) * TAU - FRAC_PI_2;
        let b = f64::from(frame.bars[i % VOICE_BAR_COUNT]);
        let len = if frame.reduced_motion {
            3.2
        } else if matches!(frame.mode, VisualMode::Ready { .. }) {
            3.8
        } else {
            2.4 + b * 9.5
        };
        let alpha = if frame.reduced_motion {
            0.42
        } else {
            (0.32 + b * 0.62).clamp(0.25, 0.96)
        };
        cr.set_source_rgba(ar, ag, ab, alpha);
        cr.move_to(cx + ang.cos() * base_r, cy + ang.sin() * base_r);
        cr.line_to(
            cx + ang.cos() * (base_r + len),
            cy + ang.sin() * (base_r + len),
        );
        let _ = cr.stroke();
    }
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

    // Minimal state icon inside the chin chip (only when Thinking / Ready / Notice!)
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
