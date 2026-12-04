//! Native GNOME Shell Top-Bar Popover extension (`zenhush@zenhush.app`, GNOME 45–51).
//!
//! Renders the entire Zenhush experience directly inside the GNOME top bar
//! (native PanelMenu.Button + anchored PopupMenu), driven over D-Bus by the
//! lightweight ~15 MB Zenhush Core daemon. Zero floating OpenGL windows, zero
//! black-corner artifacts, zero laptop heating.

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use tokio::runtime::Builder;
    use zbus::{Connection, OwnedVariant};

    const UUID: &str = "zenhush@zenhush.app";
    const EXT_VERSION: u32 = 12;

    const METADATA_JSON: &str = r#"{
  "uuid": "zenhush@zenhush.app",
  "name": "Zenhush",
  "description": "Minimal focus audio player directly in your GNOME top bar.",
  "shell-version": ["45", "46", "47", "48", "49", "50", "51"],
  "version": 12
}
"#;

    fn dbus_block_on<F: std::future::Future>(fut: F) -> Option<F::Output> {
        Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()
            .map(|rt| rt.block_on(fut))
    }

    /// Crisp 3-bar harmonic waveform symbolic SVG icon for the GNOME top bar.
    const SYMBOLIC_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <rect x="2" y="5" width="2.6" height="6" rx="1.3" fill="#bebebe"/>
  <rect x="6.7" y="2" width="2.6" height="12" rx="1.3" fill="#bebebe"/>
  <rect x="11.4" y="4" width="2.6" height="8" rx="1.3" fill="#bebebe"/>
</svg>
"##;

    const STYLESHEET_CSS: &str = r#".zenhush-panel-pill {
  spacing: 6px;
  padding: 2px 10px 2px 8px;
  border-radius: 99px;
  background-color: rgba(255, 248, 238, 0.07);
  border: 1px solid rgba(255, 248, 238, 0.11);
  transition-duration: 120ms;
}
.zenhush-panel-pill.playing {
  background-color: rgba(209, 135, 66, 0.20);
  border-color: rgba(229, 169, 110, 0.48);
}
.zenhush-panel-icon {
  color: rgba(246, 240, 232, 0.90);
}
.zenhush-panel-pill.playing .zenhush-panel-icon {
  color: #E5A96E;
}
.zenhush-panel-label {
  font-size: 12px;
  font-weight: 600;
  font-feature-settings: "tnum";
  color: #EAE3D8;
}
.zenhush-panel-pill.playing .zenhush-panel-label {
  color: #F6D5AC;
}

/* Single outer popover silhouette (high specificity beats Yaru/Adwaita .popup-menu-boxpointer) */
.popup-menu-boxpointer.zenhush-menu-shell,
.zenhush-menu-shell {
  -arrow-background-color: #171412;
  -arrow-border-color: rgba(255, 244, 230, 0.11);
  -arrow-border-width: 1px;
  -arrow-border-radius: 16px;
}
.popup-menu-boxpointer.zenhush-menu-shell .zenhush-menu-box.popup-menu-content,
.popup-menu-boxpointer.zenhush-menu-shell .popup-menu-content,
.zenhush-menu-shell .zenhush-menu-box.popup-menu-content,
.zenhush-menu-shell .popup-menu-content,
.zenhush-menu-box {
  background-color: transparent;
  border: none;
  box-shadow: none;
  padding: 0;
  margin: 0;
}
.zenhush-menu-item {
  padding: 0;
  margin: 0;
  background-color: transparent;
}

.zenhush-menu-root {
  width: 326px;
  padding: 18px 18px 14px;
  spacing: 14px;
  border-radius: 15px;
  background-color: #171412;
  background-gradient-direction: vertical;
  background-gradient-start: #1B1714;
  background-gradient-end: #14110F;
  border-top: 1px solid rgba(255, 244, 230, 0.08);
}
.zenhush-menu-root.no-motion * {
  transition-duration: 0ms;
}

/* 1. Open Hero Header (zero card border, zero eyebrow tag) */
.zenhush-hero {
  padding: 2px;
  spacing: 12px;
}
.zenhush-hero-text {
  spacing: 3px;
}
.zenhush-title {
  font-size: 16.5px;
  font-weight: 700;
  color: #F6F0E8;
}
.zenhush-subtitle {
  font-size: 12px;
  color: #A69C90;
}
.zenhush-subtitle.error {
  color: #F2B880;
}

/* Sole solid-filled primary CTA with subtle warm bevel + playing glow */
.zenhush-play-btn {
  width: 44px;
  height: 44px;
  border-radius: 99px;
  background-color: #C8823E;
  background-gradient-direction: vertical;
  background-gradient-start: #E49F5A;
  background-gradient-end: #BF7835;
  color: #16110C;
  border: 1px solid rgba(255, 240, 220, 0.30);
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.38), 0 0 14px rgba(209, 135, 66, 0.16);
  transition-duration: 140ms;
}
.zenhush-play-btn.playing {
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.42), 0 0 18px rgba(209, 135, 66, 0.28);
}
.zenhush-play-btn:hover {
  background-gradient-start: #ECA965;
  background-gradient-end: #CA833E;
}
.zenhush-play-btn:active {
  background-gradient-start: #BA7533;
  background-gradient-end: #A96728;
}
.zenhush-play-btn:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}

/* 2. Bare 28px Control-Center Mix Fader */
.zenhush-mix-row {
  spacing: 10px;
}
.zenhush-fader-pill {
  height: 28px;
  min-height: 28px;
  min-width: 180px;
  border-radius: 9px;
  background-color: #211D19;
  box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.35), 0 1px 0 rgba(255, 244, 230, 0.035);
}
.zenhush-fader-pill:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-fader-mute {
  width: 24px;
  height: 24px;
  border-radius: 6px;
  background-color: transparent;
  color: #F6EFE6;
  transition-duration: 120ms;
}
.zenhush-fader-mute:hover {
  background-color: rgba(255, 244, 230, 0.14);
}
.zenhush-fader-mute:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-fader-mute.muted {
  color: #B0A69A;
}
.zenhush-vol-pct {
  font-size: 12.5px;
  font-weight: 600;
  font-feature-settings: "tnum";
  color: #F5EFE6;
  min-width: 38px;
  text-align: right;
}
.zenhush-vol-pct.muted {
  color: #B0A69A;
}

/* 3. Unified Source Console (concentric 13px = 8px pad + 5px padding, recessed depth) */
.zenhush-console {
  background-color: #1F1B18;
  background-gradient-direction: vertical;
  background-gradient-start: #1C1815;
  background-gradient-end: #221D19;
  border-radius: 13px;
  padding: 5px;
  spacing: 5px;
  box-shadow: inset 0 1px 0 rgba(0, 0, 0, 0.38), 0 1px 0 rgba(255, 244, 230, 0.035);
}
.zenhush-console-divider {
  height: 1px;
  min-height: 1px;
  margin: 0 4px;
  background-color: rgba(255, 244, 230, 0.055);
}
.zenhush-console-grid {
  spacing: 3px;
}
.zenhush-pad {
  min-height: 32px;
  height: 32px;
  padding: 0 4px;
  border-radius: 8px;
  border: 1px solid transparent;
  background-color: transparent;
  color: #ABA195;
  font-size: 12px;
  font-weight: 500;
  transition-duration: 140ms;
}
.zenhush-pad:hover {
  background-color: rgba(255, 244, 230, 0.055);
  color: #EAE3D8;
}
.zenhush-pad:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-pad.active {
  background-color: #33271B;
  background-gradient-direction: vertical;
  background-gradient-start: #3B2D1F;
  background-gradient-end: #2D2217;
  border: 1px solid rgba(229, 169, 110, 0.20);
  color: #F6D5AC;
  font-weight: 700;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.28);
}
.zenhush-pad.active:hover {
  background-gradient-start: #433323;
  background-gradient-end: #34271B;
  color: #F6D5AC;
}
.zenhush-pad-label {
  font-size: 12px;
}
.zenhush-pad-bar {
  width: 12px;
  height: 2px;
  border-radius: 99px;
  background-color: #E29B54;
  transition-duration: 150ms;
}

/* Integrated Local Track Slot inside Console */
.zenhush-local-slot {
  min-height: 32px;
  padding: 2px 6px 2px 8px;
  spacing: 4px;
  border-radius: 8px;
  border: 1px solid transparent;
  background-color: transparent;
  transition-duration: 140ms;
}
.zenhush-local-slot.active {
  background-color: #33271B;
  background-gradient-direction: vertical;
  background-gradient-start: #3B2D1F;
  background-gradient-end: #2D2217;
  border: 1px solid rgba(229, 169, 110, 0.20);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.28);
}
.zenhush-track-select {
  padding: 3px 4px 3px 0;
  border-radius: 6px;
  font-size: 12px;
  font-weight: 600;
  color: #F2EAE0;
  background-color: transparent;
}
.zenhush-local-slot.active .zenhush-track-select {
  color: #F6D5AC;
}
.zenhush-track-select:hover {
  color: #F6D5AC;
}
.zenhush-track-select:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-track-note {
  color: #E29B54;
}
.zenhush-inline-action {
  padding: 3px 6px;
  border-radius: 6px;
  font-size: 11px;
  font-weight: 600;
  color: #8E8478;
  background-color: transparent;
  border: none;
  transition-duration: 120ms;
}
.zenhush-inline-action:hover {
  background-color: rgba(255, 244, 230, 0.08);
  color: #F5EFE6;
}
.zenhush-inline-action:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-inline-action.locked {
  color: #E5A96E;
}
.zenhush-inline-icon-btn {
  width: 22px;
  height: 22px;
  border-radius: 6px;
  color: #8E8478;
  background-color: transparent;
  transition-duration: 120ms;
}
.zenhush-inline-icon-btn:hover {
  background-color: rgba(255, 244, 230, 0.09);
  color: #F5EFE6;
}
.zenhush-inline-icon-btn:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-open-slot {
  min-height: 30px;
  border-radius: 8px;
  font-size: 12px;
  font-weight: 600;
  color: #B4AAA0;
  background-color: transparent;
  transition-duration: 120ms;
}
.zenhush-open-slot:hover {
  background-color: rgba(255, 244, 230, 0.055);
  color: #F5EFE6;
}
.zenhush-open-slot:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}

/* Hairline + 1-Click Sleep Timer Presets Row */
.zenhush-hairline {
  height: 1px;
  min-height: 1px;
  background-color: rgba(255, 244, 230, 0.065);
}
.zenhush-timer-row {
  spacing: 8px;
}
.zenhush-timer-readout {
  padding: 4px 6px 4px 2px;
  border-radius: 7px;
  font-size: 12px;
  font-weight: 600;
  font-feature-settings: "tnum";
  color: #8E8478;
  background-color: transparent;
  transition-duration: 120ms;
}
.zenhush-timer-readout:hover {
  background-color: rgba(255, 244, 230, 0.055);
  color: #F5EFE6;
}
.zenhush-timer-readout:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-timer-readout.active {
  color: #F6D5AC;
}
.zenhush-timer-seg {
  background-color: #1E1A17;
  border-radius: 9px;
  padding: 3px;
  spacing: 2px;
  box-shadow: inset 0 1px 0 rgba(0, 0, 0, 0.35), 0 1px 0 rgba(255, 244, 230, 0.035);
}
.zenhush-timer-opt {
  padding: 4px 8px;
  border-radius: 6px;
  border: 1px solid transparent;
  font-size: 11px;
  font-weight: 600;
  font-feature-settings: "tnum";
  color: #ABA195;
  background-color: transparent;
  transition-duration: 140ms;
}
.zenhush-timer-opt:hover {
  background-color: rgba(255, 244, 230, 0.055);
  color: #EAE3D8;
}
.zenhush-timer-opt:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-timer-opt.active {
  background-color: #33271B;
  background-gradient-direction: vertical;
  background-gradient-start: #3B2D1F;
  background-gradient-end: #2D2217;
  border: 1px solid rgba(229, 169, 110, 0.20);
  color: #F6D5AC;
  font-weight: 700;
}

/* Quiet Switch Footer */
.zenhush-footer {
  padding: 2px 2px 0;
}
.zenhush-switch-btn {
  padding: 3px 6px 3px 0;
  border-radius: 7px;
  font-size: 11.5px;
  color: #8B8176;
  background-color: transparent;
}
.zenhush-switch-btn:hover {
  color: #EAE3D8;
}
.zenhush-switch-btn:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-switch-btn.on {
  color: #E6DDD0;
}
.zenhush-switch-track {
  width: 24px;
  height: 14px;
  border-radius: 99px;
  padding: 2px;
  background-color: #2C2722;
  transition-duration: 120ms;
}
.zenhush-switch-btn.on .zenhush-switch-track {
  background-color: #C47D39;
}
.zenhush-switch-knob {
  width: 10px;
  height: 10px;
  border-radius: 99px;
  background-color: #F5EFE6;
}
.zenhush-quit-link {
  padding: 3px 6px;
  border-radius: 7px;
  font-size: 11.5px;
  font-weight: 500;
  color: #9A9084;
  background-color: transparent;
}
.zenhush-quit-link:hover {
  background-color: rgba(255, 244, 230, 0.06);
  color: #F5EFE6;
}
.zenhush-quit-link:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
"#;

    const EXTENSION_JS: &str = r#"import Atk from 'gi://Atk';
import Cairo from 'gi://cairo';
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const BUS_NAME = 'org.mpris.MediaPlayer2.zenhush';
const OBJ_PATH = '/org/mpris/MediaPlayer2';
const PLAYER_IFACE = 'org.mpris.MediaPlayer2.Player';
const CTRL_IFACE = 'org.zenhush.Control';
const PROPS_IFACE = 'org.freedesktop.DBus.Properties';

const SOUNDS = ['Brown', 'Pink', 'White', 'Rain', 'Ocean', 'Fire', 'Forest', 'Focus'];

function fmtTime(secs) {
    const s = Math.max(0, Math.floor(secs));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    if (h > 0) return `${h}:${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
    return `${m}:${String(r).padStart(2, '0')}`;
}

function trunc(str, max) {
    if (!str) return '';
    return str.length > max ? str.slice(0, max - 1) + '…' : str;
}

const ZenhushIndicator = GObject.registerClass(
class ZenhushIndicator extends PanelMenu.Button {
    _init(extPath) {
        super._init(0.5, 'Zenhush', false);

        this._state = {
            playing: false,
            has_played: false,
            is_file: false,
            sound_idx: 0,
            title: 'Brown Noise',
            subtitle: 'deep and warm',
            volume: 70,
            muted: false,
            timer_minutes: 0,
            timer_remaining_secs: null,
            has_file: false,
            file_title: '',
            locked_default: false,
            autostart: false,
            audio_error: null,
        };
        this._draggingVol = false;

        this._pill = new St.BoxLayout({
            style_class: 'zenhush-panel-pill',
            y_align: Clutter.ActorAlign.CENTER,
        });
        const iconFile = Gio.File.new_for_path(`${extPath}/zenhush-symbolic.svg`);
        this._panelIcon = new St.Icon({
            gicon: Gio.FileIcon.new(iconFile),
            icon_size: 14,
            style_class: 'zenhush-panel-icon',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._dot = new St.Widget({
            style_class: 'zenhush-panel-dot',
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        this._panelLabel = new St.Label({
            text: 'Zenhush',
            style_class: 'zenhush-panel-label',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._pill.add_child(this._panelIcon);
        this._pill.add_child(this._dot);
        this._pill.add_child(this._panelLabel);
        this.add_child(this._pill);

        // Middle-click = instant Play/Pause (no scroll-wheel volume jumps)
        this.connect('button-press-event', (_actor, event) => {
            if (event.get_button() === 2) {
                this._callPlayer('PlayPause');
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });

        this._buildMenu();
        this.visible = false;
    }

    _buildMenu() {
        this.menu.actor.add_style_class_name('zenhush-menu-shell');
        this.menu.box.add_style_class_name('zenhush-menu-box');

        const containerItem = new PopupMenu.PopupBaseMenuItem({
            reactive: false,
            can_focus: false,
            style_class: 'zenhush-menu-item',
        });
        containerItem.track_hover = false;

        this._animationsOk = St.Settings.get().enable_animations;
        this._root = new St.BoxLayout({
            vertical: true,
            style_class: this._animationsOk ? 'zenhush-menu-root' : 'zenhush-menu-root no-motion',
        });
        const root = this._root;

        // 1. Open Hero Header (no card border, no eyebrow tag)
        const hero = new St.BoxLayout({
            style_class: 'zenhush-hero',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        const heroText = new St.BoxLayout({
            vertical: true,
            style_class: 'zenhush-hero-text',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });

        this._titleLabel = new St.Label({text: 'Brown Noise', style_class: 'zenhush-title'});
        this._subtitleLabel = new St.Label({text: 'Deep and warm', style_class: 'zenhush-subtitle'});
        heroText.add_child(this._titleLabel);
        heroText.add_child(this._subtitleLabel);

        this._playIcon = new St.Icon({
            icon_name: 'media-playback-start-symbolic',
            icon_size: 16,
            translation_x: 1.5,
        });
        this._playBtn = new St.Button({
            style_class: 'zenhush-play-btn',
            child: this._playIcon,
            can_focus: true,
            accessible_name: 'Play focus audio',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._playBtn.connect('clicked', () => this._callPlayer('PlayPause'));
        this._bindPressScale(this._playBtn);

        hero.add_child(heroText);
        hero.add_child(this._playBtn);
        root.add_child(hero);

        // 2. Bare 28px Control-Center Mix Fader directly below Hero
        const mixRow = new St.BoxLayout({
            style_class: 'zenhush-mix-row',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });

        this._volHit = new St.Widget({
            style_class: 'zenhush-fader-pill',
            x_expand: true,
            height: 28,
            y_align: Clutter.ActorAlign.CENTER,
            reactive: true,
            can_focus: true,
            accessible_role: Atk.Role.SLIDER,
            accessible_name: 'App mix volume, independent of system volume',
            layout_manager: new Clutter.BinLayout(),
        });
        this._volCanvas = new St.DrawingArea({
            x_expand: true,
            y_expand: true,
        });
        this._volCanvas.connect('repaint', area => this._drawVolumeFader(area));
        this._muteIcon = new St.Icon({
            icon_name: 'audio-volume-high-symbolic',
            icon_size: 14,
        });
        this._muteBtn = new St.Button({
            style_class: 'zenhush-fader-mute',
            child: this._muteIcon,
            width: 24,
            height: 24,
            can_focus: true,
            x_expand: true,
            x_align: Clutter.ActorAlign.START,
            y_align: Clutter.ActorAlign.CENTER,
            style: 'margin-left: 2px;',
            accessible_name: 'Mute Zenhush app mix',
        });
        this._muteBtn.connect('clicked', () => this._callCtrl('ToggleMute', null));

        this._volHit.add_child(this._volCanvas);
        this._volHit.add_child(this._muteBtn);

        this._volHit.connect('notify::allocation', () => {
            this._updateVolumeBar(this._state.volume ?? 70, Boolean(this._state.muted));
        });
        this._volHit.connect('button-press-event', (_a, ev) => {
            const src = ev.get_source();
            if (src === this._muteBtn || this._muteBtn.contains(src)) {
                return Clutter.EVENT_PROPAGATE;
            }
            this._draggingVol = true;
            this._volHit.grab_key_focus();
            this._applyVolPointer(ev);
            return Clutter.EVENT_STOP;
        });
        this._volHit.connect('motion-event', (_a, ev) => {
            if (this._draggingVol) {
                if ((ev.get_state() & Clutter.ModifierType.BUTTON1_MASK) === 0) {
                    this._draggingVol = false;
                    return Clutter.EVENT_PROPAGATE;
                }
                this._applyVolPointer(ev);
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._volHit.connect('button-release-event', () => {
            this._draggingVol = false;
            return Clutter.EVENT_STOP;
        });
        this._volHit.connect('leave-event', (_a, ev) => {
            if ((ev.get_state() & Clutter.ModifierType.BUTTON1_MASK) === 0) {
                this._draggingVol = false;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._volHit.connect('scroll-event', (_a, ev) => {
            const dir = ev.get_scroll_direction();
            const cur = this._state.volume ?? 70;
            let delta = 0;
            if (dir === Clutter.ScrollDirection.UP) delta = 2;
            else if (dir === Clutter.ScrollDirection.DOWN) delta = -2;
            else if (dir === Clutter.ScrollDirection.SMOOTH) {
                const [, dy] = ev.get_scroll_delta();
                delta = dy < 0 ? 2 : (dy > 0 ? -2 : 0);
            }
            if (delta !== 0) {
                const next = Math.max(0, Math.min(100, cur + delta));
                this._state.volume = next;
                this._state.muted = false;
                this._updateVolumeBar(next, false);
                this._callCtrl('SetVolumePct', new GLib.Variant('(y)', [next]));
            }
            return Clutter.EVENT_STOP;
        });
        this._volHit.connect('key-press-event', (_a, ev) => {
            const sym = ev.get_key_symbol();
            const step = (ev.get_state() & Clutter.ModifierType.SHIFT_MASK) ? 1 : 5;
            const cur = this._state.volume ?? 70;
            let next = null;
            if (sym === Clutter.KEY_Left || sym === Clutter.KEY_Down) {
                next = Math.max(0, cur - step);
            } else if (sym === Clutter.KEY_Right || sym === Clutter.KEY_Up) {
                next = Math.min(100, cur + step);
            } else if (sym === Clutter.KEY_Home) {
                next = 0;
            } else if (sym === Clutter.KEY_End) {
                next = 100;
            }
            if (next !== null) {
                this._state.volume = next;
                this._state.muted = false;
                this._updateVolumeBar(next, false);
                this._callCtrl('SetVolumePct', new GLib.Variant('(y)', [next]));
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });

        this._volPctLabel = new St.Label({
            text: '70%',
            style_class: 'zenhush-vol-pct',
            y_align: Clutter.ActorAlign.CENTER,
        });

        mixRow.add_child(this._volHit);
        mixRow.add_child(this._volPctLabel);
        root.add_child(mixRow);

        // 3. Unified Source Console (top local track slot when loaded, 2x4 bank, or bottom open slot)
        const consoleBox = new St.BoxLayout({
            vertical: true,
            style_class: 'zenhush-console',
            x_expand: true,
        });

        // 3a. Top Local Track Slot (when has_file === true)
        this._fileRow = new St.BoxLayout({
            style_class: 'zenhush-local-slot',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        const trackContent = new St.BoxLayout({
            style: 'spacing: 6px;',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._trackIcon = new St.Icon({
            icon_name: 'audio-x-generic-symbolic',
            icon_size: 13,
            style_class: 'zenhush-track-note',
        });
        this._trackNameLabel = new St.Label({
            text: 'Local track',
            y_align: Clutter.ActorAlign.CENTER,
        });
        trackContent.add_child(this._trackIcon);
        trackContent.add_child(this._trackNameLabel);
        this._fileSelectBtn = new St.Button({
            child: trackContent,
            style_class: 'zenhush-track-select',
            can_focus: true,
            x_expand: true,
            x_align: Clutter.ActorAlign.START,
        });
        this._fileSelectBtn.connect('clicked', () => {
            if (this._state.has_file) {
                this._callCtrl('SelectFile', null);
            } else {
                this.menu.close();
                this._callCtrl('PickFile', null);
            }
        });

        this._lockIcon = new St.Icon({
            icon_name: 'changes-allow-symbolic',
            icon_size: 11,
        });
        const lockContent = new St.BoxLayout({
            style: 'spacing: 4px;',
            y_align: Clutter.ActorAlign.CENTER,
        });
        lockContent.add_child(this._lockIcon);
        this._lockLabel = new St.Label({
            text: 'Set default',
            y_align: Clutter.ActorAlign.CENTER,
        });
        lockContent.add_child(this._lockLabel);

        this._lockBtn = new St.Button({
            child: lockContent,
            style_class: 'zenhush-inline-action',
            can_focus: true,
        });
        this._lockBtn.connect('clicked', () => {
            if (this._state.has_file) {
                this._callCtrl('ToggleLockDefault', null);
            } else {
                this.menu.close();
                this._callCtrl('PickAndLockFile', null);
            }
        });

        const swapIcon = new St.Icon({icon_name: 'folder-open-symbolic', icon_size: 12});
        this._swapFileBtn = new St.Button({
            style_class: 'zenhush-inline-icon-btn',
            child: swapIcon,
            can_focus: true,
            accessible_name: 'Choose another audio file',
            has_tooltip: true,
            tooltip_text: 'Open another audio file…',
        });
        this._swapFileBtn.connect('clicked', () => {
            this.menu.close();
            this._callCtrl('PickFile', null);
        });

        const clearIcon = new St.Icon({icon_name: 'window-close-symbolic', icon_size: 12});
        this._clearFileBtn = new St.Button({
            style_class: 'zenhush-inline-icon-btn',
            child: clearIcon,
            can_focus: true,
            accessible_name: 'Remove local track',
            has_tooltip: true,
            tooltip_text: 'Remove local track',
        });
        this._clearFileBtn.connect('clicked', () => this._callCtrl('RemoveFile', null));

        this._fileRow.add_child(this._fileSelectBtn);
        this._fileRow.add_child(this._lockBtn);
        this._fileRow.add_child(this._swapFileBtn);
        this._fileRow.add_child(this._clearFileBtn);
        consoleBox.add_child(this._fileRow);

        this._topConsoleSep = new St.Widget({
            style_class: 'zenhush-console-divider',
            x_expand: true,
            visible: false,
        });
        consoleBox.add_child(this._topConsoleSep);

        // 3b. Unified 2x4 Soundscape Bank
        const bank = new St.BoxLayout({
            vertical: true,
            style_class: 'zenhush-console-grid',
            x_expand: true,
        });
        this._soundBtns = [];
        this._soundBars = [];
        for (let r = 0; r < 2; r++) {
            const row = new St.Widget({
                x_expand: true,
                layout_manager: new Clutter.BoxLayout({
                    orientation: Clutter.Orientation.HORIZONTAL,
                    homogeneous: true,
                    spacing: 3,
                }),
            });
            for (let c = 0; c < 4; c++) {
                const idx = r * 4 + c;
                const inner = new St.BoxLayout({
                    vertical: true,
                    x_expand: true,
                    y_align: Clutter.ActorAlign.CENTER,
                    style: 'spacing: 3px;',
                });
                const topSpacer = new St.Widget({height: 2, x_align: Clutter.ActorAlign.CENTER});
                const lbl = new St.Label({
                    text: SOUNDS[idx],
                    style_class: 'zenhush-pad-label',
                    x_align: Clutter.ActorAlign.CENTER,
                });
                const bar = new St.Widget({
                    style_class: 'zenhush-pad-bar',
                    width: 12,
                    height: 2,
                    opacity: 0,
                    x_align: Clutter.ActorAlign.CENTER,
                });
                inner.add_child(topSpacer);
                inner.add_child(lbl);
                inner.add_child(bar);

                const btn = new St.Button({
                    child: inner,
                    style_class: 'zenhush-pad',
                    can_focus: true,
                    accessible_name: SOUNDS[idx],
                    x_expand: true,
                });
                btn.connect('clicked', () => {
                    this._callCtrl('SelectSound', new GLib.Variant('(u)', [idx]));
                });
                this._bindPressScale(btn);
                this._soundBtns.push(btn);
                this._soundBars.push(bar);
                row.add_child(btn);
            }
            bank.add_child(row);
        }
        consoleBox.add_child(bank);

        this._bottomConsoleSep = new St.Widget({
            style_class: 'zenhush-console-divider',
            x_expand: true,
        });
        consoleBox.add_child(this._bottomConsoleSep);

        // 3c. Quiet centered Open Local File slot when no file loaded
        const openContent = new St.BoxLayout({
            style: 'spacing: 6px;',
            x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.CENTER,
        });
        openContent.add_child(new St.Icon({
            icon_name: 'folder-open-symbolic',
            icon_size: 13,
        }));
        openContent.add_child(new St.Label({
            text: 'Open local file…',
            y_align: Clutter.ActorAlign.CENTER,
        }));
        this._pickFileBtn = new St.Button({
            child: openContent,
            style_class: 'zenhush-open-slot',
            can_focus: true,
            accessible_name: 'Open local audio file',
            x_expand: true,
        });
        this._pickFileBtn.connect('clicked', () => {
            this.menu.close();
            this._callCtrl('PickFile', null);
        });
        consoleBox.add_child(this._pickFileBtn);

        root.add_child(consoleBox);

        // Hairline Divider
        root.add_child(new St.Widget({style_class: 'zenhush-hairline', x_expand: true}));

        // 4. 1-Click Sleep Timer Presets Row
        const timerRow = new St.BoxLayout({
            style_class: 'zenhush-timer-row',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        const timerContent = new St.BoxLayout({
            style: 'spacing: 6px;',
            y_align: Clutter.ActorAlign.CENTER,
        });
        timerContent.add_child(new St.Icon({
            icon_name: 'alarm-symbolic',
            icon_size: 13,
        }));
        this._timerLabel = new St.Label({
            text: 'Timer',
            y_align: Clutter.ActorAlign.CENTER,
        });
        timerContent.add_child(this._timerLabel);
        this._timerBtn = new St.Button({
            child: timerContent,
            style_class: 'zenhush-timer-readout',
            can_focus: true,
            accessible_name: 'Cycle sleep timer',
            x_expand: true,
            x_align: Clutter.ActorAlign.START,
        });
        this._timerBtn.connect('clicked', () => this._callCtrl('CycleTimer', null));

        const timerSeg = new St.BoxLayout({
            style_class: 'zenhush-timer-seg',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._timerPresetBtns = [];
        for (const [mins, label] of [[0, 'Off'], [25, '25m'], [45, '45m'], [60, '60m']]) {
            const btn = new St.Button({
                label,
                style_class: 'zenhush-timer-opt',
                can_focus: true,
                accessible_name: mins === 0 ? 'Turn sleep timer off' : `Set sleep timer to ${mins} minutes`,
            });
            btn.connect('clicked', () => {
                this._state.timer_minutes = mins;
                this._syncTimerPresets(mins, mins === 0 ? null : this._state.timer_remaining_secs);
                this._callCtrl('SetTimer', new GLib.Variant('(u)', [mins]));
            });
            this._bindPressScale(btn);
            this._timerPresetBtns.push({mins, btn});
            timerSeg.add_child(btn);
        }

        timerRow.add_child(this._timerBtn);
        timerRow.add_child(timerSeg);
        root.add_child(timerRow);

        // 6. Quiet Toggle Switch Footer
        const footer = new St.BoxLayout({
            style_class: 'zenhush-footer',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        const switchContent = new St.BoxLayout({
            style: 'spacing: 7px;',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._switchTrack = new St.Widget({
            style_class: 'zenhush-switch-track',
            width: 24,
            height: 14,
            layout_manager: new Clutter.FixedLayout(),
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._switchKnob = new St.Widget({
            style_class: 'zenhush-switch-knob',
            width: 10,
            height: 10,
        });
        this._switchKnob.set_position(2, 2);
        this._switchKnob.set_size(10, 10);
        this._switchTrack.add_child(this._switchKnob);
        switchContent.add_child(this._switchTrack);
        switchContent.add_child(new St.Label({
            text: 'Start at login',
            y_align: Clutter.ActorAlign.CENTER,
        }));

        this._autostartBtn = new St.Button({
            child: switchContent,
            style_class: 'zenhush-switch-btn',
            can_focus: true,
            accessible_role: Atk.Role.CHECK_BOX,
            accessible_name: 'Start at login',
            x_expand: true,
            x_align: Clutter.ActorAlign.START,
        });
        this._autostartBtn.connect('clicked', () => this._callCtrl('ToggleAutostart', null));

        const quitBtn = new St.Button({
            label: 'Quit',
            style_class: 'zenhush-quit-link',
            can_focus: true,
            accessible_name: 'Quit Zenhush',
            x_align: Clutter.ActorAlign.END,
        });
        quitBtn.connect('clicked', () => {
            this.menu.close();
            this.visible = false;
            this._callCtrl('Quit', null);
        });

        footer.add_child(this._autostartBtn);
        footer.add_child(quitBtn);
        root.add_child(footer);

        containerItem.add_child(root);
        this.menu.addMenuItem(containerItem);
    }

    _bindPressScale(actor) {
        actor.set_pivot_point(0.5, 0.5);
        const animateTo = (scale) => {
            if (!this._animationsOk) {
                actor.set_scale(scale, scale);
                return;
            }
            actor.ease({
                scale_x: scale,
                scale_y: scale,
                duration: 140,
                mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            });
        };
        actor.connect('button-press-event', () => {
            animateTo(0.96);
            return Clutter.EVENT_PROPAGATE;
        });
        actor.connect('button-release-event', () => {
            animateTo(1.0);
            return Clutter.EVENT_PROPAGATE;
        });
        actor.connect('leave-event', () => {
            animateTo(1.0);
            return Clutter.EVENT_PROPAGATE;
        });
    }

    _applyVolPointer(event) {
        const [ex] = event.get_coords();
        const [tx] = this._volHit.get_transformed_position();
        const w = Math.max(1, this._volHit.width);
        const pct = Math.round(Math.max(0, Math.min(1, (ex - tx) / w)) * 100);
        this._state.volume = pct;
        this._state.muted = false;
        this._updateVolumeBar(pct, false);
        this._callCtrl('SetVolumePct', new GLib.Variant('(y)', [pct]));
    }

    _drawVolumeFader(area) {
        const cr = area.get_context();
        const [w, h] = area.get_surface_size();
        if (w <= 0 || h <= 0) {
            cr.$dispose();
            return;
        }
        const r = Math.min(9, h * 0.5);
        const pct = this._state.volume ?? 70;
        const muted = Boolean(this._state.muted);
        const clamped = muted ? 0 : Math.max(0, Math.min(100, pct));
        const fillW = Math.round((w * clamped) / 100);

        // Rounded capsule clip path guarantees smooth 9px corners at any 0-100% value
        cr.newSubPath();
        cr.arc(w - r, r, r, -Math.PI * 0.5, 0);
        cr.arc(w - r, h - r, r, 0, Math.PI * 0.5);
        cr.arc(r, h - r, r, Math.PI * 0.5, Math.PI);
        cr.arc(r, r, r, Math.PI, Math.PI * 1.5);
        cr.closePath();
        cr.clipPreserve();

        // Carved vertical trough shading (#1B1815 top -> #24201C bottom)
        const trough = new Cairo.LinearGradient(0, 0, 0, h);
        trough.addColorStopRGBA(0, 0.106, 0.094, 0.082, 1.0);
        trough.addColorStopRGBA(1, 0.141, 0.125, 0.110, 1.0);
        cr.setSource(trough);
        cr.fill();

        if (fillW > 0) {
            if (muted) {
                cr.setSourceRGBA(0.69, 0.655, 0.604, 0.28);
            } else {
                const grad = new Cairo.LinearGradient(0, 0, Math.max(w, 1), 0);
                grad.addColorStopRGBA(0, 0.612, 0.380, 0.169, 1.0); // #9C612B (WCAG AA under mute icon)
                grad.addColorStopRGBA(1, 0.855, 0.569, 0.294, 1.0); // #DA914B
                cr.setSource(grad);
            }
            cr.rectangle(0, 0, fillW, h);
            cr.fill();

            if (!muted) {
                // Top specular highlight rim inside lit copper fill
                cr.setSourceRGBA(1.0, 0.957, 0.902, 0.20);
                cr.rectangle(0, 0, fillW, 1.2);
                cr.fill();
            }
        }

        // Subtle inner top recess shadow over capsule
        cr.setSourceRGBA(0, 0, 0, 0.26);
        cr.rectangle(0, 0, w, 1.0);
        cr.fill();

        if (!muted && clamped > 2 && w > 12) {
            const capW = this._draggingVol ? 3.0 : 2.5;
            const capX = Math.max(2, Math.min(w - capW - 2, fillW - capW - 2));
            const capY = Math.round((h - 16) * 0.5);
            const capH = 16;
            const crR = capW * 0.5;
            cr.newSubPath();
            cr.arc(capX + capW - crR, capY + crR, crR, -Math.PI * 0.5, 0);
            cr.arc(capX + capW - crR, capY + capH - crR, crR, 0, Math.PI * 0.5);
            cr.arc(capX + crR, capY + capH - crR, crR, Math.PI * 0.5, Math.PI);
            cr.arc(capX + crR, capY + crR, crR, Math.PI, Math.PI * 1.5);
            cr.closePath();
            cr.setSourceRGBA(1.0, 0.957, 0.902, 1.0); // #FFF4E6
            cr.fill();
        }

        cr.$dispose();
    }

    _updateVolumeBar(pct, muted) {
        const clamped = muted ? 0 : Math.max(0, Math.min(100, pct));
        this._volCanvas.queue_repaint();

        this._muteIcon.icon_name = (muted || clamped === 0)
            ? 'audio-volume-muted-symbolic'
            : 'audio-volume-high-symbolic';
        this._muteBtn.accessible_name = muted ? 'Unmute Zenhush app mix' : 'Mute Zenhush app mix';
        this._muteBtn.style_class = muted ? 'zenhush-fader-mute muted' : 'zenhush-fader-mute';

        this._volPctLabel.text = muted ? 'Mute' : `${pct}%`;
        this._volPctLabel.style_class = muted ? 'zenhush-vol-pct muted' : 'zenhush-vol-pct';
    }

    _syncTimerPresets(mins, remSecs) {
        if (remSecs && remSecs > 0) {
            this._timerLabel.text = fmtTime(remSecs);
            this._timerBtn.style_class = 'zenhush-timer-readout active';
        } else if (mins > 0) {
            this._timerLabel.text = `${mins}m`;
            this._timerBtn.style_class = 'zenhush-timer-readout active';
        } else {
            this._timerLabel.text = 'Timer';
            this._timerBtn.style_class = 'zenhush-timer-readout';
        }
        for (const item of this._timerPresetBtns) {
            item.btn.style_class = item.mins === mins ? 'zenhush-timer-opt active' : 'zenhush-timer-opt';
        }
    }

    applyState(st) {
        this._state = st;
        this.visible = true;

        // Top bar pill
        this._pill.style_class = st.playing ? 'zenhush-panel-pill playing' : 'zenhush-panel-pill';
        this._dot.visible = false;
        if (st.playing) {
            const rem = st.timer_remaining_secs;
            const titleShort = trunc(st.title, 15);
            this._panelLabel.text = rem && rem > 0 ? `${titleShort} · ${fmtTime(rem)}` : titleShort;
        } else {
            this._panelLabel.text = 'Zenhush';
        }

        // Hero (clean title + subtitle + CTA, zero eyebrow)
        this._titleLabel.text = trunc(st.title, 23);
        this._titleLabel.has_tooltip = st.title && st.title.length > 23;
        this._titleLabel.tooltip_text = st.title || '';
        if (st.audio_error) {
            this._subtitleLabel.text = trunc(st.audio_error, 32);
            this._subtitleLabel.style_class = 'zenhush-subtitle error';
        } else if (st.is_file && st.locked_default) {
            this._subtitleLabel.text = 'Locked default · Seamless loop';
            this._subtitleLabel.style_class = 'zenhush-subtitle';
        } else {
            this._subtitleLabel.text = st.subtitle;
            this._subtitleLabel.style_class = 'zenhush-subtitle';
        }
        this._playIcon.icon_name = st.playing
            ? 'media-playback-pause-symbolic'
            : 'media-playback-start-symbolic';
        this._playIcon.translation_x = st.playing ? 0 : 1.5;
        this._playBtn.style_class = st.playing ? 'zenhush-play-btn playing' : 'zenhush-play-btn';
        this._playBtn.accessible_name = st.playing ? 'Pause focus audio' : 'Play focus audio';

        // Volume
        this._updateVolumeBar(st.volume, st.muted);

        // Unified Source Console (top local track slot OR bottom open slot + 2x4 bank)
        const hasFile = Boolean(st.has_file);
        this._fileRow.visible = hasFile;
        this._topConsoleSep.visible = hasFile;
        this._bottomConsoleSep.visible = !hasFile;
        this._pickFileBtn.visible = !hasFile;

        if (hasFile) {
            this._fileRow.style_class = st.is_file
                ? 'zenhush-local-slot active'
                : 'zenhush-local-slot';
            const fullName = st.file_title || 'Local track';
            this._trackNameLabel.text = trunc(fullName, 17);
            this._fileSelectBtn.has_tooltip = true;
            this._fileSelectBtn.tooltip_text = `Play ${fullName}`;
            this._lockIcon.icon_name = st.locked_default
                ? 'changes-prevent-symbolic'
                : 'changes-allow-symbolic';
            this._lockLabel.text = st.locked_default ? 'Default' : 'Set default';
            this._lockBtn.style_class = st.locked_default
                ? 'zenhush-inline-action locked'
                : 'zenhush-inline-action';
            this._lockBtn.has_tooltip = true;
            this._lockBtn.tooltip_text = st.locked_default
                ? 'Locked as startup default — click to unlock'
                : 'Lock as startup default even after playing built-in sounds';
        }

        for (let i = 0; i < this._soundBtns.length; i++) {
            const active = !st.is_file && st.sound_idx === i;
            this._soundBtns[i].style_class = active ? 'zenhush-pad active' : 'zenhush-pad';
            this._soundBars[i].opacity = active ? 255 : 0;
        }

        // 1-Click Sleep Timer Presets Row
        this._syncTimerPresets(st.timer_minutes || 0, st.timer_remaining_secs);

        // Toggle Switch Footer (150ms smooth knob ease gated on enable_animations)
        this._autostartBtn.style_class = st.autostart
            ? 'zenhush-switch-btn on'
            : 'zenhush-switch-btn';
        const knobX = st.autostart ? 12 : 2;
        if (this._animationsOk) {
            this._switchKnob.ease({
                x: knobX,
                duration: 150,
                mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            });
        } else {
            this._switchKnob.set_position(knobX, 2);
        }
        this._switchKnob.set_size(10, 10);
        this._autostartBtn.accessible_name = st.autostart
            ? 'Start at login, enabled'
            : 'Start at login, disabled';
    }

    _callPlayer(method) {
        Gio.DBus.session.call(
            BUS_NAME, OBJ_PATH, PLAYER_IFACE, method,
            null, null, Gio.DBusCallFlags.NONE, -1, null, null
        );
    }

    _callCtrl(method, params) {
        Gio.DBus.session.call(
            BUS_NAME, OBJ_PATH, CTRL_IFACE, method,
            params, null, Gio.DBusCallFlags.NONE, -1, null, null
        );
    }
});

export default class ZenhushTopBarExtension extends Extension {
    enable() {
        this._indicator = new ZenhushIndicator(this.path);
        Main.panel.addToStatusArea(this.uuid, this._indicator, 0, 'right');

        this._propSub = Gio.DBus.session.signal_subscribe(
            BUS_NAME,
            PROPS_IFACE,
            'PropertiesChanged',
            OBJ_PATH,
            null,
            Gio.DBusSignalFlags.NONE,
            () => this._refresh()
        );
        this._toggleSub = Gio.DBus.session.signal_subscribe(
            BUS_NAME,
            CTRL_IFACE,
            'TogglePopover',
            OBJ_PATH,
            null,
            Gio.DBusSignalFlags.NONE,
            () => {
                if (this._indicator) {
                    this._indicator.visible = true;
                    this._indicator.menu.toggle();
                }
            }
        );
        this._ownerSub = Gio.DBus.session.signal_subscribe(
            'org.freedesktop.DBus',
            'org.freedesktop.DBus',
            'NameOwnerChanged',
            '/org/freedesktop/DBus',
            BUS_NAME,
            Gio.DBusSignalFlags.NONE,
            () => this._refresh()
        );

        this._menuOpenSub = this._indicator.menu.connect('open-state-changed', (_m, open) => {
            if (open) this._refresh();
        });

        this._refresh();
    }

    _refresh() {
        Gio.DBus.session.call(
            BUS_NAME,
            OBJ_PATH,
            PROPS_IFACE,
            'Get',
            new GLib.Variant('(ss)', [CTRL_IFACE, 'StateJson']),
            null,
            Gio.DBusCallFlags.NONE,
            -1,
            null,
            (conn, res) => {
                if (!this._indicator) return;
                try {
                    const [variant] = conn.call_finish(res).deep_unpack();
                    const jsonStr = variant.deep_unpack();
                    const st = JSON.parse(jsonStr);
                    this._indicator.applyState(st);
                } catch (_e) {
                    this._indicator.visible = false;
                }
            }
        );
    }

    disable() {
        if (this._propSub) Gio.DBus.session.signal_unsubscribe(this._propSub);
        if (this._toggleSub) Gio.DBus.session.signal_unsubscribe(this._toggleSub);
        if (this._ownerSub) Gio.DBus.session.signal_unsubscribe(this._ownerSub);
        if (this._indicator) {
            if (this._menuOpenSub) this._indicator.menu.disconnect(this._menuOpenSub);
            this._indicator.destroy();
            this._indicator = null;
        }
    }
}
"#;

    fn ext_dir() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join("gnome-shell").join("extensions").join(UUID))
    }

    pub fn is_installed() -> bool {
        ext_dir()
            .map(|d| d.join("extension.js").exists())
            .unwrap_or(false)
    }

    fn installed_version() -> u32 {
        let Some(dir) = ext_dir() else {
            return 0;
        };
        let Ok(text) = fs::read_to_string(dir.join("metadata.json")) else {
            return 0;
        };
        serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.get("version")?.as_u64())
            .map(|n| n as u32)
            .unwrap_or(0)
    }

    async fn gnome_shell_running(conn: &Connection) -> bool {
        // GNOME Shell always owns org.gnome.Shell when running, whereas
        // org.gnome.Shell.Extensions is D-Bus-activated on demand on Ubuntu/GNOME 45+.
        let Ok(msg) = conn
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "NameHasOwner",
                &("org.gnome.Shell",),
            )
            .await
        else {
            return false;
        };
        msg.body().deserialize::<bool>().unwrap_or(false)
    }

    fn running_extension_info() -> Option<HashMap<String, OwnedVariant>> {
        dbus_block_on(async {
            let conn = Connection::session().await.ok()?;
            if !gnome_shell_running(&conn).await {
                return None;
            }
            let msg = conn
                .call_method(
                    Some("org.gnome.Shell.Extensions"),
                    "/org/gnome/Shell/Extensions",
                    Some("org.gnome.Shell.Extensions"),
                    "GetExtensionInfo",
                    &(UUID,),
                )
                .await
                .ok()?;
            msg.body()
                .deserialize::<HashMap<String, OwnedVariant>>()
                .ok()
        })
        .flatten()
    }

    fn info_u32(info: &HashMap<String, OwnedVariant>, key: &str) -> Option<u32> {
        let val = info.get(key)?;
        if let Ok(n) = f64::try_from(val.clone()) {
            return Some(n.round() as u32);
        }
        i32::try_from(val.clone()).ok().map(|n| n.max(0) as u32)
    }

    pub fn is_active() -> bool {
        let Some(info) = running_extension_info() else {
            return false;
        };
        info_u32(&info, "state") == Some(1)
    }

    pub fn ensure_installed_and_enabled() {
        let needs_write = !is_installed() || installed_version() < EXT_VERSION;
        if needs_write {
            let _ = install_gnome_pill();
        } else if !is_active() {
            let _ = enable_extension_dbus();
        }
    }

    fn ensure_gsettings_enabled() {
        let Ok(out) = Command::new("gsettings")
            .args(["get", "org.gnome.shell", "enabled-extensions"])
            .output()
        else {
            return;
        };
        let raw = String::from_utf8_lossy(&out.stdout);
        let mut items: Vec<String> = raw
            .split('\'')
            .enumerate()
            .filter_map(|(i, s)| {
                if i % 2 == 1 {
                    Some(s.to_string())
                } else {
                    None
                }
            })
            .collect();
        if !items.iter().any(|x| x == UUID) {
            items.push(UUID.to_string());
            let literal = format!(
                "[{}]",
                items
                    .iter()
                    .map(|x| format!("'{}'", x))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let _ = Command::new("gsettings")
                .args(["set", "org.gnome.shell", "enabled-extensions", &literal])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }

    fn enable_extension_dbus() -> bool {
        ensure_gsettings_enabled();
        let outcome = dbus_block_on(async {
            let conn = Connection::session().await.ok()?;
            if !gnome_shell_running(&conn).await {
                // Avoid auto-activating org.gnome.Shell.Extensions (gjs/portals)
                // when GNOME Shell isn't running; gsettings already registered it.
                return Some((false, false));
            }
            let reply = conn
                .call_method(
                    Some("org.gnome.Shell.Extensions"),
                    "/org/gnome/Shell/Extensions",
                    Some("org.gnome.Shell.Extensions"),
                    "EnableExtension",
                    &(UUID,),
                )
                .await
                .ok()?;
            let ok = reply.body().deserialize::<bool>().unwrap_or(false);
            Some((true, ok))
        })
        .flatten();
        match outcome {
            Some((_, true)) => true,
            Some((false, false)) => false,
            _ => Command::new("gnome-extensions")
                .args(["enable", UUID])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false),
        }
    }

    pub fn install_gnome_pill() -> Result<String, String> {
        let dir = ext_dir().ok_or("No local data dir")?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        fs::write(dir.join("metadata.json"), METADATA_JSON).map_err(|e| e.to_string())?;
        fs::write(dir.join("stylesheet.css"), STYLESHEET_CSS).map_err(|e| e.to_string())?;
        fs::write(dir.join("extension.js"), EXTENSION_JS).map_err(|e| e.to_string())?;
        fs::write(dir.join("zenhush-symbolic.svg"), SYMBOLIC_SVG).map_err(|e| e.to_string())?;

        let enabled = enable_extension_dbus();
        let info = running_extension_info();
        let active = info
            .as_ref()
            .and_then(|i| info_u32(i, "state"))
            .is_some_and(|s| s == 1);
        let live_ver = info.as_ref().and_then(|i| info_u32(i, "version"));
        if enabled && active && live_ver == Some(EXT_VERSION) {
            Ok("GNOME Top-Bar Popover active right in your top bar!".to_string())
        } else if let Some(v) = live_ver.filter(|v| *v != EXT_VERSION) {
            Ok(format!(
                "Installed GNOME Top-Bar Popover v{EXT_VERSION} (v{v} still cached in GNOME Shell — log out & back in once to load v{EXT_VERSION})"
            ))
        } else {
            Ok("Installed GNOME Top-Bar Popover (log out & back in once to activate)".to_string())
        }
    }

    pub fn uninstall_gnome_pill() -> Result<String, String> {
        let _ = Command::new("gnome-extensions")
            .args(["disable", UUID])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Ok(out) = Command::new("gsettings")
            .args(["get", "org.gnome.shell", "enabled-extensions"])
            .output()
        {
            let raw = String::from_utf8_lossy(&out.stdout);
            let filtered: Vec<String> = raw
                .split('\'')
                .enumerate()
                .filter_map(|(i, s)| {
                    if i % 2 == 1 {
                        Some(s.to_string())
                    } else {
                        None
                    }
                })
                .filter(|x| x != UUID)
                .collect();
            let literal = format!(
                "[{}]",
                filtered
                    .iter()
                    .map(|x| format!("'{}'", x))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let _ = Command::new("gsettings")
                .args(["set", "org.gnome.shell", "enabled-extensions", &literal])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if let Some(dir) = ext_dir()
            && dir.exists()
        {
            fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        }
        Ok("Removed GNOME Top-Bar Popover extension".to_string())
    }
}

#[cfg(not(target_os = "linux"))]
mod fallback {
    pub fn is_installed() -> bool {
        false
    }
    pub fn is_active() -> bool {
        false
    }
    pub fn ensure_installed_and_enabled() {}
    pub fn install_gnome_pill() -> Result<String, String> {
        Err("GNOME Top-Bar Popover is Linux GNOME-only".into())
    }
    pub fn uninstall_gnome_pill() -> Result<String, String> {
        Err("GNOME Top-Bar Popover is Linux GNOME-only".into())
    }
}

#[cfg(not(target_os = "linux"))]
pub use fallback::{
    ensure_installed_and_enabled, install_gnome_pill, is_active, is_installed, uninstall_gnome_pill,
};
#[cfg(target_os = "linux")]
pub use linux::{
    ensure_installed_and_enabled, install_gnome_pill, is_active, is_installed, uninstall_gnome_pill,
};
