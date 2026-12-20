<p align="center">
  <img src="assets/icon-256.png" width="128" height="128" alt="DC Rust Logo" />
</p>

<h1 align="center">DC Rust</h1>

<p align="center">
  <strong>Client desktop Discord ultra-ringan berbasis Rust + Windows Edge WebView2</strong><br />
  Startup instan, hemat RAM dengan process-tree EcoQoS & auto-trim, dan fitur lengkap mengikuti Discord resmi.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-1.0.0-e04f26?style=flat-square" alt="Version 1.0.0" />
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6?style=flat-square" alt="Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20WebView2-DEA584?style=flat-square" alt="Built with Rust and WebView2" />
  <img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License" />
</p>

---

## Mengapa DC Rust?

Aplikasi Discord desktop resmi berjalan di atas **Electron** (membundel Chromium + Node.js + Squirrel updater) sehingga ukuran installer sangat besar dan konsumsi RAM tinggi. **DC Rust** mengganti wrapper Electron dengan shell native **Rust** (`tao` + `wry` / Windows Edge WebView2) yang jauh lebih kecil, cepat, dan efisien — dengan tetap menggunakan client web resmi Discord (`https://discord.com/app`) sehingga **Voice, Video, Screen Share, DM, Server, Threads, Activities, QR Login, dan 2FA** tetap berjalan normal.

| Metrik | Discord Resmi (Electron) | DC Rust |
| --- | ---: | ---: |
| Ukuran Installer | ~157 MB | **1.05 MB** (`DCRustSetup.exe`) |
| Ukuran Aplikasi Portable | > 300 MB (terpasang) | **1.09 MB** + `WebView2Loader.dll` (0.16 MB) |
| Host Process | Chromium + Node.js | **~1.1–1.7 MB** (`dc-rust.exe`) |
| Total RAM (Background / Idle Auto-Trim) | Ratusan MB – 1 GB+ | **~50 MB** (seluruh tree WebView2) |
| Total RAM (Aktif Boot) | Ratusan MB+ | **~340 MB** (turun jauh dari ~685 MB sebelum optimasi) |

> **Catatan transparan:** Berbeda dari client unofficial yang membangun UI dari nol (seperti `egui`), DC Rust memakai WebView2 bawaan Windows untuk memuat client web resmi Discord sehingga fiturnya tetap utuh. Perlu diketahui bahwa fitur opsional seperti pemblokiran telemetri dan injeksi Custom CSS bersifat client-side dan dapat dinonaktifkan kapan saja. RAM akan naik saat membuka server/media berat lalu otomatis di-trim kembali ke ~50 MB saat idle atau di System Tray.

---

## Fitur Utama

- **Optimasi RAM Agresif (Process-Tree Trimmer & EcoQoS)**
  - Menelusuri seluruh child process WebView2 (`Manager`, `Renderer`, `GPU`, `Network`, `Audio`, `Storage`, `Crashpad`) via Win32 Toolhelp snapshot.
  - Menerapkan **Windows Efficiency Mode (EcoQoS)**, `ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW)`, dan `EmptyWorkingSet` ke seluruh tree saat idle, kehilangan fokus, atau diminimize ke tray.
  - Flag WebView2 hemat memori (`--disable-gpu`, `--js-flags="--max-old-space-size=160 --optimize-for-size"`, `--renderer-process-limit=1`, pembatasan cache, dan menonaktifkan fitur Edge yang tidak dipakai).
  - Menjeda video/GIF chat diam saat jendela tersembunyi tanpa mengganggu stream WebRTC voice/video call.
- **System Tray & Close-to-Tray**
  - Tutup jendela langsung sembunyi ke System Tray (toggle cepat dari menu tray).
  - Aksi cepat: Show/Hide, Mute/Unmute, Deafen/Undeafen, Bersihkan RAM Sekarang, Reload Discord, Buka Folder Config.
- **Single Instance & Start with Windows**
  - Win32 named mutex mencegah aplikasi terbuka ganda dan otomatis membangunkan jendela yang sedang berjalan.
  - Toggle *Jalankan saat Windows Startup* langsung tersinkron ke `HKCU\...\Run` (tanpa hak Administrator).
- **Global Hotkeys**
  - Default: `Ctrl+Shift+D` (Show/Hide), `Ctrl+Shift+M` (Mute/Unmute Mic), `Ctrl+Shift+U` (Deafen/Undeafen).
  - Sepenuhnya dapat dikustomisasi di `config.toml`.
- **Blokir Telemetry & Custom CSS Live Reload**
  - Memblokir endpoint tracking seperti `/api/v*/science`, `/api/v*/metrics`, `sentry.io`, dan analytics tracker lain dengan respons bersih `204 No Content`.
  - Mendukung Custom CSS melalui `%LocalAppData%\DC Rust\custom.css` dengan fitur **Reload Custom CSS** tanpa restart.
- **Installer Native Mandiri (`DCRustSetup.exe`)**
  - Sudah membundel `dc-rust.exe` dan `WebView2Loader.dll` (x64) terkompresi — langsung bisa dijalankan di laptop Windows 10/11 lain tanpa dependency tambahan.
  - Membuat shortcut Desktop & Start Menu, mendaftarkan entri **Installed Apps** (`Uninstall.exe`), tanpa butuh UAC Administrator, dan mendukung mode silent (`--silent` / `/S`).

---

## Instalasi

### Cara 1: Installer (Direkomendasikan)

1. Unduh **`DCRustSetup.exe`** dari tab **[Releases](../../releases)**.
2. Jalankan `DCRustSetup.exe` dan pilih opsi shortcut / startup yang diinginkan.
3. Jika Windows SmartScreen menampilkan *"Windows protected your PC"* (karena binary belum di-sign sertifikat komersial), klik **More info → Run anyway**.

> **Kebutuhan Sistem:** Windows 10/11 64-bit dengan **Microsoft Edge WebView2 Runtime** (sudah terpasang bawaan di Windows 11).

### Cara 2: Silent Install / Uninstall

```powershell
# Install tanpa GUI
.\DCRustSetup.exe --silent

# Uninstall
"%LocalAppData%\DC Rust\Uninstall.exe" --uninstall
```

---

## Konfigurasi

File konfigurasi otomatis dibuat di:

- Config: `%LocalAppData%\DC Rust\config.toml`
- Custom CSS: `%LocalAppData%\DC Rust\custom.css`
- Profil Login WebView2: `%LocalAppData%\DC Rust\WebView2\`

Contoh `config.toml` default:

```toml
close_to_tray = true
efficiency_mode = true
block_telemetry = true
start_minimized = false
custom_css_enabled = true
window_width = 1280
window_height = 800
window_maximized = false
hotkey_toggle_window = "Ctrl+Shift+D"
hotkey_toggle_mute = "Ctrl+Shift+M"
hotkey_toggle_deafen = "Ctrl+Shift+U"
custom_css_path = ""
```

---

## Opsi CLI

`dc-rust.exe` menyediakan beberapa flag diagnostik & utilitas:

```text
Usage: dc-rust [OPTIONS]

Options:
  --minimized                 Start minimized to the system tray
  --autostart                 Start minimized on Windows login
  --print-default-config      Print default config.toml to stdout
  --validate-config <PATH>    Validate a config.toml file
  --check-url <URL>           Classify URL as allow, block, or external
  --check-hotkey <SPEC>       Validate and normalize a hotkey string
  -h, --help                  Print this help message
  -V, --version               Print version
```

---

## Build dari Source

### Prasyarat

- **Rust** (stable, target `x86_64-pc-windows-gnu` atau `msvc`)
- **MinGW-w64** (`windres` pada `PATH` untuk resource icon/manifest/versioninfo)
- Windows 10/11 64-bit

### Perintah Build

```powershell
.\build-release.ps1
```

Hasil build otomatis tersimpan di folder `dist\`:

- `dist\dc-rust.exe`
- `dist\WebView2Loader.dll`
- `dist\DCRustSetup.exe`

---

## Struktur Proyek

```text
.
├── assets/               # Ikon multi-resolusi (.ico, .png, .rgba), app.manifest, WebView2Loader.dll
├── setup/                # Crate installer & uninstaller native Win32 (DCRustSetup.exe)
├── spec/                 # Spesifikasi & 12 test case terverifikasi (rust-anything spec check)
├── src/
│   ├── app.rs            # Event loop tao, WebView2, system tray, global hotkeys, auto-trim
│   ├── cli.rs            # Parser argumen CLI
│   ├── config.rs         # Manajemen config.toml & custom.css
│   ├── hotkey.rs         # Parser & normalisasi ekspresi hotkey
│   ├── main.rs           # Entry point aplikasi
│   ├── platform.rs       # Win32 single-instance, EcoQoS, process-tree RAM trimmer, autostart
│   ├── scripts.rs        # Preload script: telemetry blocker, CSS injector, media pause
│   └── url_filter.rs     # Klasifikasi URL (allow / block / external)
├── build.rs              # Embed icon, manifest, dan metadata VERSIONINFO Windows
├── build-release.ps1     # Script build release lengkap + packaging dist/
└── Cargo.toml
```

---

## Catatan & Verifikasi

- Seluruh **12/12** spec case CLI, `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, dan audit `unsafe` (`// SAFETY:` comments) lulus melalui `rust-anything spec check`.
- **Keterbatasan yang diketahui:**
  - DirectX/Vulkan in-game overlay bawaan Discord Electron tidak didukung.
  - Game Activity / Rich Presence RPC lokal belum disertakan di versi `1.0.0`.
- **Lisensi:** Proyek ini dirilis di bawah [MIT License](LICENSE).
- **Disclaimer:** Proyek ini adalah wrapper desktop independen dan tidak berafiliasi dengan Discord Inc. Semua merek dagang adalah milik masing-masing pemiliknya.
