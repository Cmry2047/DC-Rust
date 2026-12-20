use std::collections::{HashSet, VecDeque};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, GetCurrentProcessId, OpenProcess,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    PROCESS_SET_QUOTA, ProcessPowerThrottling, SetProcessInformation,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
};

const MUTEX_NAME: &str = "Local\\DCRust_SingleInstance_Mutex_v1";
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "DC Rust";

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` is a valid mutex handle returned by `CreateMutexW`
            // and is closed exactly once when `SingleInstanceGuard` is dropped.
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

pub enum InstanceState {
    Primary(SingleInstanceGuard),
    AlreadyRunning,
}

/// Acquires the single-instance mutex; if already running, wakes the existing window.
pub fn acquire_single_instance(window_title: &str) -> InstanceState {
    let wide_name = to_wide_null(MUTEX_NAME);
    // SAFETY: `wide_name` is a valid NUL-terminated UTF-16 string and null attributes
    // request default security descriptor from `CreateMutexW`.
    let handle = unsafe { CreateMutexW(ptr::null(), 0, wide_name.as_ptr()) };
    if handle.is_null() {
        return InstanceState::Primary(SingleInstanceGuard {
            handle: ptr::null_mut(),
        });
    }

    // SAFETY: `GetLastError` is thread-local and safe to query immediately after `CreateMutexW`.
    let err = unsafe { GetLastError() };
    if err == ERROR_ALREADY_EXISTS {
        // SAFETY: `handle` is a valid non-null handle owned by this call.
        unsafe {
            CloseHandle(handle);
        }
        wake_existing_window(window_title);
        return InstanceState::AlreadyRunning;
    }

    InstanceState::Primary(SingleInstanceGuard { handle })
}

fn wake_existing_window(window_title: &str) {
    let wide_title = to_wide_null(window_title);
    // SAFETY: `wide_title` is a valid NUL-terminated UTF-16 string; `FindWindowW` returns
    // null if no matching top-level window exists.
    let hwnd: HWND = unsafe { FindWindowW(ptr::null(), wide_title.as_ptr()) };
    if !hwnd.is_null() {
        // SAFETY: `hwnd` is a non-null top-level window handle returned by `FindWindowW`.
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

/// Enables Windows 10/11 dark titlebar on the given HWND.
pub fn enable_dark_titlebar(hwnd_raw: isize) {
    let hwnd = hwnd_raw as HWND;
    if hwnd.is_null() {
        return;
    }
    let enabled: i32 = 1;
    // Attribute 20 = DWMWA_USE_IMMERSIVE_DARK_MODE (Win10 20H1+ & Win11), 19 = older Win10.
    for attr in [20u32, 19u32] {
        // SAFETY: `hwnd` is a valid window handle and `enabled` points to a valid `i32`
        // matching `size_of::<i32>()` bytes.
        let hr = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attr,
                (&raw const enabled).cast::<c_void>(),
                size_of::<i32>() as u32,
            )
        };
        if hr == 0 {
            break;
        }
    }
}

/// Collects all descendant process IDs rooted at the given root PIDs (e.g., current process
/// and WebView2's `BrowserProcessId`) so RAM trimming and EcoQoS cover the full WebView2 tree.
fn collect_process_tree(roots: &[u32]) -> Vec<u32> {
    // SAFETY: `TH32CS_SNAPPROCESS` with PID 0 captures a read-only process snapshot.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return roots.to_vec();
    }

    let mut pairs: Vec<(u32, u32)> = Vec::new();
    // SAFETY: `PROCESSENTRY32W` is a plain Win32 C struct whose `dwSize` is initialized below.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

    // SAFETY: `snap` is a valid snapshot handle and `entry.dwSize` is set.
    if unsafe { Process32FirstW(snap, &raw mut entry) } != 0 {
        loop {
            pairs.push((entry.th32ProcessID, entry.th32ParentProcessID));
            // SAFETY: Continuing enumeration on the valid `snap` handle.
            if unsafe { Process32NextW(snap, &raw mut entry) } == 0 {
                break;
            }
        }
    }

    // SAFETY: `snap` was returned by `CreateToolhelp32Snapshot` above.
    unsafe {
        CloseHandle(snap);
    }

    let mut seen: HashSet<u32> = HashSet::new();
    let mut queue: VecDeque<u32> = VecDeque::new();
    for &root in roots {
        if root != 0 && seen.insert(root) {
            queue.push_back(root);
        }
    }

    while let Some(parent) = queue.pop_front() {
        for &(pid, ppid) in &pairs {
            if ppid == parent && seen.insert(pid) {
                queue.push_back(pid);
            }
        }
    }

    seen.into_iter().collect()
}

fn apply_efficiency_to_handle(handle: HANDLE, enabled: bool) {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if enabled {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
    };
    // SAFETY: `handle` is a valid process handle with `PROCESS_SET_INFORMATION`,
    // and `state` has exact size `size_of::<PROCESS_POWER_THROTTLING_STATE>()`.
    unsafe {
        SetProcessInformation(
            handle,
            ProcessPowerThrottling,
            (&raw const state).cast::<c_void>(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

/// Toggles Windows 11 Efficiency Mode (EcoQoS) for DC Rust and all child WebView2 processes.
pub fn set_efficiency_mode_tree(browser_pid: Option<u32>, enabled: bool) {
    // SAFETY: `GetCurrentProcess` returns a valid pseudo-handle for the current process.
    let self_handle = unsafe { GetCurrentProcess() };
    apply_efficiency_to_handle(self_handle, enabled);

    // SAFETY: `GetCurrentProcessId` has no preconditions.
    let self_pid = unsafe { GetCurrentProcessId() };
    let mut roots = vec![self_pid];
    if let Some(bpid) = browser_pid {
        roots.push(bpid);
    }

    for pid in collect_process_tree(&roots) {
        if pid == self_pid {
            continue;
        }
        // SAFETY: Opens child process with minimal rights needed for EcoQoS; handle closed below.
        let hproc = unsafe { OpenProcess(PROCESS_SET_INFORMATION, 0, pid) };
        if !hproc.is_null() {
            apply_efficiency_to_handle(hproc, enabled);
            // SAFETY: `hproc` is a valid non-null handle opened above.
            unsafe {
                CloseHandle(hproc);
            }
        }
    }
}

/// Trims unused working-set RAM pages for DC Rust AND every child WebView2 process
/// (Manager, Renderer, GPU, Network, Audio, Storage, Crashpad).
pub fn trim_working_set_tree(browser_pid: Option<u32>) {
    // SAFETY: `GetCurrentProcess` returns a valid pseudo-handle accepted by `K32EmptyWorkingSet`.
    unsafe {
        K32EmptyWorkingSet(GetCurrentProcess());
    }

    // SAFETY: `GetCurrentProcessId` has no preconditions.
    let self_pid = unsafe { GetCurrentProcessId() };
    let mut roots = vec![self_pid];
    if let Some(bpid) = browser_pid {
        roots.push(bpid);
    }

    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA;
    for pid in collect_process_tree(&roots) {
        if pid == self_pid {
            continue;
        }
        // SAFETY: Opens child WebView2 process with quota/query rights; handle closed below.
        let hproc = unsafe { OpenProcess(access, 0, pid) };
        if !hproc.is_null() {
            // SAFETY: `hproc` is a valid non-null handle with `PROCESS_SET_QUOTA`.
            unsafe {
                K32EmptyWorkingSet(hproc);
                CloseHandle(hproc);
            }
        }
    }
}

/// Checks whether DC Rust is registered in HKCU Windows startup Run key.
pub fn is_autostart_enabled() -> bool {
    let subkey = to_wide_null(RUN_SUBKEY);
    let value_name = to_wide_null(RUN_VALUE_NAME);
    let mut hkey: HKEY = ptr::null_mut();

    // SAFETY: `subkey` is NUL-terminated UTF-16 and `hkey` receives the opened handle on success.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &raw mut hkey,
        )
    };
    if status != 0 {
        return false;
    }

    let mut data_len: u32 = 0;
    // SAFETY: `hkey` is an open registry key and `value_name` is NUL-terminated UTF-16;
    // passing null data buffer queries existence/size only.
    let exists = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut data_len,
        ) == 0
    };

    // SAFETY: `hkey` was opened by `RegOpenKeyExW` above.
    unsafe {
        RegCloseKey(hkey);
    }
    exists
}

/// Enables or disables DC Rust startup with Windows (HKCU Run key, no admin required).
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let subkey = to_wide_null(RUN_SUBKEY);
    let value_name = to_wide_null(RUN_VALUE_NAME);
    let mut hkey: HKEY = ptr::null_mut();

    // SAFETY: `subkey` is NUL-terminated UTF-16; `RegCreateKeyExW` creates or opens HKCU Run.
    let status = unsafe {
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
    if status != 0 {
        return Err(format!("failed to open startup registry key ({status})"));
    }

    let result = if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("failed to locate current executable: {e}"))?;
        let command = format!("\"{}\" --autostart", exe.display());
        let wide_cmd = to_wide_null(&command);
        let byte_len = (wide_cmd.len() * size_of::<u16>()) as u32;
        // SAFETY: `hkey` is open with `KEY_SET_VALUE`, `value_name` and `wide_cmd` are valid
        // NUL-terminated UTF-16 buffers, and `byte_len` matches `wide_cmd`'s exact byte size.
        let rc = unsafe {
            RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                wide_cmd.as_ptr().cast::<u8>(),
                byte_len,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(format!("failed to write startup registry value ({rc})"))
        }
    } else {
        // SAFETY: `hkey` is open with `KEY_SET_VALUE` and `value_name` is NUL-terminated UTF-16.
        let rc = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
        if rc == 0 || rc == 2 {
            Ok(())
        } else {
            Err(format!("failed to delete startup registry value ({rc})"))
        }
    };

    // SAFETY: `hkey` was opened by `RegCreateKeyExW` above.
    unsafe {
        RegCloseKey(hkey);
    }
    result
}

/// Opens a URL, file, or directory using the Windows shell (default browser/editor/Explorer).
pub fn open_external(target: &str) {
    let verb = to_wide_null("open");
    let wide_target = to_wide_null(target);
    // SAFETY: `verb` and `wide_target` are valid NUL-terminated UTF-16 strings.
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            wide_target.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Sets aggressive low-memory WebView2 browser arguments before creating the WebView2 environment.
/// Eliminates the heavy GPU process (~170 MB), caps V8 old-space heap, limits renderer/cache sizes,
/// and disables unused Edge background services.
pub fn configure_webview2_env() {
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_some() {
        return;
    }
    let flags = concat!(
        "--disable-gpu ",
        "--disable-gpu-compositing ",
        "--disable-gpu-shader-disk-cache ",
        "--js-flags=\"--max-old-space-size=160 --optimize-for-size\" ",
        "--renderer-process-limit=1 ",
        "--process-per-site ",
        "--disk-cache-size=20971520 ",
        "--media-cache-size=10485760 ",
        "--autoplay-policy=no-user-gesture-required ",
        "--disable-extensions ",
        "--disable-background-networking ",
        "--disable-sync ",
        "--disable-translate ",
        "--disable-component-update ",
        "--disable-default-apps ",
        "--disable-speech-api ",
        "--disable-spell-checking ",
        "--disable-breakpad ",
        "--disable-crash-reporter ",
        "--no-pings ",
        "--disable-domain-reliability ",
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,msEdgeLLM,Translate,OptimizationHints,MediaRouter,DialMediaRouteProvider,InterestFeedContentSuggestions,AutofillServerCommunication,BackForwardCache,HeavyAdIntervention"
    );
    // SAFETY: Called once during single-threaded startup before spawning any worker threads
    // or initializing WebView2.
    unsafe {
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", flags);
    }
}
