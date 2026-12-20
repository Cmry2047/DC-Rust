use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::thread;
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Icon as WindowIcon, WindowBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{
    Icon as TrayIconImage, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
    ICoreWebView2_19, ICoreWebView2Controller,
};
use webview2_com::PermissionRequestedEventHandler;
use windows::Win32::System::WinRT::EventRegistrationToken;
use windows::core::{Interface, PWSTR};
use wry::{WebContext, WebViewBuilder, WebViewExtWindows};

use crate::config::{self, AppConfig};
use crate::hotkey::parse_hotkey;
use crate::platform::{self, InstanceState};
use crate::scripts::{build_init_script, js_string_literal};
use crate::url_filter::{UrlAction, classify_url};

const WINDOW_TITLE: &str = "DC Rust";
const DISCORD_APP_URL: &str = "https://discord.com/app";
const ICON_RGBA_32: &[u8] = include_bytes!("../assets/icon-32.rgba");

#[derive(Debug, Clone)]
enum UserEvent {
    TrayShowToggle,
    MenuClicked(MenuId),
    HotkeyTriggered(u32),
    PeriodicTrim,
}

#[derive(Debug, Clone, Copy)]
enum HotkeyAction {
    Window,
    Mute,
    Deafen,
}

fn configure_webview2_runtime(controller: &ICoreWebView2Controller) -> Option<u32> {
    // SAFETY: `controller` is a valid COM interface returned by `wry::WebViewExtWindows`.
    let core_wv = match unsafe { controller.CoreWebView2() } {
        Ok(wv) => wv,
        Err(_) => return None,
    };

    let mut browser_pid: u32 = 0;
    // SAFETY: `core_wv` is a valid `ICoreWebView2` COM interface.
    let pid_res = unsafe { core_wv.BrowserProcessId(&raw mut browser_pid) };
    let pid_opt = if pid_res.is_ok() && browser_pid != 0 {
        Some(browser_pid)
    } else {
        None
    };

    // Auto-grant microphone, camera, notifications, clipboard, and autoplay for Discord origins.
    let handler = PermissionRequestedEventHandler::create(Box::new(|_sender, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut uri_raw = PWSTR::null();
        // SAFETY: `args` is a valid COM interface passed by WebView2.
        if unsafe { args.Uri(&raw mut uri_raw) }.is_ok() && !uri_raw.is_null() {
            // SAFETY: `uri_raw` was allocated by WebView2 as a NUL-terminated UTF-16 string.
            let uri_str = unsafe { uri_raw.to_string().unwrap_or_default() };
            // SAFETY: WebView2 requires callers to free returned `PWSTR` with `CoTaskMemFree`.
            unsafe {
                windows::Win32::System::Com::CoTaskMemFree(Some(uri_raw.as_ptr().cast()));
            }
            if matches!(classify_url(&uri_str), Ok(UrlAction::Allow)) {
                let mut kind = Default::default();
                // SAFETY: `args` is a valid COM interface.
                if unsafe { args.PermissionKind(&raw mut kind) }.is_ok() {
                    let should_allow = matches!(
                        kind,
                        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE
                            | COREWEBVIEW2_PERMISSION_KIND_CAMERA
                            | COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS
                            | COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ
                            | COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY
                    );
                    if should_allow {
                        // SAFETY: `args` is a valid COM interface.
                        let _ = unsafe { args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW) };
                    }
                }
            }
        }
        Ok(())
    }));

    let mut token = EventRegistrationToken::default();
    // SAFETY: `core_wv` and `handler` are valid COM interfaces.
    let _ = unsafe { core_wv.add_PermissionRequested(&handler, &raw mut token) };

    pid_opt
}

fn set_webview_low_memory(controller: &ICoreWebView2Controller, low: bool) {
    // SAFETY: `controller` is a valid COM interface returned by `wry::WebViewExtWindows`.
    let Ok(core_wv) = (unsafe { controller.CoreWebView2() }) else {
        return;
    };
    if let Ok(wv19) = core_wv.cast::<ICoreWebView2_19>() {
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        // SAFETY: `wv19` is a valid `ICoreWebView2_19` interface obtained via `QueryInterface`.
        let _ = unsafe { wv19.SetMemoryUsageTargetLevel(level) };
    }
}

pub fn run(start_minimized_flag: bool) -> Result<(), String> {
    let _instance_guard = match platform::acquire_single_instance(WINDOW_TITLE) {
        InstanceState::Primary(guard) => guard,
        InstanceState::AlreadyRunning => return Ok(()),
    };

    platform::configure_webview2_env();
    let mut cfg: AppConfig = config::load_or_create();
    let start_hidden = start_minimized_flag || cfg.start_minimized;

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy_tray = event_loop.create_proxy();
    let proxy_menu = event_loop.create_proxy();
    let proxy_hotkey = event_loop.create_proxy();
    let proxy_trim = event_loop.create_proxy();

    let window_icon = WindowIcon::from_rgba(ICON_RGBA_32.to_vec(), 32, 32).ok();

    let window = WindowBuilder::new()
        .with_title(WINDOW_TITLE)
        .with_inner_size(LogicalSize::new(
            f64::from(cfg.window_width),
            f64::from(cfg.window_height),
        ))
        .with_min_inner_size(LogicalSize::new(640.0, 480.0))
        .with_maximized(cfg.window_maximized && !start_hidden)
        .with_visible(!start_hidden)
        .with_window_icon(window_icon)
        .build(&event_loop)
        .map_err(|e| format!("failed to create main window: {e}"))?;

    platform::enable_dark_titlebar(window.hwnd());

    // Build WebView2 with persistent profile in %LocalAppData%\DC Rust\WebView2
    let mut web_context = WebContext::new(Some(config::webview_data_dir()));
    let initial_css = config::read_custom_css(&cfg);
    let init_script = build_init_script(cfg.block_telemetry, &initial_css);

    let webview = WebViewBuilder::with_web_context(&mut web_context)
        .with_url(DISCORD_APP_URL)
        .with_background_color((30, 31, 34, 255))
        .with_initialization_script(&init_script)
        .with_clipboard(true)
        .with_autoplay(true)
        .with_navigation_handler(|url: String| match classify_url(&url) {
            Ok(UrlAction::Allow) => true,
            Ok(UrlAction::Block) => false,
            Ok(UrlAction::External) => {
                platform::open_external(&url);
                false
            }
            Err(_) => false,
        })
        .with_new_window_req_handler(|url: String| match classify_url(&url) {
            Ok(UrlAction::Allow) => true,
            Ok(UrlAction::Block) => false,
            Ok(UrlAction::External) => {
                platform::open_external(&url);
                false
            }
            Err(_) => false,
        })
        .build(&window)
        .map_err(|e| format!("failed to initialize WebView2: {e}"))?;

    let controller = webview.controller();
    let browser_pid = configure_webview2_runtime(&controller);

    // Proactively keep WebView2 memory target LOW when efficiency_mode is active
    if cfg.efficiency_mode {
        set_webview_low_memory(&controller, true);
    }

    // System Tray Menu
    let tray_menu = Menu::new();
    let item_show = MenuItem::new("Buka / Sembunyikan DC Rust", true, None);
    let item_mute = MenuItem::new("Mute / Unmute Mic", true, None);
    let item_deafen = MenuItem::new("Deafen / Undeafen", true, None);

    let item_efficiency = CheckMenuItem::new(
        "Mode Hemat RAM Agresif (EcoQoS + Auto Trim)",
        true,
        cfg.efficiency_mode,
        None,
    );
    let item_close_to_tray =
        CheckMenuItem::new("Close ke System Tray", true, cfg.close_to_tray, None);
    let item_autostart = CheckMenuItem::new(
        "Jalankan saat Windows Startup",
        true,
        platform::is_autostart_enabled(),
        None,
    );
    let item_block_telemetry =
        CheckMenuItem::new("Blokir Telemetry Discord", true, cfg.block_telemetry, None);

    let item_open_css = MenuItem::new("Edit Custom CSS", true, None);
    let item_reload_css = MenuItem::new("Reload Custom CSS", true, None);
    let item_open_data = MenuItem::new("Buka Folder Config", true, None);
    let item_trim_ram = MenuItem::new("Bersihkan RAM Sekarang", true, None);
    let item_reload_page = MenuItem::new("Reload Discord", true, None);
    let item_quit = MenuItem::new("Keluar DC Rust", true, None);

    let _ = tray_menu.append_items(&[
        &item_show,
        &item_mute,
        &item_deafen,
        &PredefinedMenuItem::separator(),
        &item_efficiency,
        &item_close_to_tray,
        &item_autostart,
        &item_block_telemetry,
        &PredefinedMenuItem::separator(),
        &item_open_css,
        &item_reload_css,
        &item_open_data,
        &item_trim_ram,
        &item_reload_page,
        &PredefinedMenuItem::separator(),
        &item_quit,
    ]);

    let tray_icon_img = TrayIconImage::from_rgba(ICON_RGBA_32.to_vec(), 32, 32)
        .map_err(|e| format!("failed to build tray icon: {e}"))?;
    let _tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("DC Rust — Lightweight Discord Client")
        .with_icon(tray_icon_img)
        .build()
        .map_err(|e| format!("failed to create system tray icon: {e}"))?;

    // Global Hotkeys
    let hotkey_manager = GlobalHotKeyManager::new().ok();
    let mut hotkey_map: HashMap<u32, HotkeyAction> = HashMap::new();
    if let Some(ref mgr) = hotkey_manager {
        for (spec, action) in [
            (&cfg.hotkey_toggle_window, HotkeyAction::Window),
            (&cfg.hotkey_toggle_mute, HotkeyAction::Mute),
            (&cfg.hotkey_toggle_deafen, HotkeyAction::Deafen),
        ] {
            if let Ok(parsed) = parse_hotkey(spec) {
                let hk = parsed.to_global_hotkey();
                if mgr.register(hk).is_ok() {
                    hotkey_map.insert(hk.id(), action);
                }
            }
        }
    }

    // Zero-polling event forwarder threads for tray clicks, tray menu, and global hotkeys
    let tray_rx = TrayIconEvent::receiver().clone();
    thread::spawn(move || {
        while let Ok(ev) = tray_rx.recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = ev
            {
                let _ = proxy_tray.send_event(UserEvent::TrayShowToggle);
            }
        }
    });

    let menu_rx = MenuEvent::receiver().clone();
    thread::spawn(move || {
        while let Ok(ev) = menu_rx.recv() {
            let _ = proxy_menu.send_event(UserEvent::MenuClicked(ev.id));
        }
    });

    let hotkey_rx = GlobalHotKeyEvent::receiver().clone();
    thread::spawn(move || {
        while let Ok(ev) = hotkey_rx.recv() {
            if ev.state == HotKeyState::Pressed {
                let _ = proxy_hotkey.send_event(UserEvent::HotkeyTriggered(ev.id));
            }
        }
    });

    // Periodic gentle working-set trimmer (post-boot trims at 12s & 20s, then every 20s)
    thread::spawn(move || {
        for delay_secs in [12u64, 8u64] {
            thread::sleep(Duration::from_secs(delay_secs));
            if proxy_trim.send_event(UserEvent::PeriodicTrim).is_err() {
                return;
            }
        }
        loop {
            thread::sleep(Duration::from_secs(20));
            if proxy_trim.send_event(UserEvent::PeriodicTrim).is_err() {
                break;
            }
        }
    });

    let mut is_in_tray = start_hidden;
    let mut is_focused = !start_hidden;
    if is_in_tray && cfg.efficiency_mode {
        platform::set_efficiency_mode_tree(browser_pid, true);
        set_webview_low_memory(&controller, true);
        platform::trim_working_set_tree(browser_pid);
    }

    let id_show = item_show.id().clone();
    let id_mute = item_mute.id().clone();
    let id_deafen = item_deafen.id().clone();
    let id_efficiency = item_efficiency.id().clone();
    let id_close_to_tray = item_close_to_tray.id().clone();
    let id_autostart = item_autostart.id().clone();
    let id_block_telemetry = item_block_telemetry.id().clone();
    let id_open_css = item_open_css.id().clone();
    let id_reload_css = item_reload_css.id().clone();
    let id_open_data = item_open_data.id().clone();
    let id_trim_ram = item_trim_ram.id().clone();
    let id_reload_page = item_reload_page.id().clone();
    let id_quit = item_quit.id().clone();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let _keep_hotkeys_alive = &hotkey_manager;
        let _keep_tray_alive = &_tray_icon;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                save_window_geometry(&window, &mut cfg);
                if cfg.close_to_tray {
                    window.set_visible(false);
                    is_in_tray = true;
                    is_focused = false;
                    if cfg.efficiency_mode {
                        platform::set_efficiency_mode_tree(browser_pid, true);
                        set_webview_low_memory(&controller, true);
                        platform::trim_working_set_tree(browser_pid);
                    }
                } else {
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::WindowEvent {
                event: WindowEvent::Focused(focused),
                ..
            } => {
                is_focused = focused;
                if !focused && cfg.efficiency_mode {
                    set_webview_low_memory(&controller, true);
                    platform::trim_working_set_tree(browser_pid);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } => {
                if size.width == 0 && size.height == 0 && cfg.efficiency_mode {
                    platform::set_efficiency_mode_tree(browser_pid, true);
                    set_webview_low_memory(&controller, true);
                    platform::trim_working_set_tree(browser_pid);
                } else if size.width > 0 && size.height > 0 && !is_in_tray {
                    platform::set_efficiency_mode_tree(browser_pid, false);
                    set_webview_low_memory(&controller, cfg.efficiency_mode);
                }
            }
            Event::UserEvent(UserEvent::PeriodicTrim) => {
                if cfg.efficiency_mode {
                    set_webview_low_memory(&controller, true);
                    platform::trim_working_set_tree(browser_pid);
                    if is_in_tray || !is_focused {
                        platform::set_efficiency_mode_tree(browser_pid, true);
                    }
                }
            }
            Event::UserEvent(UserEvent::TrayShowToggle) => {
                toggle_window_visibility(
                    &window,
                    &controller,
                    browser_pid,
                    &cfg,
                    &mut is_in_tray,
                    &mut is_focused,
                );
            }
            Event::UserEvent(UserEvent::HotkeyTriggered(id)) => {
                if let Some(&action) = hotkey_map.get(&id) {
                    match action {
                        HotkeyAction::Window => {
                            toggle_window_visibility(
                                &window,
                                &controller,
                                browser_pid,
                                &cfg,
                                &mut is_in_tray,
                                &mut is_focused,
                            );
                        }
                        HotkeyAction::Mute => {
                            let _ = webview.evaluate_script(
                                "window.__DC_RUST_TOGGLE_MUTE__ && window.__DC_RUST_TOGGLE_MUTE__();",
                            );
                        }
                        HotkeyAction::Deafen => {
                            let _ = webview.evaluate_script(
                                "window.__DC_RUST_TOGGLE_DEAFEN__ && window.__DC_RUST_TOGGLE_DEAFEN__();",
                            );
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::MenuClicked(id)) => {
                if id == id_show {
                    toggle_window_visibility(
                        &window,
                        &controller,
                        browser_pid,
                        &cfg,
                        &mut is_in_tray,
                        &mut is_focused,
                    );
                } else if id == id_mute {
                    let _ = webview.evaluate_script(
                        "window.__DC_RUST_TOGGLE_MUTE__ && window.__DC_RUST_TOGGLE_MUTE__();",
                    );
                } else if id == id_deafen {
                    let _ = webview.evaluate_script(
                        "window.__DC_RUST_TOGGLE_DEAFEN__ && window.__DC_RUST_TOGGLE_DEAFEN__();",
                    );
                } else if id == id_efficiency {
                    cfg.efficiency_mode = item_efficiency.is_checked();
                    let _ = config::save(&cfg);
                    set_webview_low_memory(&controller, cfg.efficiency_mode);
                    if cfg.efficiency_mode {
                        platform::trim_working_set_tree(browser_pid);
                        if is_in_tray {
                            platform::set_efficiency_mode_tree(browser_pid, true);
                        }
                    } else {
                        platform::set_efficiency_mode_tree(browser_pid, false);
                    }
                } else if id == id_close_to_tray {
                    cfg.close_to_tray = item_close_to_tray.is_checked();
                    let _ = config::save(&cfg);
                } else if id == id_autostart {
                    let target = item_autostart.is_checked();
                    if platform::set_autostart(target).is_err() {
                        item_autostart.set_checked(!target);
                    }
                } else if id == id_block_telemetry {
                    cfg.block_telemetry = item_block_telemetry.is_checked();
                    let _ = config::save(&cfg);
                    let flag = if cfg.block_telemetry { "true" } else { "false" };
                    let _ = webview.evaluate_script(&format!(
                        "window.__DC_RUST_BLOCK_TELEMETRY__ = {flag};"
                    ));
                } else if id == id_open_css {
                    let css_path = cfg.resolved_custom_css_path();
                    config::ensure_custom_css_template(&css_path);
                    platform::open_external(&css_path.to_string_lossy());
                } else if id == id_reload_css {
                    let css = config::read_custom_css(&cfg);
                    let lit = js_string_literal(&css);
                    let _ = webview.evaluate_script(&format!(
                        "window.__DC_RUST_APPLY_CSS__ && window.__DC_RUST_APPLY_CSS__({lit});"
                    ));
                } else if id == id_open_data {
                    let dir = config::data_dir();
                    platform::open_external(&dir.to_string_lossy());
                } else if id == id_trim_ram {
                    set_webview_low_memory(&controller, true);
                    platform::trim_working_set_tree(browser_pid);
                } else if id == id_reload_page {
                    let _ = webview.evaluate_script("window.location.reload();");
                } else if id == id_quit {
                    save_window_geometry(&window, &mut cfg);
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}

fn toggle_window_visibility(
    window: &tao::window::Window,
    controller: &ICoreWebView2Controller,
    browser_pid: Option<u32>,
    cfg: &AppConfig,
    is_in_tray: &mut bool,
    is_focused: &mut bool,
) {
    if *is_in_tray || !window.is_visible() || window.is_minimized() {
        *is_in_tray = false;
        *is_focused = true;
        platform::set_efficiency_mode_tree(browser_pid, false);
        set_webview_low_memory(controller, cfg.efficiency_mode);
        window.set_minimized(false);
        window.set_visible(true);
        window.set_focus();
    } else {
        *is_in_tray = true;
        *is_focused = false;
        window.set_visible(false);
        if cfg.efficiency_mode {
            platform::set_efficiency_mode_tree(browser_pid, true);
            set_webview_low_memory(controller, true);
            platform::trim_working_set_tree(browser_pid);
        }
    }
}

fn save_window_geometry(window: &tao::window::Window, cfg: &mut AppConfig) {
    let maximized = window.is_maximized();
    cfg.window_maximized = maximized;
    if !maximized && window.is_visible() && !window.is_minimized() {
        let scale = window.scale_factor();
        let size = window.inner_size().to_logical::<u32>(scale);
        if size.width >= 400 && size.height >= 300 {
            cfg.window_width = size.width;
            cfg.window_height = size.height;
        }
    }
    let _ = config::save(cfg);
}
