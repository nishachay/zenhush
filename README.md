# Zenhush

Zenhush is a small focus audio application that operates from the top bar of your desktop.

![Zenhush](docs/preview.png)

## Features

- **GNOME top-bar menu and fallback window**: On GNOME 45 to 51, Zenhush shows a panel pill in the top bar through extension `zenhush@zenhush.app` and `org.zenhush.Control`. Middle-click the panel pill to start or stop audio. On macOS, Windows, and non-GNOME Linux desktops, Zenhush opens a `330 px` vector window in `egui`.
- **8 stereo soundscapes**: Zenhush makes `Brown`, `Pink`, `White`, `Rain`, `Ocean`, `Fire`, `Forest`, and `Focus` audio in real time. Audio output uses the sample rate of the audio device (`22.05 kHz` to `192 kHz`) with smooth volume changes and no network access.
- **Local audio files and startup lock**: Zenhush plays `.wav`, `.mp3`, `.flac`, `.ogg`, and `.m4a` files through `symphonia` and a `~192 KB` `rtrb` ring buffer. Memory use stays near `~12 MB` for large files. You can use a `250 ms` loop crossfade and lock a file as the startup default.
- **Low memory and CPU use**: The background service uses approximately `10 MB` to `12 MB` of memory. When audio stops, output pauses and the service stays idle on a condition variable with approximately `0%` CPU load. The Linux binary size is approximately `8.9 MB`.
- **Sleep timer and media keys**: Select `Off`, `25m`, `45m`, or `60m` to stop audio automatically after a 3-second fade. Zenhush also uses hardware media keys and MPRIS2 commands (`playerctl` and GNOME Quick Settings).

## Install

### Debian and Ubuntu (`.deb`)

1. Download `zenhush_*_amd64.deb` and `SHA256SUMS.txt` from [Releases](https://github.com/nishachay/zenhush/releases/latest).
2. Do a check of the SHA-256 hash and install the package:

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
sudo apt install ./zenhush_*_amd64.deb
```

On GNOME Wayland, log out and log in again one time after you install the package. GNOME Shell will then load the new extension (`v12`).

### Standalone Linux Binary

1. Download `zenhush-linux-x86_64` and `SHA256SUMS.txt` from [Releases](https://github.com/nishachay/zenhush/releases/latest).
2. Do a check of the SHA-256 hash and install the binary to `~/.local/bin/zenhush`:

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
chmod +x zenhush-linux-x86_64
./zenhush-linux-x86_64 --install
```

This command also writes the desktop entry and updates the XDG icon cache. Use `zenhush --uninstall` to remove all installed files.

### Build from Source

Make sure that Rust `1.85+` (`edition = "2024"`) is installed on your system. On Debian or Ubuntu, also install `libasound2-dev` and `libxkbcommon-x11-0`. Then do the steps that follow:

```sh
git clone https://github.com/nishachay/zenhush.git
cd zenhush
cargo test --locked
cargo build --release --locked
./target/release/zenhush --install
```

## CLI

```sh
zenhush --background           # Start the background service in the top bar or system tray
zenhush --toggle               # Open or close the menu or window
zenhush --show                 # Open and focus the interface
zenhush --play-pause           # Toggle playback
zenhush --play                 # Start playback (and start the background service if stopped)
zenhush --pause                # Pause playback
zenhush --next                 # Select the next sound
zenhush --prev                 # Select the previous sound
zenhush --vol-up               # Increase volume by 5%
zenhush --vol-down             # Decrease volume by 5%
zenhush --mute                 # Mute or unmute audio
zenhush --install              # Install the binary, desktop entry, and icon to ~/.local
zenhush --uninstall            # Remove the binary, desktop entry, autostart entry, and GNOME extension
zenhush --install-gnome-pill   # Install the GNOME Shell extension
zenhush --uninstall-gnome-pill # Remove the GNOME Shell extension
zenhush --version              # Show the version number
zenhush --quit                 # Stop the running Zenhush process
```

## Architecture

Zenhush keeps audio playback and GPU display code in separate processes:

- **Background service (`--daemon` or `--background`)**: Controls `cpal` audio output, the sound synthesizer, the `symphonia` file decoder, and `~/.config/zenhush/settings.json`. This process also supplies `zbus` MPRIS2/`org.zenhush.Control` D-Bus interfaces and `$XDG_RUNTIME_DIR` lock files with no OpenGL or GUI allocations.
- **GNOME Shell top-bar menu**: Operates in GNOME Shell through GJS and Clutter, and sends commands to the background service over `org.zenhush.Control`.
- **Fallback window (`--ui`)**: Connects to the background service over a Unix socket (`BridgeServer` and `BridgeClient`) while open. This window shows `egui` (`glow`) vector graphics directly and closes when you exit the window.

## License

[MIT](LICENSE)
