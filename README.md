# Zenhush

Focus audio machine in Rust that lives inside your top bar.

![Zenhush](docs/preview.png)

## Highlights

- **GNOME Top-Bar Popover + Cross-Platform Fallback Card** — Native GNOME 45–51 Shell extension (`zenhush@zenhush.app`, over D-Bus `org.zenhush.Control`), with middle-click Play/Pause on the panel pill. Falls back cleanly to a `330 px` pure-vector `egui` card on macOS, Windows, and non-GNOME Linux desktops.
- **8 Procedural Stereo Soundscapes** — `Brown`, `Pink`, `White`, `Rain`, `Ocean`, `Fire`, `Forest`, and `Focus`, synthesized in real time at your output device's sample rate (`22.05–192 kHz`) with zero network calls and click-free fades.
- **Streaming Local Audio Loop & Default Lock** — Plays `.wav`, `.mp3`, `.flac`, `.ogg`, and `.m4a` via `symphonia` through a `~192 KB` lock-free `rtrb` ring buffer (11-hour tracks stay around ~12 MB RSS), with optional 250 ms loop crossfade and one-click startup default lock.
- **Low Footprint & Zero Idle Wakeups** — Background daemon sits at ~10–12 MB RSS and blocks on an OS condvar when paused (`cpal` stream suspended, ~0% CPU). Single stripped binary (~8.9 MB).
- **1-Click Sleep Timer & Media Keys** — Instant `Off · 25m · 45m · 60m` presets (with 3-second fade-out) plus hardware media keys and MPRIS2 (`playerctl`, GNOME Quick Settings).

## Install

### Debian / Ubuntu (`.deb`)

Download `zenhush_*_amd64.deb` and `SHA256SUMS.txt` from [Releases](https://github.com/nishachay/zenhush/releases/latest):

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
sudo apt install ./zenhush_*_amd64.deb
```

On GNOME Wayland, log out and back in once after installing so GNOME Shell loads the updated top-bar extension (`v10`).

### Standalone Linux Binary

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
chmod +x zenhush-linux-x86_64
./zenhush-linux-x86_64 --install
```

Installs to `~/.local/bin/zenhush`, writes the `.desktop` entry, and refreshes the XDG icon cache. Run `zenhush --uninstall` to remove everything.

### Build from Source

Requires Rust `1.85+` (`edition = "2024"`) and Linux audio/XKB development headers (`libasound2-dev libxkbcommon-x11-0` on Debian/Ubuntu):

```sh
git clone https://github.com/nishachay/zenhush.git
cd zenhush
cargo test --locked
cargo build --release --locked
./target/release/zenhush --install
```

## CLI

```sh
zenhush --background           # Start silently in the top bar / tray (~10 MB RAM)
zenhush --toggle               # Toggle top-bar popover or card
zenhush --show                 # Show and focus Zenhush
zenhush --play-pause           # Play / Pause
zenhush --play                 # Start / resume playback (auto-starts daemon if needed)
zenhush --pause                # Pause playback
zenhush --next                 # Next sound
zenhush --prev                 # Previous sound
zenhush --vol-up               # Volume +5%
zenhush --vol-down             # Volume -5%
zenhush --mute                 # Toggle mute
zenhush --install              # Install binary, desktop launcher & icon to ~/.local
zenhush --uninstall            # Remove binary, launcher, autostart & GNOME extension
zenhush --install-gnome-pill   # Install GNOME Top-Bar Popover extension
zenhush --uninstall-gnome-pill # Remove GNOME Top-Bar Popover extension
zenhush --version              # Print version
zenhush --quit                 # Quit running instance
```

## Architecture

Zenhush splits audio playback from GPU rendering:

- **Core daemon (`--daemon` / `--background`)**: Owns `cpal` audio output, procedural `synth`, streaming `symphonia` decoder thread, settings persistence (`~/.config/zenhush/settings.json`), `zbus` MPRIS2/`org.zenhush.Control` D-Bus service, and single-instance locks (`$XDG_RUNTIME_DIR`). Zero OpenGL or GUI allocations live in the daemon process.
- **GNOME Shell Top-Bar Popover**: Thin GJS/Clutter menu talking directly to the daemon over `org.zenhush.Control`.
- **On-Demand Card (`--ui`)**: Connects only while visible via Unix socket (`BridgeServer`/`BridgeClient`), renders pure-vector `egui` (`glow`) geometry with zero GPU SVG texture cache, and exits cleanly when dismissed.

## License

[MIT](LICENSE)
