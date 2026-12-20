# dc-rust

**DC Rust** is an ultra-lightweight native Rust desktop client for Discord on Windows, built on `tao` + `wry` (Windows Edge WebView2) and packaged with a native Rust setup installer (`DCRustSetup.exe`). It replaces the heavy Electron/Squirrel wrapper while preserving full Discord Web/Desktop functionality (`https://discord.com/app`) and adding native Windows desktop features: System Tray, Close-to-Tray, Windows Efficiency Mode (EcoQoS + WebView2 low-memory mode), Single Instance, Auto-Start with Windows, Global Hotkeys, Telemetry Blocking, and Custom CSS hot-reload.

## Inputs

- **GUI mode (default, no diagnostic flags):**
  - `--minimized` / `--autostart`: start directly minimized to the Windows System Tray.
  - Reads user settings from `%LocalAppData%\DC Rust\config.toml` (auto-created with defaults if missing).
  - Reads optional custom stylesheet from `%LocalAppData%\DC Rust\custom.css` (auto-created with commented template if missing).
  - Stores persistent WebView2 profile/session data in `%LocalAppData%\DC Rust\WebView2`.
- **CLI diagnostic & verification flags (exit immediately without opening a GUI window):**
  - `--version` / `-V`: print the binary name and semantic version.
  - `--help` / `-h`: print usage summary and available flags.
  - `--print-default-config`: print the default TOML configuration to stdout.
  - `--check-url <URL>`: classify a URL as `block` (telemetry/analytics tracker), `allow` (Discord app/auth/CDN host), or `external` (open in default system browser).
  - `--check-hotkey <SPEC>`: validate a global hotkey expression (e.g. `Ctrl+Shift+M`) and print its normalized form.
  - `--validate-config <PATH>`: load and validate a TOML config file (UTF-8, including non-ASCII paths/text).

## Outputs

- **GUI mode:**
  - Opens a native dark-themed Windows window (`#1e1f22`, DWM dark titlebar) loading `https://discord.com/app` with WebView2 permissions granted for Discord origins (microphone, camera, notifications, clipboard).
  - Registers a System Tray icon with context menu (Show/Hide, Mute/Deafen, Efficiency Mode toggle, Close-to-Tray toggle, Start with Windows toggle, Telemetry Blocking toggle, Open/Reload Custom CSS, Trim RAM Now, Reload, Exit).
  - Enforces single-instance locking via Win32 named mutex and wakes up the existing window if launched again.
  - Applies Windows Efficiency Mode (EcoQoS) + WebView2 low memory target + working set trim when hidden in tray.
  - Registers configurable global hotkeys (default: `Ctrl+Shift+D` show/hide, `Ctrl+Shift+M` mute, `Ctrl+Shift+U` deafen).
- **CLI flags:**
  - `--version`: `dc-rust 1.0.0\n`, exit code `0`.
  - `--help`: usage text on stdout, exit code `0`.
  - `--print-default-config`: canonical default `config.toml` on stdout, exit code `0`.
  - `--check-url <URL>`: `block\n`, `allow\n`, or `external\n` on stdout, exit code `0`.
  - `--check-hotkey <SPEC>`: `valid: <Normalized>\n` on stdout, exit code `0`.
  - `--validate-config <PATH>`: `ok\n` on stdout, exit code `0`.
- **Companion installer (`DCRustSetup.exe`, separate crate in `setup/`):**
  - Extracts `dc-rust.exe` to `%LocalAppData%\DC Rust\`, creates Start Menu & Desktop shortcuts, registers Add/Remove Programs uninstaller in HKCU, optionally configures Windows Startup, and launches DC Rust.

## Errors

- Unknown CLI flag or missing required flag argument: prints an error line starting with `error: ` to stderr and exits with code `2`.
- Invalid hotkey syntax passed to `--check-hotkey`: prints `error: invalid hotkey ...` to stderr and exits with code `2`.
- Missing or malformed TOML file passed to `--validate-config`: prints `error: ...` to stderr and exits with code `2`.
- Invalid/unparseable URL passed to `--check-url`: prints `error: invalid url ...` to stderr and exits with code `2`.

## Out of scope

- Pure custom re-implementation of Discord's proprietary UI/WebRTC protocol from scratch (would miss features instead of loading the official Discord web client).
- DirectX/Vulkan in-game overlay DLL injection (Electron-specific native overlay).
- Bundling a separate Chromium engine (relies on Windows built-in Microsoft Edge WebView2 Runtime).
- Automated `trycmd` testing of interactive GUI windowing, live Discord network/WebRTC calls, System Tray clicks, or Windows Task Manager EcoQoS UI (verified manually/separately on Windows).

## Open questions

- [x] Pendekatan arsitektur yang digunakan: Rust + Windows Edge WebView2 (`tao`/`wry`) agar ~3-6 MB, startup instan, fitur identik Discord asli, dan menggunakan client web resmi Discord.
- [x] Fitur desktop native yang disertakan: System Tray + Close-to-Tray + Efficiency Mode, Single Instance + Start with Windows, Global Hotkeys (Show/Hide, Mute, Deafen), Blokir Telemetry & Custom CSS.
- [x] Nama aplikasi dan distribusi: Nama **DC Rust** (`dc-rust.exe`) beserta setup installer native (`DCRustSetup.exe`).
