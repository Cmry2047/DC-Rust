#![windows_subsystem = "windows"]

use flate2::read::ZlibDecoder;
use std::cell::RefCell;
use std::ffi::c_void;
use std::fs;
use std::io::Read;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{Interface, PCWSTR};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, COLOR_WINDOW, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject,
    FF_DONTCARE, HBRUSH, HFONT, OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows_sys::Win32::UI::Controls::{
    BST_CHECKED, ICC_PROGRESS_CLASS, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX,
    InitCommonControlsEx, PBM_SETPOS, PBM_SETRANGE32, PROGRESS_CLASSW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CreateWindowExW,
    DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW, GetSystemMetrics,
    IDC_ARROW, IDYES, LoadCursorW, LoadIconW, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION,
    MB_ICONWARNING, MB_OK, MB_YESNO, MSG, MessageBoxW, PostQuitMessage, RegisterClassW,
    SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNORMAL, SendMessageW, SetWindowTextW, ShowWindow,
    TranslateMessage, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_SETFONT, WNDCLASSW, WS_CAPTION,
    WS_CHILD, WS_MINIMIZEBOX, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

const PAYLOAD_ZLIB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dc-rust.exe.zlib"));
const LOADER_ZLIB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/WebView2Loader.dll.zlib"));
const APP_NAME: &str = "DC Rust";
const APP_VERSION: &str = "1.0.0";
const EXE_NAME: &str = "dc-rust.exe";
const LOADER_NAME: &str = "WebView2Loader.dll";
const UNINSTALLER_NAME: &str = "Uninstall.exe";
const UNINSTALL_REG_SUBKEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\DCRust";
const RUN_REG_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const ID_CHK_DESKTOP: usize = 101;
const ID_CHK_STARTMENU: usize = 102;
const ID_CHK_AUTOSTART: usize = 103;
const ID_CHK_LAUNCH: usize = 104;
const ID_BTN_INSTALL: usize = 201;
const ID_BTN_CANCEL: usize = 202;

struct InstallOptions {
    desktop_shortcut: bool,
    start_menu_shortcut: bool,
    autostart: bool,
    launch_after: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            desktop_shortcut: true,
            start_menu_shortcut: true,
            autostart: false,
            launch_after: true,
        }
    }
}

struct UiHandles {
    chk_desktop: HWND,
    chk_startmenu: HWND,
    chk_autostart: HWND,
    chk_launch: HWND,
    status_label: HWND,
    progress_bar: HWND,
    btn_install: HWND,
    btn_cancel: HWND,
    font_title: HFONT,
    font_body: HFONT,
}

thread_local! {
    static UI: RefCell<Option<UiHandles>> = const { RefCell::new(None) };
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn msg_box(hwnd: HWND, title: &str, text: &str, flags: u32) -> i32 {
    let w_title = to_wide(title);
    let w_text = to_wide(text);
    // SAFETY: `w_title` and `w_text` are valid NUL-terminated UTF-16 buffers.
    unsafe { MessageBoxW(hwnd, w_text.as_ptr(), w_title.as_ptr(), flags) }
}

fn install_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        return PathBuf::from(local).join(APP_NAME);
    }
    PathBuf::from("C:\\Users\\Public\\DC Rust")
}

fn desktop_shortcut_path() -> Option<PathBuf> {
    std::env::var("USERPROFILE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|p| PathBuf::from(p).join("Desktop").join("DC Rust.lnk"))
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|p| {
            PathBuf::from(p)
                .join("Microsoft\\Windows\\Start Menu\\Programs")
                .join("DC Rust.lnk")
        })
}

fn is_webview2_installed() -> bool {
    let keys = [
        (
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
        (
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
    ];

    for (root, subkey) in keys {
        let wide = to_wide(subkey);
        let mut hkey: HKEY = ptr::null_mut();
        // SAFETY: `wide` is NUL-terminated UTF-16.
        let rc = unsafe { RegOpenKeyExW(root, wide.as_ptr(), 0, KEY_QUERY_VALUE, &raw mut hkey) };
        if rc == 0 {
            // SAFETY: `hkey` was opened above.
            unsafe {
                RegCloseKey(hkey);
            }
            return true;
        }
    }
    false
}

fn create_shortcut(
    lnk_path: &Path,
    target_exe: &Path,
    working_dir: &Path,
    desc: &str,
) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    // SAFETY: COM apartment initialization balanced with `CoUninitialize` below.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let result = (|| -> Result<(), String> {
        // SAFETY: Standard Windows ShellLink CLSID creation inside initialized COM apartment.
        let link: IShellLinkW = unsafe {
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(ShellLink) failed: {e}"))?
        };

        let target_w = to_wide(&target_exe.to_string_lossy());
        let dir_w = to_wide(&working_dir.to_string_lossy());
        let desc_w = to_wide(desc);
        let lnk_w = to_wide(&lnk_path.to_string_lossy());

        // SAFETY: All strings are NUL-terminated UTF-16 buffers kept alive across COM calls.
        unsafe {
            link.SetPath(PCWSTR(target_w.as_ptr()))
                .map_err(|e| format!("SetPath failed: {e}"))?;
            link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))
                .map_err(|e| format!("SetWorkingDirectory failed: {e}"))?;
            link.SetDescription(PCWSTR(desc_w.as_ptr()))
                .map_err(|e| format!("SetDescription failed: {e}"))?;
            link.SetIconLocation(PCWSTR(target_w.as_ptr()), 0)
                .map_err(|e| format!("SetIconLocation failed: {e}"))?;

            let persist: IPersistFile = link
                .cast()
                .map_err(|e| format!("QueryInterface(IPersistFile) failed: {e}"))?;
            persist
                .Save(PCWSTR(lnk_w.as_ptr()), true)
                .map_err(|e| format!("IPersistFile::Save failed: {e}"))?;
        }
        Ok(())
    })();

    // SAFETY: Matches `CoInitializeEx` above.
    unsafe {
        CoUninitialize();
    }
    result
}

fn write_reg_sz(hkey: HKEY, name: &str, value: &str) -> Result<(), String> {
    let w_name = to_wide(name);
    let w_val = to_wide(value);
    let bytes = (w_val.len() * size_of::<u16>()) as u32;
    // SAFETY: `hkey` is open with `KEY_SET_VALUE`, strings are NUL-terminated UTF-16.
    let rc = unsafe {
        RegSetValueExW(
            hkey,
            w_name.as_ptr(),
            0,
            REG_SZ,
            w_val.as_ptr().cast::<u8>(),
            bytes,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("RegSetValueExW({name}) failed ({rc})"))
    }
}

fn write_reg_dword(hkey: HKEY, name: &str, value: u32) -> Result<(), String> {
    let w_name = to_wide(name);
    // SAFETY: `hkey` is open with `KEY_SET_VALUE`, `value` is a valid `u32`.
    let rc = unsafe {
        RegSetValueExW(
            hkey,
            w_name.as_ptr(),
            0,
            REG_DWORD,
            (&raw const value).cast::<u8>(),
            size_of::<u32>() as u32,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("RegSetValueExW({name}) failed ({rc})"))
    }
}

fn register_uninstall_entry(
    dir: &Path,
    exe_path: &Path,
    uninstaller_path: &Path,
) -> Result<(), String> {
    let subkey = to_wide(UNINSTALL_REG_SUBKEY);
    let mut hkey: HKEY = ptr::null_mut();
    // SAFETY: `subkey` is NUL-terminated UTF-16.
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            ptr::null(),
            0,
            KEY_SET_VALUE,
            ptr::null(),
            &raw mut hkey,
            ptr::null_mut(),
        )
    };
    if rc != 0 {
        return Err(format!("Failed to create Uninstall registry key ({rc})"));
    }

    let raw_kb: u32 = env!("DC_RUST_RAW_KB").parse().unwrap_or(4096);
    let uninstall_cmd = format!("\"{}\" --uninstall", uninstaller_path.display());

    let res = (|| {
        write_reg_sz(hkey, "DisplayName", APP_NAME)?;
        write_reg_sz(hkey, "DisplayVersion", APP_VERSION)?;
        write_reg_sz(hkey, "Publisher", "DC Rust")?;
        write_reg_sz(hkey, "DisplayIcon", &exe_path.to_string_lossy())?;
        write_reg_sz(hkey, "InstallLocation", &dir.to_string_lossy())?;
        write_reg_sz(hkey, "UninstallString", &uninstall_cmd)?;
        write_reg_dword(hkey, "EstimatedSize", raw_kb)?;
        write_reg_dword(hkey, "NoModify", 1)?;
        write_reg_dword(hkey, "NoRepair", 1)?;
        Ok(())
    })();

    // SAFETY: `hkey` was opened above.
    unsafe {
        RegCloseKey(hkey);
    }
    res
}

fn set_autostart_registry(exe_path: &Path, enabled: bool) {
    let subkey = to_wide(RUN_REG_SUBKEY);
    let mut hkey: HKEY = ptr::null_mut();
    // SAFETY: `subkey` is NUL-terminated UTF-16.
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            ptr::null(),
            0,
            KEY_SET_VALUE,
            ptr::null(),
            &raw mut hkey,
            ptr::null_mut(),
        )
    };
    if rc != 0 {
        return;
    }

    if enabled {
        let cmd = format!("\"{}\" --autostart", exe_path.display());
        let _ = write_reg_sz(hkey, APP_NAME, &cmd);
    } else {
        let name = to_wide(APP_NAME);
        // SAFETY: `hkey` is open with `KEY_SET_VALUE`.
        unsafe {
            RegDeleteValueW(hkey, name.as_ptr());
        }
    }

    // SAFETY: `hkey` was opened above.
    unsafe {
        RegCloseKey(hkey);
    }
}

fn stop_running_dc_rust() {
    let _ = Command::new("taskkill")
        .args(["/IM", EXE_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn update_ui_progress(status: &str, pct: i32) {
    UI.with(|cell| {
        if let Some(ref ui) = *cell.borrow() {
            let w_status = to_wide(status);
            // SAFETY: Called on the UI thread with valid control HWNDs.
            unsafe {
                SetWindowTextW(ui.status_label, w_status.as_ptr());
                SendMessageW(ui.progress_bar, PBM_SETPOS, pct as WPARAM, 0);
            }
        }
    });
}

fn perform_install(opts: &InstallOptions, gui_mode: bool) -> Result<PathBuf, String> {
    if gui_mode {
        update_ui_progress("Menyiapkan folder instalasi...", 15);
    }
    let dir = install_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder {}: {e}", dir.display()))?;

    stop_running_dc_rust();

    if gui_mode {
        update_ui_progress("Mengekstrak dc-rust.exe & WebView2Loader.dll...", 40);
    }
    let mut decoder = ZlibDecoder::new(PAYLOAD_ZLIB);
    let mut exe_bytes = Vec::new();
    decoder
        .read_to_end(&mut exe_bytes)
        .map_err(|e| format!("Gagal mendekompresi payload: {e}"))?;

    let exe_path = dir.join(EXE_NAME);
    fs::write(&exe_path, &exe_bytes)
        .map_err(|e| format!("Gagal menulis {}: {e}", exe_path.display()))?;

    let mut loader_decoder = ZlibDecoder::new(LOADER_ZLIB);
    let mut loader_bytes = Vec::new();
    loader_decoder
        .read_to_end(&mut loader_bytes)
        .map_err(|e| format!("Gagal mendekompresi {LOADER_NAME}: {e}"))?;

    let loader_path = dir.join(LOADER_NAME);
    fs::write(&loader_path, &loader_bytes)
        .map_err(|e| format!("Gagal menulis {}: {e}", loader_path.display()))?;

    if gui_mode {
        update_ui_progress("Menyalin uninstaller & mendaftarkan aplikasi...", 65);
    }
    let uninstaller_path = dir.join(UNINSTALLER_NAME);
    if let Ok(current) = std::env::current_exe()
        && current != uninstaller_path
    {
        let _ = fs::copy(&current, &uninstaller_path);
    }

    register_uninstall_entry(&dir, &exe_path, &uninstaller_path)?;
    set_autostart_registry(&exe_path, opts.autostart);

    if gui_mode {
        update_ui_progress("Membuat shortcut Windows...", 85);
    }
    if opts.desktop_shortcut
        && let Some(lnk) = desktop_shortcut_path()
    {
        let _ = create_shortcut(
            &lnk,
            &exe_path,
            &dir,
            "DC Rust - Lightweight Discord Client",
        );
    }
    if opts.start_menu_shortcut
        && let Some(lnk) = start_menu_shortcut_path()
    {
        let _ = create_shortcut(
            &lnk,
            &exe_path,
            &dir,
            "DC Rust - Lightweight Discord Client",
        );
    }

    if gui_mode {
        update_ui_progress("Instalasi selesai!", 100);
    }

    if opts.launch_after {
        let verb = to_wide("open");
        let target = to_wide(&exe_path.to_string_lossy());
        // SAFETY: `verb` and `target` are NUL-terminated UTF-16 buffers.
        unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    Ok(exe_path)
}

fn perform_uninstall(silent: bool) {
    if !silent {
        let ans = msg_box(
            ptr::null_mut(),
            "Uninstall DC Rust",
            "Apakah Anda yakin ingin menghapus DC Rust dari komputer ini?",
            MB_YESNO | MB_ICONQUESTION,
        );
        if ans != IDYES {
            return;
        }
    }

    stop_running_dc_rust();

    if let Some(lnk) = desktop_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }
    if let Some(lnk) = start_menu_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }

    // Remove startup entry & Uninstall registry key
    set_autostart_registry(Path::new(""), false);
    let uninstall_key = to_wide(UNINSTALL_REG_SUBKEY);
    // SAFETY: `uninstall_key` is NUL-terminated UTF-16.
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, uninstall_key.as_ptr());
    }

    let dir = install_dir();
    let _ = fs::remove_file(dir.join(EXE_NAME));
    let _ = fs::remove_file(dir.join(LOADER_NAME));

    if !silent {
        let remove_data = msg_box(
            ptr::null_mut(),
            "Uninstall DC Rust",
            "Hapus juga data profil login, config.toml, dan custom.css di %LocalAppData%\\DC Rust?",
            MB_YESNO | MB_ICONQUESTION,
        );
        if remove_data == IDYES {
            let _ = fs::remove_dir_all(dir.join("WebView2"));
            let _ = fs::remove_file(dir.join("config.toml"));
            let _ = fs::remove_file(dir.join("custom.css"));
        }
        msg_box(
            ptr::null_mut(),
            "Uninstall DC Rust",
            "DC Rust berhasil dihapus.",
            MB_OK | MB_ICONINFORMATION,
        );
    }

    // Schedule self-deletion of Uninstall.exe if running from install directory
    if let Ok(current) = std::env::current_exe()
        && current.starts_with(&dir)
    {
        let script = format!(
            "ping 127.0.0.1 -n 2 >nul & del /f /q \"{}\" & rmdir \"{}\" 2>nul",
            current.display(),
            dir.display()
        );
        let _ = Command::new("cmd")
            .args(["/C", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

fn set_font(hwnd: HWND, font: HFONT) {
    // SAFETY: Standard `WM_SETFONT` message to a valid child control HWND.
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
    }
}

fn is_checked(hwnd: HWND) -> bool {
    // SAFETY: Standard `BM_GETCHECK` query on a checkbox HWND.
    unsafe { SendMessageW(hwnd, BM_GETCHECK, 0, 0) as u32 == BST_CHECKED }
}

// SAFETY: Standard Win32 window procedure callback invoked by Windows on the UI thread
// for messages targeting our registered setup window class.
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            // SAFETY: Called on main UI thread during window creation.
            unsafe {
                let hinst = GetModuleHandleW(ptr::null());
                let font_name = to_wide("Segoe UI");
                let font_title = CreateFontW(
                    -22,
                    0,
                    0,
                    0,
                    700,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.into(),
                    OUT_DEFAULT_PRECIS.into(),
                    0,
                    CLEARTYPE_QUALITY.into(),
                    (DEFAULT_PITCH | FF_DONTCARE) as u32,
                    font_name.as_ptr(),
                );
                let font_body = CreateFontW(
                    -14,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.into(),
                    OUT_DEFAULT_PRECIS.into(),
                    0,
                    CLEARTYPE_QUALITY.into(),
                    (DEFAULT_PITCH | FF_DONTCARE) as u32,
                    font_name.as_ptr(),
                );

                let cls_static = to_wide("STATIC");
                let cls_button = to_wide("BUTTON");

                let title_lbl = CreateWindowExW(
                    0,
                    cls_static.as_ptr(),
                    to_wide("DC Rust Setup v1.0.0").as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    24,
                    18,
                    410,
                    30,
                    hwnd,
                    ptr::null_mut(),
                    hinst,
                    ptr::null(),
                );
                set_font(title_lbl, font_title);

                let subtitle = format!(
                    "Discord client ringan berbasis Rust + WebView2\nFolder tujuan: {}",
                    install_dir().display()
                );
                let sub_lbl = CreateWindowExW(
                    0,
                    cls_static.as_ptr(),
                    to_wide(&subtitle).as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    24,
                    54,
                    420,
                    38,
                    hwnd,
                    ptr::null_mut(),
                    hinst,
                    ptr::null(),
                );
                set_font(sub_lbl, font_body);

                let chk_desktop = CreateWindowExW(
                    0,
                    cls_button.as_ptr(),
                    to_wide("Buat shortcut di Desktop").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    24,
                    104,
                    380,
                    22,
                    hwnd,
                    ID_CHK_DESKTOP as *mut c_void,
                    hinst,
                    ptr::null(),
                );
                set_font(chk_desktop, font_body);
                SendMessageW(chk_desktop, BM_SETCHECK, BST_CHECKED as WPARAM, 0);

                let chk_startmenu = CreateWindowExW(
                    0,
                    cls_button.as_ptr(),
                    to_wide("Buat shortcut di Start Menu").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    24,
                    132,
                    380,
                    22,
                    hwnd,
                    ID_CHK_STARTMENU as *mut c_void,
                    hinst,
                    ptr::null(),
                );
                set_font(chk_startmenu, font_body);
                SendMessageW(chk_startmenu, BM_SETCHECK, BST_CHECKED as WPARAM, 0);

                let chk_autostart = CreateWindowExW(
                    0,
                    cls_button.as_ptr(),
                    to_wide("Jalankan otomatis saat Windows startup (di System Tray)").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    24,
                    160,
                    410,
                    22,
                    hwnd,
                    ID_CHK_AUTOSTART as *mut c_void,
                    hinst,
                    ptr::null(),
                );
                set_font(chk_autostart, font_body);

                let chk_launch = CreateWindowExW(
                    0,
                    cls_button.as_ptr(),
                    to_wide("Jalankan DC Rust setelah instalasi selesai").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    24,
                    188,
                    380,
                    22,
                    hwnd,
                    ID_CHK_LAUNCH as *mut c_void,
                    hinst,
                    ptr::null(),
                );
                set_font(chk_launch, font_body);
                SendMessageW(chk_launch, BM_SETCHECK, BST_CHECKED as WPARAM, 0);

                let status_label = CreateWindowExW(
                    0,
                    cls_static.as_ptr(),
                    to_wide("Siap memasang DC Rust tanpa hak administrator.").as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    24,
                    224,
                    420,
                    20,
                    hwnd,
                    ptr::null_mut(),
                    hinst,
                    ptr::null(),
                );
                set_font(status_label, font_body);

                let progress_bar = CreateWindowExW(
                    0,
                    PROGRESS_CLASSW,
                    ptr::null(),
                    WS_CHILD | WS_VISIBLE,
                    24,
                    250,
                    412,
                    18,
                    hwnd,
                    ptr::null_mut(),
                    hinst,
                    ptr::null(),
                );
                SendMessageW(progress_bar, PBM_SETRANGE32, 0, 100);

                let btn_install = CreateWindowExW(
                    0,
                    cls_button.as_ptr(),
                    to_wide("Install DC Rust").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
                    216,
                    286,
                    124,
                    32,
                    hwnd,
                    ID_BTN_INSTALL as *mut c_void,
                    hinst,
                    ptr::null(),
                );
                set_font(btn_install, font_body);

                let btn_cancel = CreateWindowExW(
                    0,
                    cls_button.as_ptr(),
                    to_wide("Batal").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
                    348,
                    286,
                    88,
                    32,
                    hwnd,
                    ID_BTN_CANCEL as *mut c_void,
                    hinst,
                    ptr::null(),
                );
                set_font(btn_cancel, font_body);

                UI.with(|cell| {
                    *cell.borrow_mut() = Some(UiHandles {
                        chk_desktop,
                        chk_startmenu,
                        chk_autostart,
                        chk_launch,
                        status_label,
                        progress_bar,
                        btn_install,
                        btn_cancel,
                        font_title,
                        font_body,
                    });
                });
            }
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xffff;
            if id == ID_BTN_CANCEL {
                // SAFETY: `hwnd` is the main window handle.
                unsafe {
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            if id == ID_BTN_INSTALL {
                if !is_webview2_installed() {
                    msg_box(
                        hwnd,
                        "WebView2 Runtime Diperlukan",
                        "Microsoft Edge WebView2 Runtime belum terpasang di Windows ini.\nInstalasi tetap bisa dilanjutkan, tetapi pastikan WebView2 Runtime terpasang agar DC Rust dapat berjalan.",
                        MB_OK | MB_ICONWARNING,
                    );
                }
                let opts = UI.with(|cell| {
                    if let Some(ref ui) = *cell.borrow() {
                        // SAFETY: Disabling buttons on UI thread during install.
                        unsafe {
                            EnableWindow(ui.btn_install, 0);
                            EnableWindow(ui.btn_cancel, 0);
                        }
                        InstallOptions {
                            desktop_shortcut: is_checked(ui.chk_desktop),
                            start_menu_shortcut: is_checked(ui.chk_startmenu),
                            autostart: is_checked(ui.chk_autostart),
                            launch_after: is_checked(ui.chk_launch),
                        }
                    } else {
                        InstallOptions::default()
                    }
                });

                match perform_install(&opts, true) {
                    Ok(exe_path) => {
                        msg_box(
                            hwnd,
                            "DC Rust Terpasang",
                            &format!(
                                "DC Rust berhasil dipasang di:\n{}\n\nShortcut telah dibuat dan aplikasi dapat di-uninstall kapan saja melalui Windows Settings > Installed Apps.",
                                exe_path.display()
                            ),
                            MB_OK | MB_ICONINFORMATION,
                        );
                        // SAFETY: Close setup window after completion.
                        unsafe {
                            DestroyWindow(hwnd);
                        }
                    }
                    Err(err) => {
                        msg_box(hwnd, "Gagal Memasang DC Rust", &err, MB_OK | MB_ICONERROR);
                        UI.with(|cell| {
                            if let Some(ref ui) = *cell.borrow() {
                                // SAFETY: Re-enable buttons on failure on UI thread.
                                unsafe {
                                    EnableWindow(ui.btn_install, 1);
                                    EnableWindow(ui.btn_cancel, 1);
                                }
                            }
                        });
                    }
                }
                return 0;
            }
            // SAFETY: Default window processing.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DESTROY => {
            UI.with(|cell| {
                if let Some(ui) = cell.borrow_mut().take() {
                    // SAFETY: Clean up GDI font handles created in `WM_CREATE`.
                    unsafe {
                        DeleteObject(ui.font_title);
                        DeleteObject(ui.font_body);
                    }
                }
            });
            // SAFETY: Exit the Win32 message loop cleanly.
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => {
            // SAFETY: Forward unhandled messages to `DefWindowProcW`.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn run_gui_installer() {
    // SAFETY: Standard Win32 common controls and main window registration.
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&raw const icc);

        let hinst = GetModuleHandleW(ptr::null());
        let cls_name = to_wide("DCRustSetupWindowClass");

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: LoadIconW(hinst, ptr::without_provenance::<u16>(1)),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
            lpszMenuName: ptr::null(),
            lpszClassName: cls_name.as_ptr(),
        };
        RegisterClassW(&raw const wc);

        let win_w = 474;
        let win_h = 372;
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let pos_x = ((screen_w - win_w) / 2).max(0);
        let pos_y = ((screen_h - win_h) / 2).max(0);

        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            to_wide("DC Rust Setup").as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            pos_x,
            pos_y,
            win_w,
            win_h,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        // Apply subtle dark titlebar on Win11 dark mode if supported
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            20,
            (&raw const dark).cast::<c_void>(),
            size_of::<i32>() as u32,
        );

        let mut rc: RECT = std::mem::zeroed();
        let _ = GetClientRect(hwnd, &raw mut rc);
        ShowWindow(hwnd, SW_SHOWNORMAL);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&raw mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let silent = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--silent") || a.eq_ignore_ascii_case("/S"));
    let uninstall = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--uninstall") || a.eq_ignore_ascii_case("/U"));

    if uninstall {
        perform_uninstall(silent);
        return;
    }

    if silent {
        let opts = InstallOptions {
            launch_after: false,
            ..InstallOptions::default()
        };
        let _ = perform_install(&opts, false);
        return;
    }

    run_gui_installer();
}
