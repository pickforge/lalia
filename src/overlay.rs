//! The floating overlay: Calliope L3 Radial Medallion + pure Liquid Glass text ribbon.
//! It is a Wayland layer surface that never takes keyboard focus and lets clicks pass through,
//! so pasting always lands in the app the user was in.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{self as gtk, cairo, gdk, gio, glib, pango};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use pickforge_ui_tokens::{Colors, VoicePhase, VoiceVisualState, trim_single_line_tail};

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
/// Anchored bottom-center so it stays clear of any top-anchored Brontes overlay.
const BOTTOM_MARGIN: i32 = 48;
const SAMPLE_EVERY_US: i64 = 33_000;
const NOTICE_TIME: Duration = Duration::from_millis(2600);
const READY_TIME: Duration = Duration::from_millis(1100);
const GLYPH_COOL_US: i64 = 320_000;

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

struct View {
    mode: VisualMode,
    voice: VoiceVisualState,
    reduced_motion: bool,
    now_us: i64,
    started_us: i64,
    mode_started_us: i64,
    last_second: i64,
    last_sample_us: i64,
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
    entrance: f64,
    chin_width: f64,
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
            mode_started_us: 0,
            last_second: -1,
            last_sample_us: 0,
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
            entrance: 1.0,
            chin_width: 46.0,
            bust: BustCache::default(),
        }
    }
}

#[derive(Clone)]
struct Widgets {
    window: gtk::ApplicationWindow,
    area: gtk::DrawingArea,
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
    let (live, timer) = make_labels();
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&area));
    overlay.add_overlay(&live);
    overlay.add_overlay(&timer);
    window.set_child(Some(&overlay));

    let widgets = Widgets {
        window,
        area,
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
        let shake_x = notice_shake_x(&v);
        let anim_secs = v.now_us as f64 / 1_000_000.0;
        let bars = v.voice.bars;
        let processing_arc = v.voice.processing_arc_rad;
        let has_pill = !v.target_text.is_empty();
        let reduced_motion = v.reduced_motion;
        let entrance = v.entrance;
        let pill_width = v.pill_width;
        let surface_energy = v.surface_energy;
        let chin_width = v.chin_width;
        let bust = v.bust.get(mode);
        let frame = DrawFrame {
            mode,
            reduced_motion,
            anim_secs,
            entrance,
            shake_x,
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

fn make_labels() -> (gtk::Label, gtk::Label) {
    let live = gtk::Label::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .margin_top(22)
        .single_line_mode(true)
        .visible(false)
        .build();
    live.add_css_class("live");
    live.set_ellipsize(pango::EllipsizeMode::Start);
    live.set_direction(gtk::TextDirection::Ltr);

    let timer = gtk::Label::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .margin_top(116)
        .single_line_mode(true)
        .visible(false)
        .build();
    timer.add_css_class("timer");
    (live, timer)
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

fn notice_shake_x(view: &View) -> f64 {
    if view.reduced_motion || view.mode != VisualMode::Notice || view.mode_started_us == 0 {
        return 0.0;
    }
    let elapsed = (view.now_us - view.mode_started_us).max(0) as f64 / 1_000_000.0;
    if elapsed >= 0.38 {
        return 0.0;
    }
    (elapsed * 26.0).sin() * 5.0 * (-elapsed * 7.0).exp()
}

fn should_continue_tick(view: &View, now_us: i64) -> bool {
    match view.mode {
        VisualMode::Listening { .. } | VisualMode::Thinking { .. } => true,
        VisualMode::Notice => {
            view.mode_started_us == 0
                || (now_us - view.mode_started_us).max(0) < 420_000
                || view.entrance < 1.0
        }
        VisualMode::Ready { .. } | VisualMode::Hidden => false,
    }
}

/// Advances radial waves, right-edge G2 liquid tension, spring pill width, and glyph streaming.
fn tick(view: &mut View, now_us: i64, level: &Level) -> bool {
    view.now_us = now_us;
    if view.reduced_motion || view.mode == VisualMode::Hidden {
        return false;
    }
    if view.mode_started_us == 0 {
        view.mode_started_us = now_us;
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
    view.entrance = (view.entrance + dt * 5.5).min(1.0);

    match view.mode {
        VisualMode::Listening { .. } => {
            view.last_sample_us = now_us;
            let lvl = bar_height(f32::from_bits(level.load(Ordering::Relaxed)));
            view.voice.step(lvl, dt_ms, false);
            step_live_reveal(view, now_us, dt);
            step_pill_spring(view, dt);
            view.surface_energy = (view.surface_energy - dt * 1.15).max(0.32);
            true
        }
        VisualMode::Thinking { .. } => {
            view.voice.step(0.0, dt_ms, false);
            step_pill_spring(view, dt);
            view.surface_energy = (view.surface_energy - dt * 1.2).max(0.24);
            true
        }
        VisualMode::Notice => {
            let elapsed = (now_us - view.mode_started_us).max(0);
            elapsed < 420_000 || view.entrance < 1.0
        }
        VisualMode::Ready { .. } | VisualMode::Hidden => false,
    }
}

fn step_live_reveal(view: &mut View, now_us: i64, dt: f64) {
    let total = view.target_text.chars().count();
    if view.revealed_chars >= total {
        return;
    }
    view.char_accum += dt * 44.0;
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
    let live = widgets.live.clone();
    let timer = widgets.timer.clone();
    let slot = Rc::clone(&widgets.tick);
    let id = widgets.area.add_tick_callback(move |area, clock| {
        let (stop, redraw) = {
            let mut v = view.borrow_mut();
            let now_us = clock.frame_time();
            if !should_continue_tick(&v, now_us) || v.reduced_motion {
                (true, false)
            } else {
                update_elapsed_timer(&mut v, now_us, &timer);
                let dirty = tick(&mut v, now_us, &level);
                if dirty {
                    sync_live_label(&v, &live);
                }
                let done = !should_continue_tick(&v, now_us);
                (done, dirty)
            }
        };
        if stop {
            *slot.borrow_mut() = None;
            return glib::ControlFlow::Break;
        }
        if redraw {
            area.queue_draw();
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
    view.state_seq += 1;
    view.mode_started_us = 0;
    match event {
        UiEvent::Listening { raw } => {
            view.mode = VisualMode::Listening { raw: *raw };
            view.voice
                .set_phase(VoicePhase::Listening { raw: *raw }, reduced);
            view.voice.step(0.4, 33.0, reduced);
            view.started_us = 0;
            view.last_second = -1;
            view.last_sample_us = 0;
            view.last_draw_us = 0;
            view.entrance = if reduced { 1.0 } else { 0.0 };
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
            view.entrance = if reduced { 1.0 } else { 0.0 };
            view.target_text = text.clone();
            view.revealed_chars = text.chars().count();
            view.char_born_us.clear();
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
            widgets.live.set_visible(false);
            widgets.timer.set_visible(false);
            widgets.window.set_visible(false);
        }
        UiEvent::Notice(_) => {
            apply_notice_widgets(widgets, seq);
        }
        UiEvent::Listening { .. } => {
            apply_listening_widgets(widgets, seq);
        }
        UiEvent::Thinking { .. } => {
            apply_thinking_widgets(widgets);
        }
        UiEvent::Ready { .. } => {
            apply_ready_widgets(widgets, seq);
        }
        UiEvent::Live(_) => {}
    }
}

fn apply_listening_widgets(widgets: &Widgets, seq: u64) {
    widgets.live.remove_css_class("notice");
    widgets.live.add_css_class("live");
    widgets.live.set_width_request(-1);
    widgets.live.set_visible(false);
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
    sync_live_label(&widgets.view.borrow(), &widgets.live);
    widgets.window.set_visible(true);
    widgets.area.queue_draw();
    sync_tick(widgets, true);
}

fn apply_ready_widgets(widgets: &Widgets, seq: u64) {
    sync_tick(widgets, false);
    widgets.timer.add_css_class("timer-ready");
    widgets.timer.set_margin_start(14);
    widgets.timer.set_visible(true);
    sync_live_label(&widgets.view.borrow(), &widgets.live);
    widgets.window.set_visible(true);
    widgets.area.queue_draw();
    hide_later(widgets.clone(), seq, READY_TIME);
}

fn apply_notice_widgets(widgets: &Widgets, seq: u64) {
    let text = widgets.view.borrow().target_text.clone();
    let text_w = widgets.live.create_pango_layout(Some(&text)).pixel_size().0;
    {
        let mut v = widgets.view.borrow_mut();
        let pill_w = (f64::from(text_w) + PILL_PAD_X).clamp(MIN_PILL_WIDTH, MAX_PILL_WIDTH);
        v.pill_width = pill_w;
        v.target_pill_width = pill_w;
    }
    widgets.live.remove_css_class("live");
    widgets.live.add_css_class("notice");
    widgets.live.set_width_request(-1);
    widgets.live.set_attributes(None);
    widgets.live.set_text(&text);
    widgets
        .live
        .set_max_width_chars(((MAX_PILL_WIDTH - PILL_PAD_X) / 7.5) as i32);
    widgets.live.set_visible(true);
    widgets.timer.set_visible(false);
    widgets.window.set_visible(true);
    widgets.area.queue_draw();
    sync_tick(widgets, true);
    hide_later(widgets.clone(), seq, NOTICE_TIME);
}

fn show_live_text(widgets: &Widgets, text: String) {
    if !matches!(widgets.view.borrow().mode, VisualMode::Listening { .. }) {
        return;
    }
    let normalized = trim_single_line_tail(&text, 64);
    if normalized.is_empty() {
        clear_view_text(&mut widgets.view.borrow_mut());
        widgets.live.set_visible(false);
        widgets.area.queue_draw();
        return;
    }
    let measured = widgets
        .live
        .create_pango_layout(Some(&normalized))
        .pixel_size()
        .0;
    {
        let mut v = widgets.view.borrow_mut();
        let common = shared_prefix_chars(&v.target_text, &normalized);
        v.target_text = normalized;
        let total = v.target_text.chars().count();
        if v.reduced_motion {
            v.revealed_chars = total;
            v.char_born_us.clear();
        } else {
            let keep = v.revealed_chars.min(common).min(total);
            v.revealed_chars = keep;
            v.char_born_us.truncate(keep);
        }
        let wanted =
            (f64::from(measured) + PILL_PAD_X + 10.0).clamp(MIN_PILL_WIDTH, MAX_PILL_WIDTH);
        v.target_pill_width = v.target_pill_width.max(wanted);
        if v.reduced_motion {
            v.pill_width = v.target_pill_width;
        }
        v.surface_energy = (v.surface_energy + 0.35).min(1.0);
    }
    sync_live_label(&widgets.view.borrow(), &widgets.live);
    widgets.area.queue_draw();
}

fn shared_prefix_chars(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

fn sync_live_label(view: &View, live: &gtk::Label) {
    if view.mode == VisualMode::Notice {
        return;
    }
    if view.target_text.is_empty() {
        live.set_visible(false);
        return;
    }
    let shown: String = view.target_text.chars().take(view.revealed_chars).collect();
    if shown.is_empty() {
        live.set_visible(false);
        return;
    }
    let show_caret = matches!(view.mode, VisualMode::Listening { .. }) && !view.reduced_motion;
    let display = if show_caret {
        format!("{shown} ▏")
    } else {
        shown.clone()
    };
    let attrs = build_cooling_attrs(view, &shown, show_caret);
    live.set_text(&display);
    live.set_attributes(Some(&attrs));
    let inner_w = (view.pill_width - PILL_PAD_X).max(60.0) as i32;
    live.set_width_request(inner_w.min((MAX_PILL_WIDTH - PILL_PAD_X) as i32));
    live.set_visible(true);
}

fn build_cooling_attrs(view: &View, shown: &str, show_caret: bool) -> pango::AttrList {
    let attrs = pango::AttrList::new();
    let ink = Colors::INK.as_f64_tuple();
    let hot = match view.mode {
        VisualMode::Listening { raw: true } => MARBLE,
        VisualMode::Ready { .. } => MINT,
        VisualMode::Notice => AMBER,
        _ => EMBER,
    };

    if !view.reduced_motion {
        for (idx, (byte_start, ch)) in shown.char_indices().enumerate() {
            let born = view.char_born_us.get(idx).copied().unwrap_or(0);
            if born == 0 {
                continue;
            }
            let age = (view.now_us - born).max(0);
            if age < GLYPH_COOL_US {
                let t = age as f64 / GLYPH_COOL_US as f64;
                let col = lerp_rgb(hot, ink, t);
                let mut attr =
                    pango::AttrColor::new_foreground(to_u16(col.0), to_u16(col.1), to_u16(col.2));
                attr.set_start_index(byte_start as u32);
                attr.set_end_index((byte_start + ch.len_utf8()) as u32);
                attrs.insert(attr);
            }
        }
    }

    if show_caret {
        let caret_start = shown.len() + 1;
        let caret_end = caret_start + "▏".len();
        let blink = ((view.now_us / 450_000) % 2) == 0;
        let col = if blink {
            hot
        } else {
            lerp_rgb(hot, (0.12, 0.12, 0.14), 0.72)
        };
        let mut attr =
            pango::AttrColor::new_foreground(to_u16(col.0), to_u16(col.1), to_u16(col.2));
        attr.set_start_index(caret_start as u32);
        attr.set_end_index(caret_end as u32);
        attrs.insert(attr);
    }
    attrs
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
            sync_tick(&widgets, false);
            {
                let mut v = widgets.view.borrow_mut();
                v.mode = VisualMode::Hidden;
                clear_view_text(&mut v);
            }
            widgets.live.set_visible(false);
            widgets.timer.set_visible(false);
            widgets.window.set_visible(false);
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
    fn shared_prefix_preserves_stable_letters_when_tail_revises() {
        assert_eq!(shared_prefix_chars("Opa, fecha", "Opa, fecha tudo"), 10);
        assert_eq!(shared_prefix_chars("Lália", "Lália viva"), 5);
        assert_eq!(shared_prefix_chars("", "oi"), 0);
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
        assert!(tick(&mut view, 100_000, &level));
        assert!(view.revealed_chars > 0);
        assert!(!tick(&mut view, 110_000, &level));

        update_view_for_event(&mut view, &UiEvent::Listening { raw: true });
        assert_eq!(overlay_draw::accent_rgb(view.mode), MARBLE);

        update_view_for_event(&mut view, &UiEvent::Ready { raw: false });
        assert_eq!(overlay_draw::accent_rgb(view.mode), MINT);
        assert!(!tick(&mut view, 200_000, &level));

        view.reduced_motion = true;
        update_view_for_event(&mut view, &UiEvent::Thinking { raw: false });
        assert!(!tick(&mut view, 300_000, &level));
    }
}
