//! The floating capsule. It is a Wayland layer surface that never takes keyboard focus and
//! lets clicks pass through, so pasting always lands in the app the user was in.
//!
//! Visual tokens, 11-bar voice level response, pulsing orb, processing arc, smooth width
//! transitions, and single-line left-trimming come from `pickforge-ui-tokens` (v3.2.0).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{self as gtk, cairo, gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use pickforge_ui_tokens::{
    Colors, VOICE_BAR_COUNT, VOICE_HEIGHT_PX, VOICE_MIN_WIDTH_PX, VoicePhase, VoiceVisualState,
    trim_single_line_tail,
};

use crate::audio::Level;
use crate::pipeline::UiEvent;

const WIDTH: i32 = VOICE_MIN_WIDTH_PX as i32;
#[cfg(test)]
const MAX_WIDTH: i32 = pickforge_ui_tokens::VOICE_MAX_WIDTH_PX as i32;
const HEIGHT: i32 = VOICE_HEIGHT_PX as i32;
/// Anchored bottom-center so it stays clear of any top-anchored Brontes overlay.
const BOTTOM_MARGIN: i32 = 64;
const BAR_WIDTH: f64 = 3.0;
const BAR_GAP: f64 = 3.0;
const ORB_X: f64 = 20.0;
const BARS_LEFT: f64 = 34.0;
const TEXT_LEFT: i32 = 108;
const TEXT_RIGHT: i32 = 58;
const TIMER_RIGHT: i32 = 16;
const SAMPLE_EVERY_US: i64 = 33_000;
const NOTICE_TIME: Duration = Duration::from_millis(2600);
const SURFACE_ALPHA: f64 = Colors::OVERLAY_SURFACE_ALPHA;

type Rgb = (f64, f64, f64);

/// Capsule colors sourced directly from `pickforge-ui-tokens` (v3.2.0).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Theme {
    surface: Rgb,
    accent: Rgb,
    marble: Rgb,
    text: Rgb,
    muted: Rgb,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            surface: Colors::SURFACE_2.as_f64_tuple(),
            accent: Colors::EMBER.as_f64_tuple(),
            marble: Colors::MARBLE.as_f64_tuple(),
            text: Colors::INK.as_f64_tuple(),
            muted: Colors::MUTED.as_f64_tuple(),
        }
    }
}

impl Theme {
    fn css(&self) -> String {
        let (r, g, b) = self.text;
        let (mr, mg, mb) = self.muted;
        format!(
            "window.lalia {{ background: transparent; }}\n\
             label.notice, label.live {{ color: rgb({r}, {g}, {b}); font-family: 'Geist', 'Inter', sans-serif; font-size: 12px; }}\n\
             label.live {{ font-size: 13px; }}\n\
             label.timer {{ color: rgb({mr}, {mg}, {mb}); font-family: 'Geist Mono', 'JetBrains Mono', monospace; font-size: 11px; font-variant-numeric: tabular-nums; }}",
            r = (r * 255.0).round(),
            g = (g * 255.0).round(),
            b = (b * 255.0).round(),
            mr = (mr * 255.0).round(),
            mg = (mg * 255.0).round(),
            mb = (mb * 255.0).round()
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Hidden,
    Listening { raw: bool },
    Thinking { raw: bool },
    Notice,
}

struct View {
    mode: Mode,
    theme: Theme,
    voice: VoiceVisualState,
    reduced_motion: bool,
    now_us: i64,
    started_us: i64,
    last_second: i64,
    last_sample_us: i64,
    last_draw_us: i64,
    notice_id: u64,
    text: String,
    width: i32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            mode: Mode::Hidden,
            theme: Theme::default(),
            voice: VoiceVisualState::default(),
            reduced_motion: false,
            now_us: 0,
            started_us: 0,
            last_second: -1,
            last_sample_us: 0,
            last_draw_us: 0,
            notice_id: 0,
            text: String::new(),
            width: WIDTH,
        }
    }
}

#[derive(Clone)]
struct Widgets {
    window: gtk::ApplicationWindow,
    area: gtk::DrawingArea,
    label: gtk::Label,
    live: gtk::Label,
    timer: gtk::Label,
    view: Rc<RefCell<View>>,
    level: Level,
    tick: Rc<RefCell<Option<gtk::TickCallbackId>>>,
}

pub fn check_supported() -> anyhow::Result<()> {
    gtk::init()?;
    if !gtk4_layer_shell::is_supported() {
        anyhow::bail!(
            "Lalia needs a Wayland compositor with wlr-layer-shell support (Hyprland, wlroots, or KDE)"
        );
    }
    Ok(())
}

pub fn run(events: async_channel::Receiver<UiEvent>, level: Level) {
    let app = gtk::Application::builder()
        .application_id("dev.pickforge.Lalia")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        std::mem::forget(app.hold());
        build(app, events.clone(), level.clone());
    });
    app.run_with_args::<&str>(&[]);
}

fn detect_reduced_motion() -> bool {
    let gtk_disabled = gtk::Settings::default().is_some_and(|s| !s.is_gtk_enable_animations());
    let env_disabled = std::env::var_os("REDUCED_MOTION")
        .is_some_and(|v| !v.is_empty() && v != "0" && v != "false");
    gtk_disabled || env_disabled
}

fn build(app: &gtk::Application, events: async_channel::Receiver<UiEvent>, level: Level) {
    install_css();
    let window = make_layer_window(app);
    let view = Rc::new(RefCell::new(View {
        reduced_motion: detect_reduced_motion(),
        ..View::default()
    }));
    let area = make_drawing_area(&view);
    let (label, live, timer) = make_labels();
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&area));
    overlay.add_overlay(&label);
    overlay.add_overlay(&live);
    overlay.add_overlay(&timer);
    window.set_child(Some(&overlay));

    let widgets = Widgets {
        window,
        area,
        label,
        live,
        timer,
        view,
        level,
        tick: Rc::new(RefCell::new(None)),
    };
    glib::spawn_future_local(async move {
        while let Ok(event) = events.recv().await {
            apply(&widgets, event);
        }
    });
}

fn make_layer_window(app: &gtk::Application) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::new(app);
    window.add_css_class("lalia");
    window.set_default_size(WIDTH, HEIGHT);
    window.set_resizable(false);
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some("lalia"));
    window.set_anchor(Edge::Bottom, true);
    window.set_margin(Edge::Bottom, BOTTOM_MARGIN);
    window.set_keyboard_mode(KeyboardMode::None);
    window.connect_realize(|window| {
        if let Some(surface) = window.surface() {
            surface.set_input_region(Some(&cairo::Region::create()));
        }
    });
    window
}

fn make_drawing_area(view: &Rc<RefCell<View>>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(WIDTH)
        .content_height(HEIGHT)
        .build();
    let draw_view = Rc::clone(view);
    area.set_draw_func(move |_, cr, width, height| {
        draw(cr, f64::from(width), f64::from(height), &draw_view.borrow())
    });
    area
}

fn make_labels() -> (gtk::Label, gtk::Label, gtk::Label) {
    let label = gtk::Label::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    label.add_css_class("notice");
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_max_width_chars(30);

    let live = gtk::Label::builder()
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Center)
        .margin_start(TEXT_LEFT)
        .margin_end(TEXT_RIGHT)
        .xalign(0.0)
        .single_line_mode(true)
        .visible(false)
        .build();
    live.add_css_class("live");
    live.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    live.set_direction(gtk::TextDirection::Ltr);

    let timer = gtk::Label::builder()
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .margin_end(TIMER_RIGHT)
        .single_line_mode(true)
        .visible(false)
        .build();
    timer.add_css_class("timer");
    (label, live, timer)
}

fn format_elapsed(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn install_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&Theme::default().css());
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Updates shared voice visual state and returns whether a redraw is due (~30 fps cap).
fn tick(view: &mut View, now_us: i64, level: &Level) -> bool {
    view.now_us = now_us;
    if view.reduced_motion {
        return false;
    }
    match view.mode {
        Mode::Listening { .. } => {
            if view.last_sample_us != 0 && now_us - view.last_sample_us < SAMPLE_EVERY_US {
                return false;
            }
            let dt_ms = if view.last_sample_us == 0 {
                33.0
            } else {
                ((now_us - view.last_sample_us) as f32 / 1000.0).clamp(1.0, 120.0)
            };
            view.last_sample_us = now_us;
            view.last_draw_us = now_us;
            let lvl = bar_height(f32::from_bits(level.load(Ordering::Relaxed)));
            view.voice.step(lvl, dt_ms, false);
            true
        }
        Mode::Thinking { .. } => {
            if view.last_draw_us != 0 && now_us - view.last_draw_us < SAMPLE_EVERY_US {
                return false;
            }
            let dt_ms = if view.last_draw_us == 0 {
                33.0
            } else {
                ((now_us - view.last_draw_us) as f32 / 1000.0).clamp(1.0, 120.0)
            };
            view.last_draw_us = now_us;
            view.voice.step(0.0, dt_ms, false);
            true
        }
        Mode::Hidden | Mode::Notice => false,
    }
}

/// Attaches the GTK frame-clock tick only while animating, so idle, notice, and reduced-motion
/// states cause zero idle wakeups.
fn sync_tick(widgets: &Widgets, animate: bool) {
    let reduced = widgets.view.borrow().reduced_motion;
    if !animate || reduced {
        if let Some(id) = widgets.tick.borrow_mut().take() {
            id.remove();
        }
        return;
    }
    if widgets.tick.borrow().is_some() {
        return;
    }
    let view = Rc::clone(&widgets.view);
    let level = widgets.level.clone();
    let timer = widgets.timer.clone();
    let window = widgets.window.clone();
    let slot = Rc::clone(&widgets.tick);
    let id = widgets.area.add_tick_callback(move |area, clock| {
        let (stop, redraw, target_width) = {
            let mut view = view.borrow_mut();
            if matches!(view.mode, Mode::Hidden | Mode::Notice) || view.reduced_motion {
                (true, false, view.width)
            } else {
                let now_us = clock.frame_time();
                update_elapsed_timer(&mut view, now_us, &timer);
                let redraw = tick(&mut view, now_us, &level);
                let w = view.voice.width_px().round() as i32;
                view.width = view.width.max(w);
                (false, redraw, view.width)
            }
        };
        if stop {
            *slot.borrow_mut() = None;
            return glib::ControlFlow::Break;
        }
        if area.content_width() != target_width {
            area.set_content_width(target_width);
            window.set_default_size(target_width, HEIGHT);
        }
        if redraw {
            area.queue_draw();
        }
        glib::ControlFlow::Continue
    });
    *widgets.tick.borrow_mut() = Some(id);
}

fn update_elapsed_timer(view: &mut View, now_us: i64, timer: &gtk::Label) {
    if !matches!(view.mode, Mode::Listening { .. }) {
        return;
    }
    if view.started_us == 0 {
        view.started_us = now_us;
    }
    let elapsed = (now_us - view.started_us).max(0) / 1_000_000;
    if elapsed != view.last_second {
        view.last_second = elapsed;
        timer.set_text(&format_elapsed(elapsed as u64));
    }
}

/// Maps microphone RMS to 0..1. The curve lifts quiet speech so the bars react to it.
fn bar_height(rms: f32) -> f32 {
    (rms * 14.0).clamp(0.0, 1.0).powf(0.6)
}

fn update_view_for_event(view: &mut View, event: &UiEvent) -> u64 {
    let reduced = view.reduced_motion;
    match event {
        UiEvent::Listening { raw } => {
            view.mode = Mode::Listening { raw: *raw };
            view.voice
                .set_phase(VoicePhase::Listening { raw: *raw }, reduced);
            view.voice.step(0.4, 33.0, reduced);
            view.started_us = 0;
            view.last_second = -1;
            view.last_sample_us = 0;
            view.last_draw_us = 0;
            view.text.clear();
        }
        UiEvent::Thinking { raw } => {
            view.mode = Mode::Thinking { raw: *raw };
            view.voice
                .set_phase(VoicePhase::Processing { raw: *raw }, reduced);
            view.voice.step(0.0, 33.0, reduced);
            view.last_draw_us = 0;
        }
        UiEvent::Hidden => {
            view.mode = Mode::Hidden;
            view.voice.set_phase(VoicePhase::Hidden, reduced);
        }
        UiEvent::Notice(_) => {
            view.mode = Mode::Notice;
            view.voice.set_phase(VoicePhase::Error, reduced);
            view.notice_id += 1;
            view.text.clear();
        }
        UiEvent::Live(_) => {}
    }
    view.notice_id
}

fn apply(widgets: &Widgets, event: UiEvent) {
    if let UiEvent::Live(text) = event {
        show_text(widgets, text);
        return;
    }
    let (notice, reduced, accessible) = {
        let mut view = widgets.view.borrow_mut();
        let notice = update_view_for_event(&mut view, &event);
        (
            notice,
            view.reduced_motion,
            view.voice.phase.accessible_label(),
        )
    };
    match event {
        UiEvent::Hidden => {
            sync_tick(widgets, false);
            widgets.timer.set_visible(false);
            widgets.window.set_visible(false);
            clear_text(widgets);
        }
        UiEvent::Notice(text) => {
            sync_tick(widgets, false);
            clear_text(widgets);
            widgets.timer.set_visible(false);
            widgets.label.set_text(&text);
            widgets.label.set_visible(true);
            widgets.window.set_visible(true);
            widgets.area.queue_draw();
            hide_notice_later(widgets.clone(), notice);
        }
        UiEvent::Listening { .. } => {
            clear_text(widgets);
            widgets.label.set_visible(false);
            set_status_badge(widgets, if reduced { accessible } else { "00:00" }, true);
            widgets.window.set_visible(true);
            widgets.area.queue_draw();
            sync_tick(widgets, true);
        }
        UiEvent::Thinking { .. } => {
            widgets.label.set_visible(false);
            let show_badge = reduced || widgets.view.borrow().text.is_empty();
            set_status_badge(widgets, accessible, show_badge);
            widgets.window.set_visible(true);
            widgets.area.queue_draw();
            sync_tick(widgets, true);
        }
        UiEvent::Live(_) => {}
    }
}

fn badge_end_margin(badge_width: i32, visible: bool) -> i32 {
    if visible {
        (TIMER_RIGHT + badge_width.max(0) + 12).max(TEXT_RIGHT)
    } else {
        TIMER_RIGHT
    }
}

/// Updates the right-side timer/status badge and reserves its measured width so live text never overlaps it.
fn set_status_badge(widgets: &Widgets, text: &str, visible: bool) {
    widgets.timer.set_text(text);
    widgets.timer.set_visible(visible);
    let badge_w = if visible {
        widgets.timer.create_pango_layout(Some(text)).pixel_size().0
    } else {
        0
    };
    widgets
        .live
        .set_margin_end(badge_end_margin(badge_w, visible));
}

/// Shows live text on one fixed-height line, growing smoothly via `VoiceVisualState` up to `MAX_WIDTH`
/// and trimming from the left on word boundaries.
fn show_text(widgets: &Widgets, text: String) {
    if !matches!(widgets.view.borrow().mode, Mode::Listening { .. }) {
        return;
    }
    if text.trim().is_empty() {
        if !widgets.view.borrow().text.is_empty() {
            clear_text(widgets);
        }
        return;
    }
    let (reduced, target_width, display_text) = {
        let mut view = widgets.view.borrow_mut();
        let reduced = view.reduced_motion;
        let normalized = trim_single_line_tail(&text, 64);
        view.voice
            .set_text_width(normalized.chars().count(), reduced);
        let next_w = view.voice.width_px().round() as i32;
        if reduced {
            view.width = view.width.max(next_w);
        }
        view.text = normalized.clone();
        (reduced, view.width, normalized)
    };
    widgets.live.set_text(&display_text);
    widgets.live.set_visible(true);
    if reduced {
        resize(widgets, target_width);
    }
}

fn clear_text(widgets: &Widgets) {
    let mut view = widgets.view.borrow_mut();
    view.text.clear();
    view.width = WIDTH;
    // Snap width immediately on clear so subsequent ticks never re-expand a cleared capsule.
    view.voice.set_text_width(0, true);
    drop(view);
    widgets.live.set_visible(false);
    widgets.live.set_text("");
    resize(widgets, WIDTH);
}

fn resize(widgets: &Widgets, width: i32) {
    if widgets.area.content_width() != width {
        widgets.area.set_content_width(width);
        widgets.window.set_default_size(width, HEIGHT);
    }
}

fn hide_notice_later(widgets: Widgets, notice: u64) {
    glib::timeout_add_local_once(NOTICE_TIME, move || {
        let current = {
            let view = widgets.view.borrow();
            view.mode == Mode::Notice && view.notice_id == notice
        };
        if current {
            widgets.view.borrow_mut().mode = Mode::Hidden;
            widgets.window.set_visible(false);
        }
    });
}

fn draw(cr: &cairo::Context, width: f64, height: f64, view: &View) {
    let theme = view.theme;
    capsule(cr, 0.0, 0.0, width, height);
    let (r, g, b) = theme.surface;
    cr.set_source_rgba(r, g, b, SURFACE_ALPHA);
    let _ = cr.fill();
    let color = view.voice.phase.accent_color().as_f64_tuple();
    match view.mode {
        Mode::Listening { .. } => {
            draw_orb(cr, ORB_X, height / 2.0, view.voice.orb_pulse, color);
            draw_bars(cr, BARS_LEFT, height, &view.voice.bars, color);
        }
        Mode::Thinking { .. } => {
            draw_processing_arc(
                cr,
                ORB_X,
                height / 2.0,
                view.voice.processing_arc_rad,
                color,
            );
            draw_bars(cr, BARS_LEFT, height, &view.voice.bars, color);
        }
        Mode::Hidden | Mode::Notice => {}
    }
}

fn draw_orb(cr: &cairo::Context, cx: f64, cy: f64, pulse: f32, (r, g, b): Rgb) {
    let radius = 4.2 + f64::from(pulse) * 2.2;
    cr.set_source_rgba(r, g, b, 0.24);
    cr.arc(cx, cy, radius + 3.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill();
    cr.set_source_rgb(r, g, b);
    cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
    let _ = cr.fill();
}

fn draw_processing_arc(cr: &cairo::Context, cx: f64, cy: f64, angle: f32, (r, g, b): Rgb) {
    cr.set_source_rgba(r, g, b, 0.22);
    cr.set_line_width(2.2);
    cr.arc(cx, cy, 6.5, 0.0, std::f64::consts::TAU);
    let _ = cr.stroke();
    cr.set_source_rgb(r, g, b);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.arc(
        cx,
        cy,
        6.5,
        f64::from(angle),
        f64::from(angle) + std::f64::consts::PI * 0.85,
    );
    let _ = cr.stroke();
}

#[cfg(test)]
fn bars_width(count: usize) -> f64 {
    count as f64 * (BAR_WIDTH + BAR_GAP) - BAR_GAP
}

fn capsule(cr: &cairo::Context, x: f64, y: f64, width: f64, height: f64) {
    let radius = height / 2.0;
    cr.new_sub_path();
    cr.arc(
        x + width - radius,
        y + radius,
        radius,
        -std::f64::consts::FRAC_PI_2,
        std::f64::consts::FRAC_PI_2,
    );
    cr.arc(
        x + radius,
        y + radius,
        radius,
        std::f64::consts::FRAC_PI_2,
        3.0 * std::f64::consts::FRAC_PI_2,
    );
    cr.close_path();
}

fn draw_bars(
    cr: &cairo::Context,
    left: f64,
    height: f64,
    bars: &[f32; VOICE_BAR_COUNT],
    (r, g, b): Rgb,
) {
    cr.set_source_rgb(r, g, b);
    cr.set_line_width(BAR_WIDTH);
    cr.set_line_cap(cairo::LineCap::Round);
    let start = left + BAR_WIDTH / 2.0;
    let span = height - 18.0;
    for (index, &level) in bars.iter().enumerate() {
        let x = start + index as f64 * (BAR_WIDTH + BAR_GAP);
        let half = (f64::from(level) * span).max(1.0) / 2.0;
        cr.move_to(x, height / 2.0 - half);
        cr.line_to(x, height / 2.0 + half);
    }
    let _ = cr.stroke();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_height_is_bounded_and_rises_with_level() {
        assert_eq!(bar_height(0.0), 0.0);
        assert!(bar_height(0.01) < bar_height(0.05));
        assert_eq!(bar_height(5.0), 1.0);
    }

    #[test]
    fn voice_width_grows_smoothly_and_badge_margin_clears_long_labels() {
        let level = Level::default();
        let mut view = View::default();
        update_view_for_event(&mut view, &UiEvent::Listening { raw: false });
        view.voice.set_text_width(64, false);
        assert_eq!(view.voice.width_px().round() as i32, WIDTH);
        assert!(tick(&mut view, 100_000, &level));
        assert!(tick(&mut view, 160_000, &level));
        let mid = view.voice.width_px().round() as i32;
        assert!(mid > WIDTH && mid < MAX_WIDTH, "mid width {mid}");
        assert!(tick(&mut view, 260_000, &level));
        assert!(tick(&mut view, 380_000, &level));
        assert!(tick(&mut view, 500_000, &level));
        assert_eq!(view.voice.width_px().round() as i32, MAX_WIDTH);
        assert!(BARS_LEFT + bars_width(VOICE_BAR_COUNT) < f64::from(TEXT_LEFT));

        // Snapping on clear keeps width at WIDTH across subsequent ticks.
        view.voice.set_text_width(0, true);
        view.width = WIDTH;
        assert!(tick(&mut view, 550_000, &level));
        assert_eq!(view.voice.width_px().round() as i32, WIDTH);

        // Short timer uses the minimum margin; wider reduced-motion status labels reserve extra clearance.
        assert_eq!(badge_end_margin(30, true), TEXT_RIGHT);
        assert_eq!(badge_end_margin(86, true), TIMER_RIGHT + 86 + 12);
        assert_eq!(badge_end_margin(86, false), TIMER_RIGHT);
    }

    #[test]
    fn elapsed_timer_formats_minutes_and_seconds() {
        assert_eq!(format_elapsed(0), "00:00");
        assert_eq!(format_elapsed(7), "00:07");
        assert_eq!(format_elapsed(65), "01:05");
    }

    #[test]
    fn voice_visual_shares_11_bars_raw_and_ai_roles_and_reduced_motion_still() {
        let level = Level::default();
        let mut view = View::default();
        assert!(!tick(&mut view, 100_000, &level));

        update_view_for_event(&mut view, &UiEvent::Listening { raw: false });
        assert_eq!(view.voice.phase.accent_color(), Colors::EMBER);
        assert_eq!(view.voice.phase.accessible_label(), "Listening");
        assert!(tick(&mut view, 100_000, &level));
        assert!(!tick(&mut view, 110_000, &level));

        update_view_for_event(&mut view, &UiEvent::Listening { raw: true });
        assert_eq!(view.voice.phase.accent_color(), Colors::MARBLE);
        assert_eq!(view.voice.phase.accessible_label(), "Raw dictation");

        // Reduced motion keeps static readout and stops frame redraws
        view.reduced_motion = true;
        update_view_for_event(&mut view, &UiEvent::Thinking { raw: false });
        assert_eq!(view.voice.phase.accessible_label(), "Transcribing");
        assert!(!tick(&mut view, 300_000, &level));
    }
}
