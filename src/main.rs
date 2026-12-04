//! Zenhush — minimal top-bar focus audio machine.
//!
//! Architecture:
//! - Background Core (`--daemon` / `--background`): owns stereo audio synthesis,
//!   streaming local audio decoding, MPRIS2 + `org.zenhush.Control` D-Bus server,
//!   global shortcuts, and IPC (~15 MB RSS, 0% idle CPU, zero OpenGL/GPU RAM).
//! - Native GNOME Top-Bar Popover (`zenhush@zenhush.app`): renders the entire
//!   UI directly inside the GNOME top bar on Ubuntu/GNOME Wayland (zero separate
//!   windows, zero laptop heating).
//! - Lightweight On-Demand Fallback Window (`--ui`): used on macOS, Windows,
//!   non-GNOME Linux, or first-run GNOME before session activation.

mod app;
mod audio;
mod bridge;
mod daemon;
mod filemode;
mod gnome_ext;
mod icons;
mod ipc;
mod mpris;
mod settings;
mod shortcuts;
mod synth;
mod theme;
mod tray;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use eframe::egui;

#[cfg(target_os = "macos")]
fn set_mac_accessory_policy() {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::MainThreadMarker;
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    }
}

fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .ok()?
        .into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn open_daemon_log_stderr() -> Stdio {
    let base = dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("zenhush");
    if std::fs::create_dir_all(&base).is_err() {
        return Stdio::null();
    }
    let log_path = base.join("zenhush.log");
    if let Ok(meta) = std::fs::metadata(&log_path)
        && meta.len() > 262_144
    {
        let _ = std::fs::rename(&log_path, base.join("zenhush.log.1"));
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null())
}

fn spawn_background_daemon() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut cmd = Command::new(exe);
    cmd.arg("--daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(open_daemon_log_stderr());
    if cmd.spawn().is_err() {
        return false;
    }
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if bridge::bridge_ready() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    bridge::bridge_ready()
}

fn run_ui_window() {
    let Some(_ui_lock) = ipc::InstanceLock::try_acquire("zenhush-ui") else {
        let _ = ipc::try_send_to_existing(ipc::RemoteCmd::Show);
        return;
    };

    let client = match bridge::BridgeClient::connect() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("zenhush ui bridge error: {}", e);
            return;
        }
    };

    let loaded = settings::load();
    let has_file = loaded.active_file.is_some()
        || loaded
            .locked_default_file
            .as_ref()
            .map(|p| p.is_file())
            .unwrap_or(false);
    let init_w = app::CARD_W;
    let init_h = app::ideal_window_height(has_file);

    let use_transparent =
        cfg!(not(target_os = "linux")) || std::env::var_os("WAYLAND_DISPLAY").is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Zenhush")
        .with_app_id("zenhush")
        .with_inner_size([init_w, init_h])
        .with_min_inner_size([init_w, 260.0])
        .with_max_inner_size([init_w, 520.0])
        .with_resizable(true)
        .with_decorations(false)
        .with_always_on_top()
        .with_transparent(use_transparent)
        .with_taskbar(false);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    if let Some([x, y]) = loaded.saved_pos
        && loaded.dock_anchor == settings::DockAnchor::Free
    {
        viewport = viewport.with_position(egui::pos2(x, y));
    }

    let options = eframe::NativeOptions {
        viewport,
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 0,
        ..Default::default()
    };

    if let Err(e) = eframe::run_native(
        "Zenhush",
        options,
        Box::new(move |cc| {
            let mut fonts = egui::FontDefinitions::empty();
            fonts.font_data.insert(
                "SchibstedGrotesk".to_owned(),
                std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                    "../assets/fonts/SchibstedGrotesk.ttf"
                ))),
            );
            fonts.font_data.insert(
                "SchibstedGroteskBold".to_owned(),
                std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                    "../assets/fonts/SchibstedGrotesk-Bold.ttf"
                ))),
            );
            fonts.font_data.insert(
                "SchibstedGroteskSemiBold".to_owned(),
                std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                    "../assets/fonts/SchibstedGrotesk-SemiBold.ttf"
                ))),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "SchibstedGrotesk".to_owned());
            fonts.families.insert(
                egui::FontFamily::Name("SchibstedGroteskBold".into()),
                vec!["SchibstedGroteskBold".to_owned()],
            );
            fonts.families.insert(
                egui::FontFamily::Name("SchibstedGroteskSemiBold".into()),
                vec!["SchibstedGroteskSemiBold".to_owned()],
            );
            cc.egui_ctx.set_fonts(fonts);
            #[cfg(target_os = "macos")]
            set_mac_accessory_policy();
            client.bind_egui_ctx(&cc.egui_ctx);

            Ok(Box::new(app::ZenhushUiApp::new(client, loaded)))
        }),
    ) {
        eprintln!("zenhush ui run_native error: {:?}", e);
    }
}

fn configure_linux_audio_metadata() {
    #[cfg(target_os = "linux")]
    // SAFETY: invoked synchronously at the top of `main()` before any worker threads exist.
    unsafe {
        if std::env::var_os("PULSE_PROP_application.name").is_none() {
            std::env::set_var("PULSE_PROP_application.name", "Zenhush");
        }
        if std::env::var_os("PULSE_PROP_application.icon_name").is_none() {
            std::env::set_var("PULSE_PROP_application.icon_name", "zenhush");
        }
        if std::env::var_os("PULSE_PROP_media.role").is_none() {
            std::env::set_var("PULSE_PROP_media.role", "music");
        }
        if std::env::var_os("PIPEWIRE_PROPS").is_none() {
            std::env::set_var(
                "PIPEWIRE_PROPS",
                "{ application.name = \"Zenhush\" application.icon-name = \"zenhush\" media.role = \"Music\" node.name = \"zenhush\" }",
            );
        }
    }
}

fn main() {
    configure_linux_audio_metadata();
    let cli = ipc::parse_cli();
    if cli.version_requested {
        println!("zenhush {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if cli.help_requested {
        ipc::print_help();
        return;
    }
    if cli.install_requested {
        match shortcuts::install_to_user_local() {
            Ok(msg) => println!("{}", msg),
            Err(e) => {
                eprintln!("Install failed: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }
    if cli.uninstall_requested {
        match shortcuts::uninstall_from_user_local() {
            Ok(msg) => println!("{}", msg),
            Err(e) => {
                eprintln!("Uninstall failed: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }
    if cli.install_gnome_pill {
        let mut s = settings::load();
        s.gnome_pill_opted_out = false;
        settings::save(&s);
        match gnome_ext::install_gnome_pill() {
            Ok(msg) => println!("{}", msg),
            Err(e) => {
                eprintln!("GNOME Top-Bar Popover install failed: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }
    if cli.uninstall_gnome_pill {
        let mut s = settings::load();
        s.gnome_pill_opted_out = true;
        settings::save(&s);
        match gnome_ext::uninstall_gnome_pill() {
            Ok(msg) => println!("{}", msg),
            Err(e) => {
                eprintln!("GNOME Top-Bar Popover uninstall failed: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    shortcuts::ensure_icon_assets_fresh();

    if cli.ui_mode {
        run_ui_window();
        return;
    }

    if cli.daemon_mode || cli.start_background {
        if ipc::InstanceLock::is_locked("zenhush-daemon") {
            if !cli.start_background {
                let _ = ipc::wait_and_send_to_existing(ipc::RemoteCmd::Show, 4000);
            }
            return;
        }
        daemon::run_daemon(false);
        return;
    }

    // If a CLI control command was given, forward it to an existing daemon or cold-start
    // the background daemon first so shortcuts like `zenhush --play` always take effect and exit.
    if let Some(cmd) = cli.command {
        if ipc::try_send_to_existing(cmd)
            || (ipc::InstanceLock::is_locked("zenhush-daemon")
                && ipc::wait_and_send_to_existing(cmd, 4000))
        {
            return;
        }
        if matches!(cmd, ipc::RemoteCmd::Quit) {
            return;
        }
        if spawn_background_daemon() {
            let _ = ipc::wait_and_send_to_existing(cmd, 4000);
        }
        return;
    } else if ipc::try_send_to_existing(ipc::RemoteCmd::Toggle)
        || (ipc::InstanceLock::is_locked("zenhush-daemon")
            && ipc::wait_and_send_to_existing(ipc::RemoteCmd::Toggle, 4000))
    {
        return;
    }

    // Fresh launch: install GNOME extension once if missing (daemon handles version upgrades)
    let loaded = settings::load();
    if shortcuts::is_gnome() && !loaded.gnome_pill_opted_out && !gnome_ext::is_installed() {
        gnome_ext::ensure_installed_and_enabled();
    }
    if loaded.start_in_background {
        daemon::run_daemon(false);
    } else if spawn_background_daemon() {
        if gnome_ext::is_active() {
            std::thread::sleep(Duration::from_millis(60));
            let _ = ipc::try_send_to_existing(ipc::RemoteCmd::Show);
        } else {
            run_ui_window();
        }
    } else {
        daemon::run_daemon(true);
    }
}
