//! Lightweight Fallback Card UI (`--ui`).
//!
//! Used on macOS, Windows, non-GNOME Linux desktops, or on GNOME right after
//! initial installation before the Top-Bar Popover extension activates.
//!
//! Fixes & design engineering:
//! - Non-blocking async file picking (runs on background daemon thread so GNOME
//!   Wayland never shows "Is Not Responding") + Wayland `app_id("zenhush")`.
//! - Curved 16 px card corners on Wayland/macOS/Windows.
//! - Zero accidental scroll-wheel volume jumps.
//! - Dedicated Local Track + Lock default strip always visible from launch.
//! - Exact height computation so bottom content never clips.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Color32, CornerRadius, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::bridge::{BridgeClient, CoreToUi, UiCmd, UiSnapshot};
use crate::icons::{IconCache, IconKind};
use crate::settings::{DockAnchor, Settings, ThemeMode, WindowMode};
use crate::shortcuts;
use crate::synth::Sound;
use crate::theme::{DARK, LIGHT, Theme};

const CARD_W: f32 = 330.0;
const TIMER_CYCLE: [(u32, &str); 5] = [
    (0, "Timer · Off"),
    (25, "Timer · 25m"),
    (45, "Timer · 45m"),
    (60, "Timer · 60m"),
    (90, "Timer · 90m"),
];
const TIMER_PRESETS: [(u32, &str); 4] = [(0, "Off"), (25, "25m"), (45, "45m"), (60, "60m")];

fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("SchibstedGroteskBold".into()))
}

fn semibold_font(size: f32) -> egui::FontId {
    egui::FontId::new(
        size,
        egui::FontFamily::Name("SchibstedGroteskSemiBold".into()),
    )
}

fn format_duration(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn use_curved_transparent() -> bool {
    cfg!(not(target_os = "linux")) || std::env::var_os("WAYLAND_DISPLAY").is_some()
}

pub struct ZenhushUiApp {
    client: BridgeClient,
    snap: UiSnapshot,
    icons: IconCache,
    was_focused: bool,
    suppress_hide_until: Instant,
    anchor_applied: bool,
    measured_h: f32,
    last_sent_h: f32,
}

impl ZenhushUiApp {
    pub fn new(client: BridgeClient, settings: Settings) -> Self {
        let snap = UiSnapshot {
            playing: false,
            has_played: false,
            is_file_mode: settings.active_is_file || settings.locked_default_file.is_some(),
            active_sound: settings.active_sound,
            active_file: settings
                .locked_default_file
                .clone()
                .or(settings.active_file),
            locked_default_file: settings.locked_default_file,
            local_tracks: settings.local_tracks,
            file_tone: settings.file_tone,
            loop_crossfade: settings.loop_crossfade,
            layer_sound: settings.layer_sound,
            layer_mix: settings.layer_mix,
            volume: settings.volume,
            muted: settings.muted,
            depth: settings.depth,
            rumble: settings.rumble,
            elapsed_secs: 0,
            timer_minutes: settings.timer_minutes,
            timer_remaining_secs: None,
            rms_bars: Vec::new(),
            audio_error: None,
            device_name: "System Default".to_string(),
            notice: None,
            missing_locked_file: None,
            theme_mode: settings.theme,
            reduce_motion: settings.reduce_motion,
            window_mode: WindowMode::Card,
            dock_anchor: settings.dock_anchor,
            saved_pos: settings.saved_pos,
            pinned: settings.pinned,
            auto_play_on_launch: settings.auto_play_on_launch,
            start_in_background: settings.start_in_background,
            autostart_enabled: shortcuts::is_autostart_enabled(),
            gnome_pill_installed: false,
            gnome_popover_active: crate::gnome_ext::is_active(),
            picking_file: false,
            global_shortcut_toggle: settings.global_shortcut_toggle,
            global_shortcut_play: settings.global_shortcut_play,
            shortcut_status: String::new(),
            has_tray: true,
        };

        let init_h = Self::ideal_height(
            snap.active_file.is_some(),
            shortcuts::is_gnome() && !snap.gnome_popover_active,
        );

        ZenhushUiApp {
            client,
            snap,
            icons: IconCache::new(),
            was_focused: false,
            suppress_hide_until: Instant::now() + Duration::from_millis(450),
            anchor_applied: false,
            measured_h: init_h,
            last_sent_h: init_h,
        }
    }

    fn ideal_height(has_file: bool, gnome_hint: bool) -> f32 {
        let mut h = if has_file { 352.0 } else { 306.0 };
        if gnome_hint {
            h += 24.0;
        }
        h
    }

    fn send(&self, cmd: UiCmd) {
        self.client.send(&cmd);
    }

    fn poll_core(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.client.rx.try_recv() {
            match msg {
                CoreToUi::Snapshot(s) => {
                    if self.snap.picking_file && !s.picking_file {
                        self.suppress_hide_until = Instant::now() + Duration::from_millis(500);
                    }
                    self.snap = *s;
                }
                CoreToUi::Focus => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                CoreToUi::Close => {
                    self.close_popup(ctx);
                }
            }
        }
    }

    fn is_locked_default(&self) -> bool {
        self.snap.active_file.is_some() && self.snap.active_file == self.snap.locked_default_file
    }

    fn active_track_title(&self) -> String {
        let Some(path) = &self.snap.active_file else {
            return "Local File".to_string();
        };
        if let Some(t) = self.snap.local_tracks.iter().find(|t| &t.path == path) {
            return t.title.clone();
        }
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Local File".to_string())
    }

    fn full_title(&self) -> String {
        if self.snap.is_file_mode {
            self.active_track_title()
        } else {
            self.snap.active_sound.title().to_string()
        }
    }

    fn display_subtitle(&self) -> String {
        if let Some(ref err) = self.snap.audio_error {
            return truncate_chars(err, 28);
        }
        if !self.snap.playing && !self.snap.has_played {
            return if self.snap.is_file_mode && self.is_locked_default() {
                "Locked default · ready".to_string()
            } else {
                "Ready to focus".to_string()
            };
        }
        let state = if self.snap.playing {
            "playing"
        } else {
            "paused"
        };
        if self.snap.is_file_mode {
            if self.is_locked_default() {
                format!("Locked default · {}", state)
            } else {
                format!("Local track · {}", state)
            }
        } else {
            format!("{} · {}", self.snap.active_sound.subtitle(), state)
        }
    }

    fn theme(&self, ctx: &egui::Context) -> Theme {
        match self.snap.theme_mode {
            ThemeMode::Light => LIGHT,
            ThemeMode::Dark => DARK,
            ThemeMode::Auto => {
                if ctx.system_theme() == Some(egui::Theme::Light) {
                    LIGHT
                } else {
                    DARK
                }
            }
        }
    }

    fn apply_window_geometry(&mut self, ctx: &egui::Context) {
        let need_h = self.measured_h.clamp(260.0, 520.0);

        // Auto-fit window height tightly to actual measured content (top == bottom margin = 14px)
        if (need_h - self.last_sent_h).abs() > 1.0 {
            self.last_sent_h = need_h;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(CARD_W, need_h)));
            if self.snap.dock_anchor != DockAnchor::Free {
                self.anchor_applied = false;
            }
        }

        if !self.anchor_applied
            && let Some(mon) = ctx.input(|i| i.viewport().monitor_size)
        {
            let w = CARD_W;
            let pos = match self.snap.dock_anchor {
                DockAnchor::TopCenter => Some(Pos2::new(((mon.x - w) * 0.5).max(8.0), 36.0)),
                DockAnchor::TopRight => Some(Pos2::new((mon.x - w - 16.0).max(8.0), 36.0)),
                DockAnchor::Free => self.snap.saved_pos.map(|[x, y]| Pos2::new(x, y)),
            };
            if let Some(p) = pos {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(p));
            }
            self.anchor_applied = true;
        }
    }

    fn close_popup(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        ctx.request_repaint();
    }

    fn pick_local_file_async(&mut self, lock_default: bool) {
        self.suppress_hide_until = Instant::now() + Duration::from_secs(60);
        self.snap.picking_file = true;
        self.send(UiCmd::PickFile { lock_default });
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let mut actions: Vec<i32> = Vec::new();
        let shift_held = ctx.input(|i| i.modifiers.shift);
        ctx.input(|i| {
            if i.key_pressed(Key::Space) || i.key_pressed(Key::K) {
                actions.push(0);
            }
            if i.key_pressed(Key::ArrowLeft) {
                actions.push(1);
            }
            if i.key_pressed(Key::ArrowRight) {
                actions.push(2);
            }
            if i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)
            {
                actions.push(3);
            }
            if i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::Minus) {
                actions.push(4);
            }
            if i.key_pressed(Key::M) {
                actions.push(5);
            }
            if i.key_pressed(Key::T) {
                actions.push(6);
            }
            if i.key_pressed(Key::O) {
                actions.push(8);
            }
            if i.key_pressed(Key::L) {
                actions.push(9);
            }
            if i.key_pressed(Key::P) {
                actions.push(10);
            }
            if i.key_pressed(Key::Escape) {
                actions.push(7);
            }
            for (idx, k) in [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
                Key::Num8,
            ]
            .iter()
            .enumerate()
            {
                if i.key_pressed(*k) {
                    actions.push(100 + idx as i32);
                }
            }
        });
        for a in actions {
            match a {
                0 => self.send(UiCmd::TogglePlay),
                1 => self.send(UiCmd::StepSound(-1)),
                2 => self.send(UiCmd::StepSound(1)),
                3 => {
                    let step = if shift_held { 1 } else { 5 };
                    let v = self.snap.volume.saturating_add(step).min(100);
                    self.snap.volume = v;
                    self.send(UiCmd::SetVolume(v));
                }
                4 => {
                    let step = if shift_held { 1 } else { 5 };
                    let v = self.snap.volume.saturating_sub(step);
                    self.snap.volume = v;
                    self.send(UiCmd::SetVolume(v));
                }
                5 => self.send(UiCmd::ToggleMute),
                6 => self.send(UiCmd::CycleTimer),
                7 => {
                    if !self.snap.pinned && self.snap.has_tray {
                        self.close_popup(ctx);
                    }
                }
                8 => self.pick_local_file_async(false),
                9 => {
                    if let Some(p) = self.snap.active_file.clone() {
                        self.send(UiCmd::ToggleLockDefault(p));
                    } else {
                        self.pick_local_file_async(true);
                    }
                }
                10 => {
                    self.snap.pinned = !self.snap.pinned;
                    self.send(UiCmd::SetPinned(self.snap.pinned));
                }
                n if n >= 100 => {
                    let idx = (n - 100) as usize;
                    if let Some(&s) = Sound::ALL.get(idx) {
                        self.send(UiCmd::SelectSound(s));
                    }
                }
                _ => {}
            }
        }
    }

    fn handle_dropped_files(&self, ctx: &egui::Context) {
        let mut dropped: Option<PathBuf> = None;
        ctx.input(|i| {
            if let Some(f) = i.raw.dropped_files.first() {
                dropped = Some(f.path().to_path_buf());
            }
        });
        if let Some(path) = dropped {
            self.send(UiCmd::AddLocalFile {
                path,
                play_now: true,
                lock_default: false,
            });
        }
    }

    fn render_card(&mut self, parent_ui: &mut egui::Ui, theme: Theme) {
        let ctx = parent_ui.ctx().clone();
        let card_radius = if use_curved_transparent() { 16.0 } else { 0.0 };
        let frame = egui::Frame::default()
            .fill(theme.card)
            .corner_radius(card_radius)
            .stroke(Stroke::new(1.0_f32, theme.edge))
            .inner_margin(egui::Margin::symmetric(18, 14));

        egui::CentralPanel::default()
            .frame(frame)
            .show(parent_ui, |ui| {
                let start_y = ui.cursor().top();
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let avail_w = ui.available_width();

                // Top drag handle + discrete Pin & Close icons (zero eyebrow label or dot)
                ui.horizontal(|ui| {
                    ui.set_height(16.0);
                    let drag_w = (avail_w - 52.0).max(80.0);
                    let (_drag_rect, drag_resp) =
                        ui.allocate_exact_size(Vec2::new(drag_w, 16.0), Sense::click_and_drag());
                    if drag_resp.drag_started() {
                        self.snap.dock_anchor = DockAnchor::Free;
                        self.send(UiCmd::SetDockAnchor(DockAnchor::Free));
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                        let close_tip = if self.snap.has_tray {
                            "Hide to top bar (Esc)"
                        } else {
                            "Quit Zenhush"
                        };
                        if icon_button(
                            ui,
                            &mut self.icons,
                            theme,
                            IconBtn {
                                kind: IconKind::Close,
                                size: 22.0,
                                icon_px: 12,
                                color: theme.subtext.gamma_multiply(0.85),
                                tooltip: close_tip,
                            },
                        ) {
                            self.close_popup(&ctx);
                        }
                        let pin_color = if self.snap.pinned {
                            theme.accent_text
                        } else {
                            theme.subtext.gamma_multiply(0.85)
                        };
                        if icon_button(
                            ui,
                            &mut self.icons,
                            theme,
                            IconBtn {
                                kind: IconKind::Pin,
                                size: 22.0,
                                icon_px: 12,
                                color: pin_color,
                                tooltip: if self.snap.pinned {
                                    "Unpin window (P)"
                                } else {
                                    "Pin window open (P)"
                                },
                            },
                        ) {
                            self.snap.pinned = !self.snap.pinned;
                            self.send(UiCmd::SetPinned(self.snap.pinned));
                        }
                    });
                });

                ui.add_space(2.0);

                // 1. Clean Hero Header (title + subtitle + copper circle CTA)
                ui.horizontal(|ui| {
                    ui.set_height(46.0);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let text_w = (avail_w - 56.0).max(80.0);
                    let full_name = self.full_title();

                    let (text_rect, _) =
                        ui.allocate_exact_size(Vec2::new(text_w, 46.0), Sense::hover());
                    let max_chars = ((text_w / 9.2).round() as usize).clamp(14, 34);
                    let shown_title = truncate_chars(&full_name, max_chars);
                    let sub_str = self.display_subtitle();
                    let sub_color = if self.snap.audio_error.is_some() {
                        theme.accent_text
                    } else {
                        theme.subtext
                    };
                    let tp = ui.painter_at(text_rect);
                    tp.text(
                        Pos2::new(text_rect.min.x, text_rect.min.y + 13.0),
                        egui::Align2::LEFT_CENTER,
                        &shown_title,
                        bold_font(16.5),
                        theme.text,
                    );
                    tp.text(
                        Pos2::new(text_rect.min.x, text_rect.min.y + 34.0),
                        egui::Align2::LEFT_CENTER,
                        &sub_str,
                        semibold_font(12.0),
                        sub_color,
                    );
                    if full_name != shown_title {
                        ui.interact(text_rect, ui.scope_id().with("hero_tip"), Sense::hover())
                            .on_hover_text(&full_name);
                    } else if let Some(ref err) = self.snap.audio_error {
                        ui.interact(text_rect, ui.scope_id().with("hero_err"), Sense::hover())
                            .on_hover_text(err);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (play_rect, play_resp) =
                            ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
                        let pp = ui.painter_at(play_rect);
                        let fill = if play_resp.is_pointer_button_down_on() {
                            theme.pressed
                        } else if play_resp.hovered() {
                            theme.accent.gamma_multiply(0.92)
                        } else {
                            theme.accent
                        };
                        pp.circle_filled(play_rect.center(), 22.0, fill);
                        if play_resp.has_focus() {
                            pp.circle_stroke(
                                play_rect.center(),
                                21.0,
                                Stroke::new(2.0_f32, theme.text),
                            );
                        }
                        let glyph = if self.snap.playing {
                            IconKind::Pause
                        } else {
                            IconKind::Play
                        };
                        if let Some(tex) = self.icons.texture(&ctx, glyph, theme.on_accent, 16) {
                            let nudge = if self.snap.playing { 0.0 } else { 1.5 };
                            pp.image(
                                tex.id(),
                                Rect::from_center_size(
                                    play_rect.center() + Vec2::new(nudge, 0.0),
                                    Vec2::splat(16.0),
                                ),
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                        if play_resp
                            .on_hover_text(if self.snap.playing {
                                "Pause focus audio (Space)"
                            } else {
                                "Play focus audio (Space)"
                            })
                            .clicked()
                        {
                            self.send(UiCmd::TogglePlay);
                        }
                    });
                });

                ui.add_space(14.0);

                // 2. Bare 28px Control-Center Mix Fader directly below Hero (zero headers)
                ui.horizontal(|ui| {
                    ui.set_height(28.0);
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);
                    let pill_w = (avail_w - 48.0).max(120.0);
                    let (pill_rect, pill_resp) =
                        ui.allocate_exact_size(Vec2::new(pill_w, 28.0), Sense::click_and_drag());

                    let mute_rect =
                        Rect::from_min_size(pill_rect.min + Vec2::new(2.0, 2.0), Vec2::splat(24.0));
                    if pill_resp.clicked() {
                        if let Some(pos) = pill_resp.interact_pointer_pos() {
                            if mute_rect.contains(pos) {
                                self.send(UiCmd::ToggleMute);
                            } else {
                                let frac =
                                    ((pos.x - pill_rect.min.x) / pill_rect.width()).clamp(0.0, 1.0);
                                let next = (frac * 100.0).round() as u8;
                                self.snap.volume = next;
                                self.snap.muted = false;
                                self.send(UiCmd::SetVolume(next));
                            }
                        }
                    } else if pill_resp.dragged()
                        && let Some(pos) = pill_resp.interact_pointer_pos()
                    {
                        let frac = ((pos.x - pill_rect.min.x) / pill_rect.width()).clamp(0.0, 1.0);
                        let next = (frac * 100.0).round() as u8;
                        if next != self.snap.volume || self.snap.muted {
                            self.snap.volume = next;
                            self.snap.muted = false;
                            self.send(UiCmd::SetVolume(next));
                        }
                    }
                    let _ =
                        pill_resp.on_hover_text("App mix volume (independent from system volume)");

                    let sp = ui.painter_at(pill_rect);
                    sp.rect_filled(pill_rect, CornerRadius::same(9), theme.inset);
                    let shown_vol = if self.snap.muted { 0 } else { self.snap.volume };
                    let fill_w = (pill_rect.width() * (shown_vol as f32 / 100.0)).round();
                    if fill_w > 1.0 {
                        let fill_col = if self.snap.muted {
                            theme.subtext.gamma_multiply(0.35)
                        } else {
                            theme.accent
                        };
                        let right_r = if shown_vol >= 97 { 9 } else { 3 };
                        let fill_rect = Rect::from_min_size(
                            pill_rect.min,
                            Vec2::new(fill_w, pill_rect.height()),
                        );
                        sp.rect_filled(
                            fill_rect,
                            CornerRadius {
                                nw: 9,
                                sw: 9,
                                ne: right_r,
                                se: right_r,
                            },
                            fill_col,
                        );
                    }
                    let cream = Color32::from_rgb(255, 244, 230);
                    if !self.snap.muted && shown_vol > 2 {
                        let cap_x = (pill_rect.min.x + fill_w - 4.0)
                            .clamp(pill_rect.min.x + 2.0, pill_rect.max.x - 5.0);
                        sp.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(cap_x, pill_rect.min.y + 6.0),
                                Vec2::new(2.5, 16.0),
                            ),
                            CornerRadius::same(2),
                            cream,
                        );
                    }
                    let mute_kind = if self.snap.muted || shown_vol == 0 {
                        IconKind::Mute
                    } else {
                        IconKind::Volume
                    };
                    let mute_icon_col = if fill_w > 18.0 && !self.snap.muted {
                        cream
                    } else {
                        theme.text
                    };
                    if let Some(tex) = self.icons.texture(&ctx, mute_kind, mute_icon_col, 14) {
                        sp.image(
                            tex.id(),
                            Rect::from_center_size(mute_rect.center(), Vec2::splat(14.0)),
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }

                    let vol_txt = if self.snap.muted {
                        "Mute".to_string()
                    } else {
                        format!("{}%", self.snap.volume)
                    };
                    let (pct_rect, _) =
                        ui.allocate_exact_size(Vec2::new(38.0, 28.0), Sense::hover());
                    ui.painter_at(pct_rect).text(
                        Pos2::new(pct_rect.max.x, pct_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        vol_txt,
                        semibold_font(12.5),
                        if self.snap.muted {
                            theme.subtext
                        } else {
                            theme.text
                        },
                    );
                });

                ui.add_space(14.0);

                // 3. Unified Source Console (#211D19 container: top local slot OR bottom open slot + 2x4 bank)
                let has_file = self.snap.active_file.is_some();
                let slot_h = if has_file { 34.0 } else { 30.0 };
                let console_h = 10.0 + slot_h + 11.0 + 67.0;
                let (console_rect, _) =
                    ui.allocate_exact_size(Vec2::new(avail_w, console_h), Sense::hover());
                ui.painter_at(console_rect).rect_filled(
                    console_rect,
                    CornerRadius::same(12),
                    theme.inset,
                );

                let inner_rect = console_rect.shrink(5.0);
                let mut console_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner_rect));
                console_ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let cw = inner_rect.width();

                    if let Some(file_path) = self.snap.active_file.clone() {
                        // Top local track slot inside unified console
                        let (slot_rect, _) =
                            ui.allocate_exact_size(Vec2::new(cw, 34.0), Sense::hover());
                        if self.snap.is_file_mode {
                            ui.painter_at(slot_rect).rect_filled(
                                slot_rect,
                                CornerRadius::same(8),
                                theme.bar,
                            );
                        }
                        let mut slot_ui = ui.new_child(
                            egui::UiBuilder::new().max_rect(slot_rect.shrink2(Vec2::new(8.0, 4.0))),
                        );
                        slot_ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                            let locked = self.is_locked_default();
                            let lock_fg = if locked {
                                theme.accent_text
                            } else {
                                theme.subtext
                            };
                            let lock_label_str = if locked { "Default" } else { "Set default" };
                            let def_galley = ui.fonts_mut(|f| {
                                f.layout_no_wrap(
                                    lock_label_str.to_string(),
                                    semibold_font(11.0),
                                    lock_fg,
                                )
                            });
                            let lock_group_w = 11.0 + 4.0 + def_galley.rect.width();
                            let lock_w = lock_group_w + 10.0;
                            let swap_w = 22.0;
                            let remove_w = 22.0;
                            let name_w = (ui.available_width() - lock_w - swap_w - remove_w - 10.0)
                                .max(40.0);

                            let full_track = self.active_track_title();
                            let max_track_chars = ((name_w / 7.2).round() as usize).clamp(8, 26);
                            let shown_track = truncate_chars(&full_track, max_track_chars);

                            let (n_rect, n_resp) =
                                ui.allocate_exact_size(Vec2::new(name_w, 26.0), Sense::click());
                            let np = ui.painter_at(n_rect);
                            let note_col = if self.snap.is_file_mode {
                                theme.accent_text
                            } else {
                                theme.accent
                            };
                            if let Some(tex) =
                                self.icons.texture(ui.ctx(), IconKind::Music, note_col, 13)
                            {
                                np.image(
                                    tex.id(),
                                    Rect::from_center_size(
                                        Pos2::new(n_rect.min.x + 6.5, n_rect.center().y),
                                        Vec2::splat(13.0),
                                    ),
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            let name_col = if n_resp.hovered() || self.snap.is_file_mode {
                                theme.accent_text
                            } else {
                                theme.text
                            };
                            np.text(
                                Pos2::new(n_rect.min.x + 19.0, n_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                shown_track,
                                semibold_font(12.0),
                                name_col,
                            );
                            if n_resp
                                .on_hover_text(format!("Play {}", full_track))
                                .clicked()
                            {
                                self.send(UiCmd::SelectFileMode);
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                                    if icon_button(
                                        ui,
                                        &mut self.icons,
                                        theme,
                                        IconBtn {
                                            kind: IconKind::Close,
                                            size: remove_w,
                                            icon_px: 12,
                                            color: theme.subtext,
                                            tooltip: "Remove local track",
                                        },
                                    ) {
                                        self.send(UiCmd::RemoveLocalTrack(file_path.clone()));
                                    }

                                    // Inline swap-file folder button
                                    let (swp_rect, swp_resp) =
                                        ui.allocate_exact_size(Vec2::splat(swap_w), Sense::click());
                                    let swp_p = ui.painter_at(swp_rect);
                                    if swp_resp.hovered() {
                                        swp_p.rect_filled(
                                            swp_rect,
                                            CornerRadius::same(6),
                                            theme.hover,
                                        );
                                    }
                                    draw_folder_glyph(
                                        &swp_p,
                                        swp_rect.center(),
                                        if swp_resp.hovered() {
                                            theme.text
                                        } else {
                                            theme.subtext
                                        },
                                    );
                                    if swp_resp
                                        .on_hover_text("Open another audio file… (O)")
                                        .clicked()
                                    {
                                        self.pick_local_file_async(false);
                                    }

                                    let (l_rect, l_resp) = ui.allocate_exact_size(
                                        Vec2::new(lock_w, 22.0),
                                        Sense::click(),
                                    );
                                    let lp = ui.painter_at(l_rect);
                                    if l_resp.hovered() {
                                        lp.rect_filled(l_rect, CornerRadius::same(6), theme.hover);
                                    }
                                    let lock_icon = if locked {
                                        IconKind::Lock
                                    } else {
                                        IconKind::Unlock
                                    };
                                    let start_x = l_rect.center().x - lock_group_w * 0.5;
                                    if let Some(tex) =
                                        self.icons.texture(ui.ctx(), lock_icon, lock_fg, 11)
                                    {
                                        lp.image(
                                            tex.id(),
                                            Rect::from_center_size(
                                                Pos2::new(start_x + 5.5, l_rect.center().y),
                                                Vec2::splat(11.0),
                                            ),
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    }
                                    lp.galley(
                                        Pos2::new(
                                            start_x + 15.0,
                                            l_rect.center().y - def_galley.rect.height() * 0.5,
                                        ),
                                        def_galley,
                                        lock_fg,
                                    );
                                    if l_resp
                                        .on_hover_text(if locked {
                                            "Locked as startup default — click to unlock (L)"
                                        } else {
                                            "Lock as startup default (L)"
                                        })
                                        .clicked()
                                    {
                                        self.send(UiCmd::ToggleLockDefault(file_path));
                                    }
                                },
                            );
                        });

                        ui.add_space(5.0);
                        draw_console_divider(ui, cw, theme.edge);
                        ui.add_space(5.0);
                    }

                    // Unified 2x4 Soundscape Bank
                    let pad_gap = 3.0;
                    let pad_w = (cw - pad_gap * 3.0) / 4.0;
                    for row in 0..2 {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(pad_gap, 0.0);
                            for col in 0..4 {
                                let sound = Sound::ALL[row * 4 + col];
                                let active =
                                    !self.snap.is_file_mode && self.snap.active_sound == sound;
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(pad_w, 32.0), Sense::click());
                                let p = ui.painter_at(rect);
                                if active {
                                    p.rect_filled(rect, CornerRadius::same(8), theme.bar);
                                } else if resp.hovered() {
                                    p.rect_filled(rect, CornerRadius::same(8), theme.hover);
                                }
                                if resp.has_focus() {
                                    p.rect_stroke(
                                        rect,
                                        CornerRadius::same(8),
                                        Stroke::new(2.0_f32, theme.text),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                let fg = if active {
                                    theme.accent_text
                                } else if resp.hovered() {
                                    theme.text
                                } else {
                                    theme.subtext
                                };
                                p.text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    sound.short_label(),
                                    semibold_font(12.0),
                                    fg,
                                );
                                if active {
                                    p.rect_filled(
                                        Rect::from_center_size(
                                            Pos2::new(rect.center().x, rect.max.y - 5.0),
                                            Vec2::new(12.0, 2.0),
                                        ),
                                        CornerRadius::same(1),
                                        theme.accent,
                                    );
                                }
                                if resp.clicked() {
                                    self.send(UiCmd::SelectSound(sound));
                                }
                            }
                        });
                        if row == 0 {
                            ui.add_space(3.0);
                        }
                    }

                    if !has_file {
                        ui.add_space(5.0);
                        draw_console_divider(ui, cw, theme.edge);
                        ui.add_space(5.0);

                        // Quiet centered Open local file… slot inside console bottom
                        let (open_rect, open_resp) =
                            ui.allocate_exact_size(Vec2::new(cw, 30.0), Sense::click());
                        let op = ui.painter_at(open_rect);
                        if open_resp.hovered() {
                            op.rect_filled(open_rect, CornerRadius::same(8), theme.hover);
                        }
                        let fg = if open_resp.hovered() {
                            theme.text
                        } else {
                            theme.subtext
                        };
                        let label_str = if self.snap.picking_file {
                            "Choosing…"
                        } else {
                            "Open local file…"
                        };
                        let g = ui.fonts_mut(|f| {
                            f.layout_no_wrap(label_str.to_string(), semibold_font(12.0), fg)
                        });
                        let total_w = 14.0 + 6.0 + g.rect.width();
                        let sx = open_rect.center().x - total_w * 0.5;
                        draw_folder_glyph(&op, Pos2::new(sx + 6.0, open_rect.center().y), fg);
                        op.galley(
                            Pos2::new(sx + 18.0, open_rect.center().y - g.rect.height() * 0.5),
                            g,
                            fg,
                        );
                        if open_resp
                            .on_hover_text(
                                "Choose or drop an audio file — remembered on launch (O)",
                            )
                            .clicked()
                        {
                            self.pick_local_file_async(false);
                        }
                    }
                });

                ui.add_space(12.0);
                let (hl_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 1.0), Sense::hover());
                ui.painter_at(hl_rect).rect_filled(
                    hl_rect,
                    CornerRadius::ZERO,
                    theme.edge.gamma_multiply(0.65),
                );
                ui.add_space(10.0);

                // 4. 1-Click Sleep Timer Presets Row
                ui.horizontal(|ui| {
                    ui.set_height(28.0);
                    let timer_on = self.snap.timer_minutes > 0;
                    let timer_txt = if let Some(rem) = self.snap.timer_remaining_secs {
                        if rem > 0 {
                            format_duration(rem)
                        } else {
                            "Timer".to_string()
                        }
                    } else if timer_on {
                        format!("{}m", self.snap.timer_minutes)
                    } else {
                        "Timer".to_string()
                    };
                    let t_fg = if timer_on {
                        theme.accent_text
                    } else {
                        theme.subtext
                    };
                    let t_galley = ui.fonts_mut(|f| {
                        f.layout_no_wrap(timer_txt.clone(), semibold_font(12.0), t_fg)
                    });
                    let (t_rect, t_resp) = ui.allocate_exact_size(
                        Vec2::new(t_galley.rect.width() + 26.0, 26.0),
                        Sense::click(),
                    );
                    let tp = ui.painter_at(t_rect);
                    if t_resp.hovered() {
                        tp.rect_filled(t_rect, CornerRadius::same(7), theme.hover);
                    }
                    let tc = Pos2::new(t_rect.min.x + 9.0, t_rect.center().y + 0.5);
                    tp.circle_stroke(tc, 4.5, Stroke::new(1.3_f32, t_fg));
                    tp.line_segment(
                        [tc, Pos2::new(tc.x, tc.y - 2.3)],
                        Stroke::new(1.3_f32, t_fg),
                    );
                    tp.line_segment(
                        [tc, Pos2::new(tc.x + 2.0, tc.y + 1.0)],
                        Stroke::new(1.3_f32, t_fg),
                    );
                    tp.line_segment(
                        [
                            Pos2::new(tc.x - 1.8, tc.y - 6.0),
                            Pos2::new(tc.x + 1.8, tc.y - 6.0),
                        ],
                        Stroke::new(1.3_f32, t_fg),
                    );
                    tp.galley(
                        Pos2::new(
                            t_rect.min.x + 19.0,
                            t_rect.center().y - t_galley.rect.height() * 0.5,
                        ),
                        t_galley,
                        t_fg,
                    );
                    if t_resp.on_hover_text("Cycle sleep timer (T)").clicked() {
                        let cur = self.snap.timer_minutes;
                        let idx = TIMER_CYCLE.iter().position(|&(m, _)| m == cur).unwrap_or(0);
                        let next = TIMER_CYCLE[(idx + 1) % TIMER_CYCLE.len()].0;
                        self.snap.timer_minutes = next;
                        self.send(UiCmd::SetTimer(next));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Segmented 1-click presets container (#211D19, 9px radius, 3px pad)
                        let seg_w = 148.0;
                        let (seg_rect, _) =
                            ui.allocate_exact_size(Vec2::new(seg_w, 28.0), Sense::hover());
                        ui.painter_at(seg_rect).rect_filled(
                            seg_rect,
                            CornerRadius::same(9),
                            theme.inset,
                        );
                        let inner_seg = seg_rect.shrink(3.0);
                        let opt_gap = 2.0;
                        let opt_w = (inner_seg.width() - opt_gap * 3.0) / 4.0;
                        let mut seg_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(inner_seg)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        );
                        seg_ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(opt_gap, 0.0);
                            for &(mins, label) in &TIMER_PRESETS {
                                let active = self.snap.timer_minutes == mins;
                                let (o_rect, o_resp) = ui.allocate_exact_size(
                                    Vec2::new(opt_w, inner_seg.height()),
                                    Sense::click(),
                                );
                                let op = ui.painter_at(o_rect);
                                if active {
                                    op.rect_filled(o_rect, CornerRadius::same(6), theme.bar);
                                } else if o_resp.hovered() {
                                    op.rect_filled(o_rect, CornerRadius::same(6), theme.hover);
                                }
                                let fg = if active {
                                    theme.accent_text
                                } else if o_resp.hovered() {
                                    theme.text
                                } else {
                                    theme.subtext
                                };
                                op.text(
                                    o_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    label,
                                    semibold_font(11.0),
                                    fg,
                                );
                                if o_resp.clicked() {
                                    self.snap.timer_minutes = mins;
                                    self.send(UiCmd::SetTimer(mins));
                                }
                            }
                        });
                    });
                });

                // 5. Quiet Switch Footer
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.set_height(22.0);
                    let (sw_rect, sw_resp) =
                        ui.allocate_exact_size(Vec2::new(130.0, 22.0), Sense::click());
                    let sp = ui.painter_at(sw_rect);
                    let track = Rect::from_min_size(
                        Pos2::new(sw_rect.min.x, sw_rect.center().y - 7.0),
                        Vec2::new(24.0, 14.0),
                    );
                    sp.rect_filled(
                        track,
                        CornerRadius::same(7),
                        if self.snap.autostart_enabled {
                            theme.accent
                        } else {
                            theme.hover
                        },
                    );
                    let kx = if self.snap.autostart_enabled {
                        track.max.x - 7.0
                    } else {
                        track.min.x + 7.0
                    };
                    sp.circle_filled(Pos2::new(kx, track.center().y), 5.0, theme.text);
                    sp.text(
                        Pos2::new(track.max.x + 7.0, sw_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Start at login",
                        semibold_font(11.5),
                        if self.snap.autostart_enabled {
                            theme.text
                        } else {
                            theme.subtext
                        },
                    );
                    if sw_resp.clicked() {
                        let target = !self.snap.autostart_enabled;
                        self.send(UiCmd::SetAutostart(target));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let q_galley = ui.fonts_mut(|f| {
                            f.layout_no_wrap("Quit".to_string(), semibold_font(11.5), theme.subtext)
                        });
                        let (q_rect, q_resp) = ui.allocate_exact_size(
                            Vec2::new(q_galley.rect.width() + 12.0, 22.0),
                            Sense::click(),
                        );
                        let qp = ui.painter_at(q_rect);
                        if q_resp.hovered() {
                            qp.rect_filled(q_rect, CornerRadius::same(6), theme.hover);
                        }
                        qp.text(
                            q_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Quit",
                            semibold_font(11.5),
                            if q_resp.hovered() {
                                theme.text
                            } else {
                                theme.subtext
                            },
                        );
                        if q_resp.clicked() {
                            self.send(UiCmd::QuitDaemon);
                        }
                    });
                });

                if shortcuts::is_gnome() && !self.snap.gnome_popover_active {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Log out & back in once for top-bar popover")
                            .font(semibold_font(11.0))
                            .color(theme.subtext),
                    );
                }
                let ch = (ui.cursor().top() - start_y).max(160.0);
                self.measured_h = (ch + 30.0).ceil();
            });
    }
}

impl eframe::App for ZenhushUiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_core(&ctx);

        let focused = ctx.input(|i| i.focused);
        if !focused
            && self.was_focused
            && !self.snap.pinned
            && self.snap.has_tray
            && !self.snap.picking_file
            && Instant::now() >= self.suppress_hide_until
        {
            self.close_popup(&ctx);
        }
        self.was_focused = focused;

        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);

        let theme = self.theme(&ctx);
        self.render_card(ui, theme);
        self.apply_window_geometry(&ctx);

        if self.snap.playing || self.snap.timer_remaining_secs.is_some() || self.snap.picking_file {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            ctx.request_repaint_after(Duration::from_secs(5));
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if use_curved_transparent() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            let bg = if visuals.dark_mode {
                DARK.card
            } else {
                LIGHT.card
            };
            [
                bg.r() as f32 / 255.0,
                bg.g() as f32 / 255.0,
                bg.b() as f32 / 255.0,
                1.0,
            ]
        }
    }
}

struct IconBtn<'a> {
    kind: IconKind,
    size: f32,
    icon_px: u32,
    color: Color32,
    tooltip: &'a str,
}

fn icon_button(ui: &mut egui::Ui, icons: &mut IconCache, theme: Theme, spec: IconBtn<'_>) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(spec.size), Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        theme.pressed.gamma_multiply(0.35)
    } else if resp.hovered() {
        theme.hover
    } else {
        Color32::TRANSPARENT
    };
    let p = ui.painter_at(rect);
    if bg != Color32::TRANSPARENT {
        p.rect_filled(rect, CornerRadius::same(7), bg);
    }
    if resp.has_focus() {
        p.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(2.0_f32, theme.text),
            egui::StrokeKind::Inside,
        );
    }
    if let Some(tex) = icons.texture(ui.ctx(), spec.kind, spec.color, spec.icon_px) {
        p.image(
            tex.id(),
            Rect::from_center_size(rect.center(), Vec2::splat(spec.icon_px as f32)),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    resp.on_hover_text(spec.tooltip).clicked()
}

fn draw_folder_glyph(p: &egui::Painter, center: Pos2, fg: Color32) {
    let fx = center.x - 5.25;
    let fy = center.y - 4.5;
    p.rect_stroke(
        Rect::from_min_size(Pos2::new(fx, fy + 2.0), Vec2::new(10.5, 7.2)),
        CornerRadius::same(2),
        Stroke::new(1.25_f32, fg),
        egui::StrokeKind::Middle,
    );
    p.line_segment(
        [Pos2::new(fx + 0.5, fy + 2.0), Pos2::new(fx + 4.5, fy + 0.5)],
        Stroke::new(1.25_f32, fg),
    );
}

fn draw_console_divider(ui: &mut egui::Ui, width: f32, edge: Color32) {
    let (div_rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter_at(div_rect).rect_filled(
        div_rect.shrink2(Vec2::new(4.0, 0.0)),
        CornerRadius::ZERO,
        edge.gamma_multiply(0.55),
    );
}
