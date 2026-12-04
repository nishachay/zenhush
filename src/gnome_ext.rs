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

    use zbus::zvariant::OwnedValue;

    const UUID: &str = "zenhush@zenhush.app";
    const EXT_VERSION: u32 = 9;

    const METADATA_JSON: &str = r#"{
  "uuid": "zenhush@zenhush.app",
  "name": "Zenhush",
  "description": "Minimal focus audio player directly in your GNOME top bar.",
  "shell-version": ["45", "46", "47", "48", "49", "50", "51"],
  "version": 9
}
"#;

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

/* Single outer popover silhouette (high specificity beats Yaru/Adwaita .popup-menu-content box) */
.zenhush-menu-shell {
  -arrow-background-color: #171412;
  -arrow-border-color: rgba(255, 244, 230, 0.11);
  -arrow-border-width: 1px;
  -arrow-border-radius: 16px;
}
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
  border: none;
}
.zenhush-menu-root.no-motion * {
  transition-duration: 0ms;
}

/* 1. Open Hero Header (zero card border) */
.zenhush-hero {
  padding: 2px;
  spacing: 12px;
}
.zenhush-hero-text {
  spacing: 3px;
}
.zenhush-eyebrow-row {
  spacing: 7px;
}
.zenhush-eyebrow-dot {
  width: 6px;
  height: 6px;
  border-radius: 99px;
  background-color: #6B6257;
}
.zenhush-eyebrow-dot.playing {
  background-color: #D7904B;
}
.zenhush-eyebrow {
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.08em;
  color: #9A9084;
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

/* Sole solid-filled primary CTA */
.zenhush-play-btn {
  width: 44px;
  height: 44px;
  border-radius: 99px;
  background-color: #C8823E;
  background-gradient-direction: vertical;
  background-gradient-start: #DC9752;
  background-gradient-end: #C47D39;
  color: #16110C;
  border: 1px solid rgba(255, 240, 220, 0.30);
  transition-duration: 120ms;
}
.zenhush-play-btn:hover {
  background-gradient-start: #E4A15D;
  background-gradient-end: #CD8642;
}
.zenhush-play-btn:active {
  background-gradient-start: #BA7533;
  background-gradient-end: #A96728;
}
.zenhush-play-btn:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}

/* 2. Unified 2x4 Soundscape Bank (zero individual boxes) */
.zenhush-bank {
  background-color: #211D19;
  border-radius: 12px;
  padding: 5px;
  spacing: 3px;
}
.zenhush-pad {
  min-height: 32px;
  height: 32px;
  padding: 0 4px;
  border-radius: 8px;
  border: none;
  background-color: transparent;
  color: #ABA195;
  font-size: 12px;
  font-weight: 500;
  transition-duration: 120ms;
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
  color: #F6D5AC;
  font-weight: 700;
}
.zenhush-pad.active:hover {
  background-color: #3C2D1F;
  color: #F6D5AC;
}
.zenhush-pad-label {
  font-size: 12px;
}
.zenhush-pad-bar {
  width: 12px;
  height: 2px;
  border-radius: 99px;
  background-color: #D7904B;
}

/* 3. Control-Center Mix Fader (28px height baked into CSS so track never collapses) */
.zenhush-mix-block {
  spacing: 7px;
}
.zenhush-mix-header {
  padding: 0 2px;
}
.zenhush-mix-title {
  font-size: 11px;
  font-weight: 600;
  color: #B4AAA0;
}
.zenhush-mix-hint {
  font-size: 10.5px;
  font-weight: 500;
  color: #7D7469;
}
.zenhush-mix-row {
  spacing: 10px;
}
.zenhush-fader-pill {
  height: 28px;
  min-height: 28px;
  min-width: 180px;
  border-radius: 9px;
  background-color: #231F1B;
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
}
.zenhush-fader-mute:hover {
  background-color: rgba(255, 244, 230, 0.12);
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

/* Hairline divider + borderless inline utility row */
.zenhush-hairline {
  height: 1px;
  min-height: 1px;
  background-color: rgba(255, 244, 230, 0.065);
}
.zenhush-util-row {
  padding: 2px 0;
}
.zenhush-util-btn {
  padding: 5px 8px;
  border-radius: 7px;
  font-size: 12px;
  font-weight: 600;
  font-feature-settings: "tnum";
  color: #CFC6BA;
  background-color: transparent;
  border: none;
  transition-duration: 120ms;
}
.zenhush-util-btn:hover {
  background-color: rgba(255, 244, 230, 0.06);
  color: #F5EFE6;
}
.zenhush-util-btn:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-util-btn.active {
  color: #F6D5AC;
  background-color: rgba(200, 130, 62, 0.14);
}
.zenhush-util-btn.subtle {
  color: #B4AAA0;
}

/* Streamlined Local Track Strip (borderless, no nested boxes) */
.zenhush-track-strip {
  spacing: 8px;
  padding: 7px 10px;
  border-radius: 10px;
  background-color: #1F1B18;
  border: none;
  transition-duration: 120ms;
}
.zenhush-track-strip.active {
  background-color: rgba(200, 130, 62, 0.09);
}
.zenhush-track-select {
  padding: 2px 4px 2px 0;
  border-radius: 6px;
  font-size: 12px;
  font-weight: 600;
  color: #F2EAE0;
  background-color: transparent;
}
.zenhush-track-select:hover {
  color: #F6D5AC;
}
.zenhush-track-select:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-track-note {
  color: #D7904B;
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
  background-color: rgba(255, 244, 230, 0.07);
  color: #F5EFE6;
}
.zenhush-inline-action:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
}
.zenhush-inline-action.locked {
  color: #E5A96E;
}
.zenhush-inline-x {
  width: 22px;
  height: 22px;
  border-radius: 6px;
  color: #8E8478;
  background-color: transparent;
}
.zenhush-inline-x:hover {
  background-color: rgba(255, 244, 230, 0.09);
  color: #F5EFE6;
}
.zenhush-inline-x:focus {
  box-shadow: 0 0 0 2px #F5EFE6;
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

        const animationsOk = St.Settings.get().enable_animations;
        this._root = new St.BoxLayout({
            vertical: true,
            style_class: animationsOk ? 'zenhush-menu-root' : 'zenhush-menu-root no-motion',
        });
        const root = this._root;

        // 1. Open Hero Header (no card border)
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
        const eyebrowRow = new St.BoxLayout({
            style_class: 'zenhush-eyebrow-row',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._eyebrowDot = new St.Widget({
            style_class: 'zenhush-eyebrow-dot',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._eyebrowLabel = new St.Label({
            text: 'READY',
            style_class: 'zenhush-eyebrow',
            y_align: Clutter.ActorAlign.CENTER,
        });
        eyebrowRow.add_child(this._eyebrowDot);
        eyebrowRow.add_child(this._eyebrowLabel);

        this._titleLabel = new St.Label({text: 'Brown Noise', style_class: 'zenhush-title'});
        this._subtitleLabel = new St.Label({text: 'Deep and warm', style_class: 'zenhush-subtitle'});
        heroText.add_child(eyebrowRow);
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

        hero.add_child(heroText);
        hero.add_child(this._playBtn);
        root.add_child(hero);

        // 2. Unified 2x4 Recessed Soundscape Bank (zero individual boxes)
        const bank = new St.BoxLayout({
            vertical: true,
            style_class: 'zenhush-bank',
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
                // Equal top & bottom slots keep text baseline 100% identical whether active or idle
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
                this._soundBtns.push(btn);
                this._soundBars.push(bar);
                row.add_child(btn);
            }
            bank.add_child(row);
        }
        root.add_child(bank);

        // 3. Control-Center Capsule Mix Fader (28px height baked into CSS + clip_to_allocation)
        const mixBlock = new St.BoxLayout({
            vertical: true,
            style_class: 'zenhush-mix-block',
            x_expand: true,
        });
        const mixHeader = new St.BoxLayout({
            style_class: 'zenhush-mix-header',
            x_expand: true,
        });
        mixHeader.add_child(new St.Label({
            text: 'App Mix Volume',
            style_class: 'zenhush-mix-title',
            x_expand: true,
            x_align: Clutter.ActorAlign.START,
        }));
        mixHeader.add_child(new St.Label({
            text: 'Independent of system',
            style_class: 'zenhush-mix-hint',
            x_align: Clutter.ActorAlign.END,
        }));
        mixBlock.add_child(mixHeader);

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
        mixBlock.add_child(mixRow);
        root.add_child(mixBlock);

        // Hairline Divider
        root.add_child(new St.Widget({style_class: 'zenhush-hairline', x_expand: true}));

        // 4. Open Inline Utility Row (Timer + Open file…)
        const utilRow = new St.BoxLayout({
            style_class: 'zenhush-util-row',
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
            text: 'Timer · Off',
            y_align: Clutter.ActorAlign.CENTER,
        });
        timerContent.add_child(this._timerLabel);
        this._timerBtn = new St.Button({
            child: timerContent,
            style_class: 'zenhush-util-btn',
            can_focus: true,
            accessible_name: 'Cycle sleep timer',
            x_align: Clutter.ActorAlign.START,
        });
        this._timerBtn.connect('clicked', () => this._callCtrl('CycleTimer', null));

        const pickContent = new St.BoxLayout({
            style: 'spacing: 6px;',
            y_align: Clutter.ActorAlign.CENTER,
        });
        pickContent.add_child(new St.Icon({
            icon_name: 'folder-open-symbolic',
            icon_size: 13,
        }));
        this._pickFileLabel = new St.Label({
            text: 'Open file…',
            y_align: Clutter.ActorAlign.CENTER,
        });
        pickContent.add_child(this._pickFileLabel);
        this._pickFileBtn = new St.Button({
            child: pickContent,
            style_class: 'zenhush-util-btn subtle',
            can_focus: true,
            accessible_name: 'Open local audio file',
            x_expand: true,
            x_align: Clutter.ActorAlign.END,
        });
        this._pickFileBtn.connect('clicked', () => {
            this.menu.close();
            this._callCtrl('PickFile', null);
        });

        utilRow.add_child(this._timerBtn);
        utilRow.add_child(this._pickFileBtn);
        root.add_child(utilRow);

        // 5. Streamlined Local Track Strip (borderless, no nested boxes)
        this._fileRow = new St.BoxLayout({
            style_class: 'zenhush-track-strip',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        const trackContent = new St.BoxLayout({
            style: 'spacing: 7px;',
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

        const clearIcon = new St.Icon({icon_name: 'window-close-symbolic', icon_size: 12});
        this._clearFileBtn = new St.Button({
            style_class: 'zenhush-inline-x',
            child: clearIcon,
            can_focus: true,
            accessible_name: 'Remove local track',
        });
        this._clearFileBtn.connect('clicked', () => this._callCtrl('RemoveFile', null));

        this._fileRow.add_child(this._fileSelectBtn);
        this._fileRow.add_child(this._lockBtn);
        this._fileRow.add_child(this._clearFileBtn);
        root.add_child(this._fileRow);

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

        // Recessed track fill (#231F1B)
        cr.setSourceRGBA(0.137, 0.122, 0.106, 1.0);
        cr.fill();

        if (fillW > 0) {
            if (muted) {
                cr.setSourceRGBA(0.69, 0.655, 0.604, 0.28);
            } else {
                const grad = new Cairo.LinearGradient(0, 0, Math.max(w, 1), 0);
                grad.addColorStopRGBA(0, 0.612, 0.380, 0.169, 1.0); // #9C612B
                grad.addColorStopRGBA(1, 0.800, 0.518, 0.251, 1.0); // #CC8440
                cr.setSource(grad);
            }
            cr.rectangle(0, 0, fillW, h);
            cr.fill();
        }

        if (!muted && clamped > 2 && w > 12) {
            const capX = Math.max(2, Math.min(w - 4.5, fillW - 4.5));
            const capY = Math.round((h - 16) * 0.5);
            const capH = 16;
            const capW = 2.5;
            const crR = 1.25;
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

    applyState(st) {
        this._state = st;
        this.visible = true;

        // Top bar pill
        this._pill.style_class = st.playing ? 'zenhush-panel-pill playing' : 'zenhush-panel-pill';
        this._dot.visible = Boolean(st.playing);
        if (st.playing) {
            const rem = st.timer_remaining_secs;
            const titleShort = trunc(st.title, 15);
            this._panelLabel.text = rem && rem > 0 ? `${titleShort} · ${fmtTime(rem)}` : titleShort;
        } else {
            this._panelLabel.text = 'Zenhush';
        }

        // Hero (up to 23 chars with true ellipsis, no card box)
        this._eyebrowDot.style_class = st.playing
            ? 'zenhush-eyebrow-dot playing'
            : 'zenhush-eyebrow-dot';
        this._eyebrowLabel.text = st.playing
            ? 'PLAYING'
            : (st.has_played ? 'PAUSED' : 'READY');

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
        this._playBtn.accessible_name = st.playing ? 'Pause focus audio' : 'Play focus audio';

        // Unified 2x4 Soundscape Bank (aligned baseline with 12x2 copper dash)
        for (let i = 0; i < this._soundBtns.length; i++) {
            const active = !st.is_file && st.sound_idx === i;
            this._soundBtns[i].style_class = active ? 'zenhush-pad active' : 'zenhush-pad';
            this._soundBars[i].opacity = active ? 255 : 0;
        }

        // Volume
        this._updateVolumeBar(st.volume, st.muted);

        // Timer button
        if (st.timer_remaining_secs && st.timer_remaining_secs > 0) {
            this._timerLabel.text = `Timer · ${fmtTime(st.timer_remaining_secs)}`;
            this._timerBtn.style_class = 'zenhush-util-btn active';
        } else if (st.timer_minutes > 0) {
            this._timerLabel.text = `Timer · ${st.timer_minutes}m`;
            this._timerBtn.style_class = 'zenhush-util-btn active';
        } else {
            this._timerLabel.text = 'Timer · Off';
            this._timerBtn.style_class = 'zenhush-util-btn';
        }

        // File row (borderless track strip when loaded)
        this._pickFileLabel.text = 'Open file…';
        this._fileRow.visible = Boolean(st.has_file);
        this._clearFileBtn.visible = Boolean(st.has_file);
        if (st.has_file) {
            this._fileRow.style_class = st.is_file
                ? 'zenhush-track-strip active'
                : 'zenhush-track-strip';
            const fullName = st.file_title || 'Local track';
            this._trackNameLabel.text = trunc(fullName, 20);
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

        // Toggle Switch Footer
        this._autostartBtn.style_class = st.autostart
            ? 'zenhush-switch-btn on'
            : 'zenhush-switch-btn';
        this._switchKnob.set_position(st.autostart ? 12 : 2, 2);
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

    pub fn is_active() -> bool {
        let Ok(conn) = zbus::blocking::Connection::session() else {
            return false;
        };
        let Ok(msg) = conn.call_method(
            Some("org.gnome.Shell.Extensions"),
            "/org/gnome/Shell/Extensions",
            Some("org.gnome.Shell.Extensions"),
            "GetExtensionInfo",
            &(UUID,),
        ) else {
            return false;
        };
        let Ok(info) = msg.body().deserialize::<HashMap<String, OwnedValue>>() else {
            return false;
        };
        if let Some(state_val) = info.get("state") {
            if let Ok(state) = f64::try_from(state_val.clone()) {
                return (state - 1.0).abs() < 0.01;
            }
            if let Ok(state) = i32::try_from(state_val.clone()) {
                return state == 1;
            }
        }
        false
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
        if let Ok(conn) = zbus::blocking::Connection::session() {
            let _ = conn.call_method(
                Some("org.gnome.Shell.Extensions"),
                "/org/gnome/Shell/Extensions",
                Some("org.gnome.Shell.Extensions"),
                "ReloadExtension",
                &(UUID,),
            );
            if let Ok(reply) = conn.call_method(
                Some("org.gnome.Shell.Extensions"),
                "/org/gnome/Shell/Extensions",
                Some("org.gnome.Shell.Extensions"),
                "EnableExtension",
                &(UUID,),
            ) {
                if let Ok(ok) = reply.body().deserialize::<bool>() {
                    if ok {
                        return true;
                    }
                }
            }
        }
        Command::new("gnome-extensions")
            .args(["enable", UUID])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub fn install_gnome_pill() -> Result<String, String> {
        let dir = ext_dir().ok_or("No local data dir")?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        fs::write(dir.join("metadata.json"), METADATA_JSON).map_err(|e| e.to_string())?;
        fs::write(dir.join("stylesheet.css"), STYLESHEET_CSS).map_err(|e| e.to_string())?;
        fs::write(dir.join("extension.js"), EXTENSION_JS).map_err(|e| e.to_string())?;
        fs::write(dir.join("zenhush-symbolic.svg"), SYMBOLIC_SVG).map_err(|e| e.to_string())?;

        let enabled = enable_extension_dbus();
        if enabled && is_active() {
            Ok("GNOME Top-Bar Popover active right in your top bar!".to_string())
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
        if let Some(dir) = ext_dir() {
            if dir.exists() {
                fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
            }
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
