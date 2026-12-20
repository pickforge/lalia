//! The floating overlay: Calliope L3 Radial Medallion + infinite right-to-left Liquid Glass ribbon.
//! It is a Wayland layer surface that never takes keyboard focus and lets clicks pass through,
//! so pasting always lands in the app the user was in.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{self as gtk, cairo, gdk, gio, glib, graphene, gsk, pango};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use pickforge_ui_tokens::{Colors, DurationsMs, Transition, VoicePhase, VoiceVisualState};

use crate::audio::Level;
use crate::calliope_art::{self, Pose};
use crate::overlay_draw::{
    self, AMBER, CANVAS_HEIGHT, CANVAS_WIDTH, DrawFrame, EMBER, MARBLE, MARBLE_U8, MINT, Rgb,
    VisualMode,
};
use crate::pipeline::UiEvent;

const MIN_PILL_WIDTH: f64 = 116.0;
const MAX_PILL_WIDTH: f64 = 540.0;
const PILL_PAD_X: f64 = 30.0;
const FADE_LEFT_PX: f64 = 42.0;
/// Anchored bottom-center so it stays clear of any top-anchored overlay.
const BOTTOM_MARGIN: i32 = 48;
const SAMPLE_EVERY_US: i64 = 33_000;
const NOTICE_TIME: Duration = Duration::from_millis(2600);
const READY_TIME: Duration = Duration::from_millis(1100);
const GLYPH_COOL_US: i64 = 320_000;
const CARET_SUFFIX: &str = " ▏";
const CARET_BLINK_US: i64 = 450_000;

struct Theme {
    text: Rgb,
    muted: Rgb,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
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
             label.live {{ color: rgb({r}, {g}, {b}); font-family: 'Geist', 'Inter', sans-serif; font-size: 13px; letter-spacing: -0.15px; }}\n\
             label.notice {{ color: rgb(245, 158, 11); font-family: 'Geist', 'Inter', sans-serif; font-size: 12.5px; }}\n\
             label.timer {{ color: rgb({mr}, {mg}, {mb}); font-family: 'Geist Mono', 'JetBrains Mono', monospace; font-size: 10px; font-variant-numeric: tabular-nums; }}\n\
             label.timer-ready {{ color: rgb(52, 211, 153); }}",
            r = (r * 255.0).round(),
            g = (g * 255.0).round(),
            b = (b * 255.0).round(),
            mr = (mr * 255.0).round(),
            mg = (mg * 255.0).round(),
            mb = (mb * 255.0).round(),
        )
    }
}

struct BustCache {
    pose: Pose,
    accent: Option<(u8, u8, u8)>,
    surface: Option<cairo::ImageSurface>,
}

impl Default for BustCache {
    fn default() -> Self {
        Self {
            pose: Pose::Base,
            accent: None,
            surface: None,
        }
    }
}

impl BustCache {
    fn get(&mut self, mode: VisualMode) -> Option<&cairo::ImageSurface> {
        let (pose, accent) = overlay_draw::bust_spec(mode);
        if self.surface.is_none() || self.pose != pose || self.accent != accent {
            self.pose = pose;
            self.accent = accent;
            self.surface = calliope_art::surface(pose, MARBLE_U8, accent);
        }
        self.surface.as_ref()
    }
}

#[derive(Default)]
struct RibbonCache {
    display: String,
    target_text_width: f64,
    visual_text_width: f64,
    last_viewport_w: i32,
    last_label_x: f64,
    last_caret_on: bool,
    last_fade_key: i32,
    char_x: Vec<(usize, usize, f64)>,
}

impl RibbonCache {
    fn clear(&mut self) {
        self.display.clear();
        self.target_text_width = 0.0;
        self.visual_text_width = 0.0;
        self.last_viewport_w = 0;
        self.last_label_x = f64::NAN;
        self.last_caret_on = false;
        self.last_fade_key = i32::MIN;
        self.char_x.clear();
    }
}

struct View {
    mode: VisualMode,
    voice: VoiceVisualState,
    reduced_motion: bool,
    now_us: i64,
    started_us: i64,
    last_second: i64,
    last_draw_us: i64,
    state_seq: u64,
    target_text: String,
    revealed_chars: usize,
    char_accum: f64,
    char_born_us: Vec<i64>,
    pill_width: f64,
    target_pill_width: f64,
    vel_width: f64,
    surface_energy: f64,
    presence: Transition,
    chin_width: f64,
    ribbon: RibbonCache,
    bust: BustCache,
}

impl Default for View {
    fn default() -> Self {
        Self {
            mode: VisualMode::Hidden,
            voice: VoiceVisualState::default(),
            reduced_motion: false,
            now_us: 0,
            started_us: 0,
            last_second: -1,
            last_draw_us: 0,
            state_seq: 0,
            target_text: String::new(),
            revealed_chars: 0,
            char_accum: 0.0,
            char_born_us: Vec::new(),
            pill_width: MIN_PILL_WIDTH,
            target_pill_width: MIN_PILL_WIDTH,
            vel_width: 0.0,
            surface_energy: 0.0,
            presence: Transition::new(0.0, DurationsMs::STATE),
            chin_width: 46.0,
            ribbon: RibbonCache::default(),
            bust: BustCache::default(),
        }
    }
}

#[derive(Clone)]
struct Widgets {
    window: gtk::ApplicationWindow,
    area: gtk::DrawingArea,
    clip: gtk::ScrolledWindow,
    viewport: gtk::Fixed,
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
    let (clip, viewport, live, timer) = make_labels();
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&area));
    overlay.add_overlay(&clip);
    overlay.add_overlay(&timer);
    window.set_child(Some(&overlay));

    let widgets = Widgets {
        window,
        area,
        clip,
        viewport,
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
    window.set_default_size(CANVAS_WIDTH, CANVAS_HEIGHT);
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
        .content_width(CANVAS_WIDTH)
        .content_height(CANVAS_HEIGHT)
        .build();
    let draw_view = Rc::clone(view);
    area.set_draw_func(move |_, cr, width, _| {
        let mut v = draw_view.borrow_mut();
        let mode = v.mode;
        let anim_secs = v.now_us as f64 / 1_000_000.0;
        let bars = v.voice.bars;
        let processing_arc = v.voice.processing_arc_rad;
        let has_pill = !v.target_text.is_empty();
        let reduced_motion = v.reduced_motion;
        let presence = f64::from(v.presence.value());
        let pill_width = v.pill_width;
        let surface_energy = v.surface_energy;
        let chin_width = v.chin_width;
        let bust = v.bust.get(mode);
        let frame = DrawFrame {
            mode,
            reduced_motion,
            anim_secs,
            presence,
            pill_width,
            has_pill,
            surface_energy,
            bars: &bars,
            processing_arc,
            chin_width,
            bust,
        };
        overlay_draw::render(cr, f64::from(width), &frame);
    });
    area
}

fn make_labels() -> (gtk::ScrolledWindow, gtk::Fixed, gtk::Label, gtk::Label) {
    let clip = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .min_content_width(0)
        .min_content_height(24)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .margin_top(20)
        .overflow(gtk::Overflow::Hidden)
        .can_focus(false)
        .can_target(false)
        .visible(false)
        .build();

    let viewport = gtk::Fixed::builder()
        .overflow(gtk::Overflow::Hidden)
        .build();

    let live = gtk::Label::builder()
        .single_line_mode(true)
        .xalign(0.0)
        .yalign(0.5)
        .build();
    live.add_css_class("live");
    live.set_ellipsize(pango::EllipsizeMode::None);
    live.set_direction(gtk::TextDirection::Ltr);
    viewport.put(&live, 0.0, 0.0);
    clip.set_child(Some(&viewport));

    let timer = gtk::Label::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .margin_top(116)
        .single_line_mode(true)
        .visible(false)
        .build();
    timer.add_css_class("timer");
    (clip, viewport, live, timer)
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

fn should_continue_tick(view: &View) -> bool {
    !view.reduced_motion
        && (matches!(
            view.mode,
            VisualMode::Listening { .. } | VisualMode::Thinking { .. }
        ) || !view.presence.is_settled())
}

/// Advances radial waves, right-edge G2 liquid tension, spring pill width, and right-to-left pull.
fn tick(view: &mut View, now_us: i64, level: &Level) -> bool {
    view.now_us = now_us;
    if view.reduced_motion || view.mode == VisualMode::Hidden {
        return false;
    }
    if view.last_draw_us != 0 && now_us - view.last_draw_us < SAMPLE_EVERY_US {
        return false;
    }
    let dt_ms = if view.last_draw_us == 0 {
        33.0
    } else {
        ((now_us - view.last_draw_us) as f32 / 1000.0).clamp(1.0, 120.0)
    };
    let dt = f64::from(dt_ms) / 1000.0;
    view.last_draw_us = now_us;
    let moving = view.presence.advance(dt_ms, false);

    match view.mode {
        VisualMode::Listening { .. } => {
            let lvl = bar_height(f32::from_bits(level.load(Ordering::Relaxed)));
            view.voice.step(lvl, dt_ms, false);
            step_live_reveal(view, now_us, dt);
            step_pill_spring(view, dt);
            step_visual_width(view, dt);
            view.surface_energy = (view.surface_energy - dt * 1.15).max(0.32);
            true
        }
        VisualMode::Thinking { .. } => {
            view.voice.step(0.0, dt_ms, false);
            step_pill_spring(view, dt);
            step_visual_width(view, dt);
            view.surface_energy = (view.surface_energy - dt * 1.2).max(0.24);
            true
        }
        VisualMode::Notice | VisualMode::Ready { .. } => moving,
        VisualMode::Hidden => false,
    }
}

fn step_live_reveal(view: &mut View, now_us: i64, dt: f64) {
    let total = view.target_text.chars().count();
    if view.revealed_chars >= total {
        return;
    }
    let backlog = total - view.revealed_chars;
    let rate = if backlog > 18 { 68.0 } else { 46.0 };
    view.char_accum += dt * rate;
    let add = view.char_accum.floor() as usize;
    if add == 0 {
        return;
    }
    view.char_accum -= add as f64;
    let next = (view.revealed_chars + add).min(total);
    for _ in view.revealed_chars..next {
        view.char_born_us.push(now_us);
    }
    view.revealed_chars = next;
    view.surface_energy = (view.surface_energy + 0.30).min(1.0);
}

fn step_pill_spring(view: &mut View, dt: f64) {
    let force = (view.target_pill_width - view.pill_width) * 130.0;
    let damp = view.vel_width * 15.5;
    view.vel_width += (force - damp) * dt;
    view.pill_width = (view.pill_width + view.vel_width * dt).clamp(MIN_PILL_WIDTH, MAX_PILL_WIDTH);
}

fn step_visual_width(view: &mut View, dt: f64) {
    let target = view.ribbon.target_text_width;
    if view.reduced_motion || target <= view.ribbon.visual_text_width {
        view.ribbon.visual_text_width = target;
        return;
    }
    let diff = target - view.ribbon.visual_text_width;
    if diff < 0.25 {
        view.ribbon.visual_text_width = target;
    } else {
        let ease = 1.0 - (-12.5 * dt).exp();
        view.ribbon.visual_text_width += diff * ease;
    }
}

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
    let clip = widgets.clip.clone();
    let viewport = widgets.viewport.clone();
    let live = widgets.live.clone();
    let timer = widgets.timer.clone();
    let slot = Rc::clone(&widgets.tick);
    let id = widgets.area.add_tick_callback(move |area, clock| {
        let (stop, redraw) = {
            let mut v = view.borrow_mut();
            let now_us = clock.frame_time();
            if !should_continue_tick(&v) {
                (true, false)
            } else {
                update_elapsed_timer(&mut v, now_us, &timer);
                let dirty = tick(&mut v, now_us, &level);
                if dirty {
                    sync_ribbon(&mut v, &clip, &viewport, &live);
                }
                (!should_continue_tick(&v), dirty)
            }
        };
        if redraw {
            area.queue_draw();
        }
        if stop {
            *slot.borrow_mut() = None;
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
    *widgets.tick.borrow_mut() = Some(id);
}

fn update_elapsed_timer(view: &mut View, now_us: i64, timer: &gtk::Label) {
    if !matches!(view.mode, VisualMode::Listening { .. }) {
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

/// Maps microphone RMS to 0..1. The curve lifts quiet speech so radial bars react smoothly.
fn bar_height(rms: f32) -> f32 {
    (rms * 14.0).clamp(0.0, 1.0).powf(0.6)
}

fn update_view_for_event(view: &mut View, event: &UiEvent) -> u64 {
    let reduced = view.reduced_motion;
    // Grow Calliope inside the fixed ring. Never move the caption or clock.
    let target = match event {
        UiEvent::Listening { .. } => 1.0,
        UiEvent::Thinking { .. } => 0.7,
        UiEvent::Notice(_) => 0.35,
        UiEvent::Ready { .. } | UiEvent::Hidden => 0.0,
        UiEvent::Live(_) => return view.state_seq,
    };
    view.presence
        .set_target(target, reduced || matches!(event, UiEvent::Hidden));
    view.state_seq += 1;
    match event {
        UiEvent::Listening { raw } => {
            view.mode = VisualMode::Listening { raw: *raw };
            view.voice
                .set_phase(VoicePhase::Listening { raw: *raw }, reduced);
            view.voice.step(0.4, 33.0, reduced);
            view.started_us = 0;
            view.last_second = -1;
            view.last_draw_us = 0;
            view.surface_energy = 0.45;
            view.chin_width = 46.0;
            clear_view_text(view);
        }
        UiEvent::Thinking { raw } => {
            view.mode = VisualMode::Thinking { raw: *raw };
            view.voice
                .set_phase(VoicePhase::Processing { raw: *raw }, reduced);
            view.voice.step(0.0, 33.0, reduced);
            view.last_draw_us = 0;
            view.revealed_chars = view.target_text.chars().count();
            view.chin_width = 60.0;
        }
        UiEvent::Ready { raw } => {
            view.mode = VisualMode::Ready { raw: *raw };
            view.voice.step(0.0, 33.0, true);
            view.revealed_chars = view.target_text.chars().count();
            view.pill_width = view.target_pill_width;
            view.ribbon.visual_text_width = view.ribbon.target_text_width;
            view.chin_width = 60.0;
        }
        UiEvent::Hidden => {
            view.mode = VisualMode::Hidden;
            view.voice.set_phase(VoicePhase::Hidden, reduced);
            clear_view_text(view);
        }
        UiEvent::Notice(text) => {
            view.mode = VisualMode::Notice;
            view.voice.set_phase(VoicePhase::Error, reduced);
            view.last_draw_us = 0;
            view.target_text = text.clone();
            view.revealed_chars = text.chars().count();
            view.char_born_us.clear();
            view.ribbon.clear();
            view.chin_width = 28.0;
        }
        UiEvent::Live(_) => {}
    }
    view.state_seq
}

fn clear_view_text(view: &mut View) {
    view.target_text.clear();
    view.revealed_chars = 0;
    view.char_accum = 0.0;
    view.char_born_us.clear();
    view.pill_width = MIN_PILL_WIDTH;
    view.target_pill_width = MIN_PILL_WIDTH;
    view.vel_width = 0.0;
    view.ribbon.clear();
}

fn apply(widgets: &Widgets, event: UiEvent) {
    if let UiEvent::Live(text) = event {
        show_live_text(widgets, text);
        return;
    }
    let seq = update_view_for_event(&mut widgets.view.borrow_mut(), &event);
    match event {
        UiEvent::Hidden => {
            sync_tick(widgets, false);
            widgets.clip.set_visible(false);
            widgets.timer.set_visible(false);
            widgets.window.set_visible(false);
        }
        UiEvent::Notice(_) => apply_notice_widgets(widgets, seq),
        UiEvent::Listening { .. } => apply_listening_widgets(widgets, seq),
        UiEvent::Thinking { .. } => apply_thinking_widgets(widgets),
        UiEvent::Ready { .. } => apply_ready_widgets(widgets, seq),
        UiEvent::Live(_) => {}
    }
}

fn apply_listening_widgets(widgets: &Widgets, seq: u64) {
    widgets.live.remove_css_class("notice");
    widgets.live.add_css_class("live");
    widgets.live.set_ellipsize(pango::EllipsizeMode::None);
    widgets.live.set_width_request(-1);
    widgets.clip.set_visible(false);
    widgets.timer.remove_css_class("timer-ready");
    widgets.timer.set_margin_start(0);
    widgets.timer.set_text("00:00");
    widgets.timer.set_visible(true);
    widgets.window.set_visible(true);
    widgets.area.queue_draw();
    sync_tick(widgets, true);
    if widgets.view.borrow().reduced_motion {
        start_reduced_timer(widgets.clone(), seq);
    }
}

fn start_reduced_timer(widgets: Widgets, seq: u64) {
    let mut seconds = 0u64;
    glib::timeout_add_local(Duration::from_secs(1), move || {
        let v = widgets.view.borrow();
        if v.state_seq != seq || !matches!(v.mode, VisualMode::Listening { .. }) {
            return glib::ControlFlow::Break;
        }
        seconds += 1;
        widgets.timer.set_text(&format_elapsed(seconds));
        glib::ControlFlow::Continue
    });
}

fn apply_thinking_widgets(widgets: &Widgets) {
    widgets.timer.remove_css_class("timer-ready");
    widgets.timer.set_margin_start(14);
    widgets.timer.set_visible(true);
    sync_ribbon(
        &mut widgets.view.borrow_mut(),
        &widgets.clip,
        &widgets.viewport,
        &widgets.live,
    );
    widgets.window.set_visible(true);
    widgets.area.queue_draw();
    sync_tick(widgets, true);
}

fn apply_ready_widgets(widgets: &Widgets, seq: u64) {
    sync_tick(widgets, true);
    widgets.timer.add_css_class("timer-ready");
    widgets.timer.set_margin_start(14);
    widgets.timer.set_visible(true);
    {
        let mut v = widgets.view.borrow_mut();
        v.ribbon.visual_text_width = v.ribbon.target_text_width;
        sync_ribbon(&mut v, &widgets.clip, &widgets.viewport, &widgets.live);
    }
    widgets.window.set_visible(true);
    widgets.area.queue_draw();
    hide_later(widgets.clone(), seq, READY_TIME);
}

fn apply_notice_widgets(widgets: &Widgets, seq: u64) {
    let text = widgets.view.borrow().target_text.clone();
    let text_w = widgets.live.create_pango_layout(Some(&text)).pixel_size().0;
    let pill_w = (f64::from(text_w) + PILL_PAD_X).clamp(MIN_PILL_WIDTH, MAX_PILL_WIDTH);
    let inner_w = (pill_w - PILL_PAD_X).max(60.0);
    {
        let mut v = widgets.view.borrow_mut();
        v.pill_width = pill_w;
        v.target_pill_width = pill_w;
    }
    widgets.live.remove_css_class("live");
    widgets.live.add_css_class("notice");
    widgets.live.set_ellipsize(pango::EllipsizeMode::End);
    widgets.live.set_width_request(inner_w.round() as i32);
    widgets.live.set_xalign(0.5);
    widgets.live.set_attributes(None);
    widgets.live.set_text(&text);
    widgets.clip.set_size_request(inner_w.round() as i32, 24);
    widgets.clip.hadjustment().set_value(0.0);
    position_live_label(&widgets.viewport, &widgets.live, 0.0);
    widgets.clip.set_visible(true);
    widgets.timer.set_visible(false);
    widgets.window.set_visible(true);
    widgets.area.queue_draw();
    sync_tick(widgets, true);
    hide_later(widgets.clone(), seq, NOTICE_TIME);
}

fn normalize_ribbon_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StreamPatch {
    dropped_chars: usize,
    kept_prefix: usize,
    matched: bool,
}

fn lower_chars(text: &str) -> Vec<char> {
    text.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

fn find_anchor_shift(prev: &[char], next: &[char], min_overlap: usize) -> Option<StreamPatch> {
    const ANCHOR_LEN: usize = 16;
    if prev.len() < ANCHOR_LEN || next.len() < ANCHOR_LEN {
        return None;
    }
    for &anchor_at in &[0usize, 12, 28, 48] {
        if anchor_at + ANCHOR_LEN > next.len() {
            break;
        }
        if let Some(patch) = match_anchor_at(prev, next, anchor_at, min_overlap) {
            return Some(patch);
        }
    }
    None
}

fn match_anchor_at(
    prev: &[char],
    next: &[char],
    anchor_at: usize,
    min_overlap: usize,
) -> Option<StreamPatch> {
    const ANCHOR_LEN: usize = 16;
    let needle = &next[anchor_at..anchor_at + ANCHOR_LEN];
    let pos =
        (anchor_at + 1..=prev.len() - ANCHOR_LEN).find(|&p| &prev[p..p + ANCHOR_LEN] == needle)?;
    let shift = pos - anchor_at;
    let tail = prev[pos + ANCHOR_LEN..]
        .iter()
        .zip(&next[anchor_at + ANCHOR_LEN..])
        .take_while(|(a, b)| a == b)
        .count();
    let kept = anchor_at + ANCHOR_LEN + tail;
    (kept >= min_overlap).then_some(StreamPatch {
        dropped_chars: shift,
        kept_prefix: kept,
        matched: true,
    })
}

/// Reconciles an incoming transcript against the previous ribbon buffer.
/// Handles normal appends, sliding-window shifts, case/punctuation edits at the cut,
/// and repeated prefixes without ever resetting already-shown history.
fn reconcile_stream(prev: &str, next: &str) -> StreamPatch {
    if prev.is_empty() {
        return StreamPatch {
            dropped_chars: 0,
            kept_prefix: 0,
            matched: true,
        };
    }
    let prev_chars = lower_chars(prev);
    let next_chars = lower_chars(next);
    let prefix = prev_chars
        .iter()
        .zip(&next_chars)
        .take_while(|(a, b)| a == b)
        .count();
    let mut best = StreamPatch {
        dropped_chars: 0,
        kept_prefix: prefix,
        matched: prefix >= 4 || prev_chars.len() < 16,
    };
    if prev_chars.len() < 48 || prefix + 12 >= prev_chars.len() {
        return best;
    }
    let min_overlap = 12usize.min(prev_chars.len()).min(next_chars.len());
    let mut best_overlap = prefix;
    for shift in 1..prev_chars.len() {
        let max_len = (prev_chars.len() - shift).min(next_chars.len());
        if max_len < min_overlap || max_len <= best_overlap {
            break;
        }
        let overlap = prev_chars[shift..shift + max_len]
            .iter()
            .zip(&next_chars[..max_len])
            .take_while(|(a, b)| a == b)
            .count();
        if overlap >= min_overlap && overlap > best_overlap {
            best_overlap = overlap;
            best = StreamPatch {
                dropped_chars: shift,
                kept_prefix: overlap,
                matched: true,
            };
        }
    }
    if best.dropped_chars > 0 {
        return best;
    }
    if let Some(anchored) = find_anchor_shift(&prev_chars, &next_chars, min_overlap)
        && anchored.kept_prefix > best_overlap
    {
        return anchored;
    }
    best
}

fn prefix_byte_len(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(idx, _)| idx)
}

fn show_live_text(widgets: &Widgets, text: String) {
    if !matches!(widgets.view.borrow().mode, VisualMode::Listening { .. }) {
        return;
    }
    let normalized = normalize_ribbon_text(&text);
    if normalized.is_empty() {
        clear_view_text(&mut widgets.view.borrow_mut());
        widgets.clip.set_visible(false);
        widgets.area.queue_draw();
        return;
    }
    let (patch, dropped_slice) = {
        let v = widgets.view.borrow();
        let patch = reconcile_stream(&v.target_text, &normalized);
        let dropped = if patch.dropped_chars > 0 {
            let end = prefix_byte_len(&v.target_text, patch.dropped_chars);
            v.target_text[..end].to_string()
        } else {
            String::new()
        };
        (patch, dropped)
    };
    let dropped_px = if dropped_slice.is_empty() {
        0.0
    } else {
        f64::from(
            widgets
                .live
                .create_pango_layout(Some(&dropped_slice))
                .pixel_size()
                .0,
        )
    };
    {
        let mut v = widgets.view.borrow_mut();
        let prev_revealed = v.revealed_chars;
        v.target_text = normalized;
        let total = v.target_text.chars().count();
        apply_stream_patch(&mut v, patch, prev_revealed, total, dropped_px);
        v.surface_energy = (v.surface_energy + 0.35).min(1.0);
        sync_ribbon(&mut v, &widgets.clip, &widgets.viewport, &widgets.live);
        if !patch.matched && prev_revealed > 0 {
            v.ribbon.visual_text_width = v.ribbon.target_text_width;
            sync_ribbon(&mut v, &widgets.clip, &widgets.viewport, &widgets.live);
        }
    }
    widgets.area.queue_draw();
}

fn apply_stream_patch(
    v: &mut View,
    patch: StreamPatch,
    prev_revealed: usize,
    total: usize,
    dropped_px: f64,
) {
    if v.reduced_motion {
        v.revealed_chars = total;
        v.char_born_us.clear();
        return;
    }
    if patch.dropped_chars > 0 {
        let drain = patch.dropped_chars.min(v.char_born_us.len());
        v.char_born_us.drain(..drain);
        let shifted = prev_revealed.saturating_sub(patch.dropped_chars);
        let keep = shifted.min(total);
        v.revealed_chars = keep;
        v.char_born_us.resize(keep, 0);
        v.ribbon.visual_text_width = (v.ribbon.visual_text_width - dropped_px).max(0.0);
    } else if !patch.matched && prev_revealed > 0 {
        let keep = prev_revealed.min(total).max(total.saturating_sub(28));
        v.revealed_chars = keep;
        v.char_born_us.clear();
        v.char_born_us.resize(keep, 0);
    } else {
        // Never rewind revealed_chars into already-shown text on same-window edits
        // (such as a comma inserted near the start of a long transcript).
        let keep = prev_revealed.min(total);
        v.revealed_chars = keep;
        v.char_born_us.resize(keep, 0);
    }
}

fn sync_ribbon(
    view: &mut View,
    clip: &gtk::ScrolledWindow,
    viewport: &gtk::Fixed,
    live: &gtk::Label,
) {
    if view.mode == VisualMode::Notice {
        return;
    }
    if view.target_text.is_empty() {
        clip.set_visible(false);
        return;
    }
    let shown_bytes = prefix_byte_len(&view.target_text, view.revealed_chars);
    if shown_bytes == 0 {
        clip.set_visible(false);
        return;
    }
    let show_caret = matches!(view.mode, VisualMode::Listening { .. }) && !view.reduced_motion;
    let display = if show_caret {
        format!("{}{CARET_SUFFIX}", &view.target_text[..shown_bytes])
    } else {
        view.target_text[..shown_bytes].to_string()
    };

    let text_changed = display != view.ribbon.display;
    if text_changed {
        update_ribbon_layout(view, live, &display, shown_bytes);
    }

    let inner_w = (view.pill_width - PILL_PAD_X).max(60.0);
    let vp_w = inner_w.round() as i32;
    if vp_w != view.ribbon.last_viewport_w {
        clip.set_size_request(vp_w, 24);
        view.ribbon.last_viewport_w = vp_w;
    }

    let label_x = inner_w - view.ribbon.visual_text_width;
    if view.ribbon.last_label_x.is_nan() || (label_x - view.ribbon.last_label_x).abs() >= 0.2 {
        clip.hadjustment().set_value(0.0);
        position_live_label(viewport, live, label_x);
        view.ribbon.last_label_x = label_x;
    }

    let caret_on = !show_caret || ((view.now_us / CARET_BLINK_US) % 2) == 0;
    let fade_key = if label_x < FADE_LEFT_PX {
        (label_x * 0.5).round() as i32
    } else {
        i32::MAX
    };
    let has_hot = has_cooling_chars(view);
    if text_changed
        || has_hot
        || caret_on != view.ribbon.last_caret_on
        || fade_key != view.ribbon.last_fade_key
    {
        let attrs = build_ribbon_attrs(view, shown_bytes, show_caret, caret_on, label_x);
        live.set_attributes(Some(&attrs));
        view.ribbon.last_caret_on = caret_on;
        view.ribbon.last_fade_key = fade_key;
    }
    clip.set_visible(true);
}

fn position_live_label(viewport: &gtk::Fixed, live: &gtk::Label, x: f64) {
    let transform = gsk::Transform::new().translate(&graphene::Point::new(x as f32, 2.0));
    viewport.set_child_transform(live, Some(&transform));
}

fn update_ribbon_layout(view: &mut View, live: &gtk::Label, display: &str, shown_bytes: usize) {
    live.set_xalign(0.0);
    live.set_ellipsize(pango::EllipsizeMode::None);
    live.set_width_request(-1);
    live.set_text(display);
    let layout = live.create_pango_layout(Some(display));
    let measured = f64::from(layout.pixel_size().0);
    view.ribbon.target_text_width = measured;
    if view.reduced_motion {
        view.ribbon.visual_text_width = measured;
    }
    let wanted_pill = (measured + PILL_PAD_X + 8.0).clamp(MIN_PILL_WIDTH, MAX_PILL_WIDTH);
    view.target_pill_width = view.target_pill_width.max(wanted_pill);
    if view.reduced_motion {
        view.pill_width = view.target_pill_width;
    }
    view.ribbon.char_x.clear();
    let scale = f64::from(pango::SCALE);
    for (byte_start, ch) in view.target_text[..shown_bytes].char_indices() {
        let pos = layout.index_to_pos(byte_start as i32);
        let x = f64::from(pos.x()) / scale;
        view.ribbon
            .char_x
            .push((byte_start, byte_start + ch.len_utf8(), x));
    }
    view.ribbon.display = display.to_string();
}

fn has_cooling_chars(view: &View) -> bool {
    if view.reduced_motion {
        return false;
    }
    view.char_born_us
        .last()
        .is_some_and(|&born| born > 0 && (view.now_us - born).max(0) < GLYPH_COOL_US)
}

fn build_ribbon_attrs(
    view: &View,
    shown_bytes: usize,
    show_caret: bool,
    caret_on: bool,
    label_x: f64,
) -> pango::AttrList {
    let attrs = pango::AttrList::new();
    let hot = match view.mode {
        VisualMode::Listening { raw: true } => MARBLE,
        VisualMode::Ready { .. } => MINT,
        VisualMode::Notice => AMBER,
        _ => EMBER,
    };

    if label_x < FADE_LEFT_PX {
        add_left_fade_attrs(&attrs, &view.ribbon.char_x, label_x);
    }
    if !view.reduced_motion {
        add_cooling_attrs(&attrs, view, hot);
    }
    if show_caret {
        add_caret_attr(&attrs, shown_bytes, hot, caret_on);
    }
    attrs
}

fn add_left_fade_attrs(attrs: &pango::AttrList, char_x: &[(usize, usize, f64)], label_x: f64) {
    for &(start, end, gx) in char_x {
        let vx = label_x + gx;
        if vx >= FADE_LEFT_PX {
            break;
        }
        let t = (vx / FADE_LEFT_PX).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        let alpha = (smooth * f64::from(u16::MAX)).round().max(1.0) as u16;
        let mut attr = pango::AttrInt::new_foreground_alpha(alpha);
        attr.set_start_index(start as u32);
        attr.set_end_index(end as u32);
        attrs.insert(attr);
    }
}

fn add_cooling_attrs(attrs: &pango::AttrList, view: &View, hot: Rgb) {
    let ink = Colors::INK.as_f64_tuple();
    for (idx, &(start, end, _)) in view.ribbon.char_x.iter().enumerate().rev() {
        let born = view.char_born_us.get(idx).copied().unwrap_or(0);
        if born == 0 {
            break;
        }
        let age = (view.now_us - born).max(0);
        if age >= GLYPH_COOL_US {
            break;
        }
        let t = age as f64 / GLYPH_COOL_US as f64;
        let col = lerp_rgb(hot, ink, t);
        let mut attr =
            pango::AttrColor::new_foreground(to_u16(col.0), to_u16(col.1), to_u16(col.2));
        attr.set_start_index(start as u32);
        attr.set_end_index(end as u32);
        attrs.insert(attr);
    }
}

fn add_caret_attr(attrs: &pango::AttrList, shown_bytes: usize, hot: Rgb, caret_on: bool) {
    let caret_start = shown_bytes + 1;
    let caret_end = caret_start + "▏".len();
    let col = if caret_on {
        hot
    } else {
        lerp_rgb(hot, (0.12, 0.12, 0.14), 0.72)
    };
    let mut attr = pango::AttrColor::new_foreground(to_u16(col.0), to_u16(col.1), to_u16(col.2));
    attr.set_start_index(caret_start as u32);
    attr.set_end_index(caret_end as u32);
    attrs.insert(attr);
}

fn lerp_rgb(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    (
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    )
}

fn to_u16(channel: f64) -> u16 {
    (channel.clamp(0.0, 1.0) * f64::from(u16::MAX)).round() as u16
}

fn hide_later(widgets: Widgets, seq: u64, delay: Duration) {
    glib::timeout_add_local_once(delay, move || {
        let still_same = widgets.view.borrow().state_seq == seq;
        if still_same {
            apply(&widgets, UiEvent::Hidden);
        }
    });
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
    fn elapsed_timer_formats_minutes_and_seconds() {
        assert_eq!(format_elapsed(0), "00:00");
        assert_eq!(format_elapsed(7), "00:07");
        assert_eq!(format_elapsed(65), "01:05");
    }

    #[test]
    fn reconcile_stream_handles_appends_and_sliding_windows() {
        assert_eq!(
            reconcile_stream("Opa, fecha", "Opa, fecha tudo"),
            StreamPatch {
                dropped_chars: 0,
                kept_prefix: 10,
                matched: true,
            }
        );
        let prev = "primeira parte longa do ditado que vai deslizando suavemente pela esquerda";
        let next = "longa do ditado que vai deslizando suavemente pela esquerda e continua agora";
        let patch = reconcile_stream(prev, next);
        assert_eq!(patch.dropped_chars, 15);
        assert_eq!(patch.kept_prefix, prev.chars().count() - 15);

        let revised = "longa do ditado que vai deslizando suave pela esquerda e continua agora";
        let rev_patch = reconcile_stream(prev, revised);
        assert_eq!(rev_patch.dropped_chars, 15);
        assert_eq!(
            rev_patch.kept_prefix,
            "longa do ditado que vai deslizando suave".chars().count()
        );

        let repeated_prev =
            "a gente termina a primeira parte e a gente vai deslizando suavemente pela esquerda";
        let repeated_next = "a gente vai deslizando suave pela esquerda e continua agora";
        let rep_patch = reconcile_stream(repeated_prev, repeated_next);
        assert_eq!(rep_patch.dropped_chars, 35);
        assert_eq!(rep_patch.kept_prefix, 28);

        // Cut punctuation/word rewrite at the start of the sliding window still anchors cleanly.
        let cut_prev = "Olha, quando eu começo a falar, ele apareceu aqui bonitinho, né? Aí ele vai aparecer os textos aqui, que vão começar a ser detectados";
        let cut_next =
            "Aí! Aí ele vai aparecer os textos aqui, que vão começar a ser detectados agora";
        let cut_patch = reconcile_stream(cut_prev, cut_next);
        assert!(cut_patch.matched);
        assert!(cut_patch.dropped_chars > 50);
        assert!(cut_patch.kept_prefix > 50);

        // Even an unmatchable full rewrite never empties the pill or replays old history.
        let mut view = View {
            revealed_chars: 120,
            ..View::default()
        };
        let unmatched = StreamPatch {
            dropped_chars: 0,
            kept_prefix: 0,
            matched: false,
        };
        apply_stream_patch(&mut view, unmatched, 120, 130, 0.0);
        assert_eq!(view.revealed_chars, 120);

        // Same-window punctuation rewrite near the start never rewinds revealed_chars.
        let comma_patch = reconcile_stream(
            "Agora eu estou testando uma frase longa para ver se a virgula nao reinicia tudo",
            "Agora, eu estou testando uma frase longa para ver se a virgula nao reinicia tudo bem",
        );
        assert_eq!(comma_patch.dropped_chars, 0);
        let mut view2 = View {
            revealed_chars: 79,
            ..View::default()
        };
        apply_stream_patch(&mut view2, comma_patch, 79, 84, 0.0);
        assert_eq!(view2.revealed_chars, 79);
    }

    #[test]
    fn right_mercury_contour_keeps_left_straight_and_flexes_only_right() {
        let calm = overlay_draw::sample_right_mercury_contour(0.0, 0.0, 300.0, 38.0, 0.0, 0.5);
        let live = overlay_draw::sample_right_mercury_contour(0.0, 0.0, 300.0, 38.0, 0.9, 0.5);
        assert_eq!(calm.len(), live.len());
        let left_diff = calm
            .iter()
            .zip(&live)
            .filter(|(a, _)| a.2 < 0.60)
            .map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1))
            .fold(0.0_f64, f64::max);
        let right_diff = calm
            .iter()
            .zip(&live)
            .filter(|(a, _)| a.2 > 0.85)
            .map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1))
            .fold(0.0_f64, f64::max);
        assert!(left_diff < 0.01, "left edge moved: {left_diff}");
        assert!(
            right_diff > 0.5 && right_diff < 4.0,
            "right flex: {right_diff}"
        );
    }

    #[test]
    fn l3_modes_stream_chars_and_respect_reduced_motion() {
        let level = Level::default();
        let mut view = View::default();
        assert!(!tick(&mut view, 100_000, &level));

        update_view_for_event(&mut view, &UiEvent::Listening { raw: false });
        assert_eq!(overlay_draw::accent_rgb(view.mode), EMBER);
        view.target_text = "Olá Lália".into();
        view.ribbon.target_text_width = 80.0;
        assert!(tick(&mut view, 100_000, &level));
        assert!(view.revealed_chars > 0);
        assert!(view.ribbon.visual_text_width > 0.0 && view.ribbon.visual_text_width < 80.0);
        assert!(!tick(&mut view, 110_000, &level));

        update_view_for_event(&mut view, &UiEvent::Listening { raw: true });
        assert_eq!(overlay_draw::accent_rgb(view.mode), MARBLE);

        update_view_for_event(&mut view, &UiEvent::Ready { raw: false });
        assert_eq!(overlay_draw::accent_rgb(view.mode), MINT);
        assert!(tick(&mut view, 200_000, &level));
        for now in [300_000, 400_000, 500_000, 600_000] {
            tick(&mut view, now, &level);
        }
        assert!(!should_continue_tick(&view));

        view.reduced_motion = true;
        update_view_for_event(&mut view, &UiEvent::Thinking { raw: false });
        assert!(!tick(&mut view, 700_000, &level));
        assert!(view.presence.is_settled());
    }

    #[test]
    fn notice_interrupts_without_restarting_the_portrait() {
        let mut view = View::default();
        let level = Level::default();
        update_view_for_event(&mut view, &UiEvent::Listening { raw: true });
        tick(&mut view, 100_000, &level);
        let visible = view.presence.value();
        assert!(visible > 0.0 && visible < 1.0);
        update_view_for_event(&mut view, &UiEvent::Notice("No audio".into()));
        assert_eq!(view.presence.value(), visible);
        update_view_for_event(&mut view, &UiEvent::Hidden);
        assert!(!should_continue_tick(&view));
        assert!(view.target_text.is_empty());
        assert_eq!(view.presence.value(), 0.0);
    }
}
