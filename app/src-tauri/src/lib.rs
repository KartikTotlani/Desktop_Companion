use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    menu::{Menu, MenuItem, Submenu},
    tray::TrayIconBuilder,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
    Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW},
    System::{
        Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
            REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
            RegSetValueExW,
        },
        Threading::GetCurrentProcessId,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetClassNameW, GetPropW, GetWindowLongPtrW, GetWindowRect,
        GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, RemovePropW,
        SW_HIDE, SW_SHOWNOACTIVATE, SetPropW, ShowWindow, ShowWindowAsync, WS_EX_TOOLWINDOW,
    },
};

/// Global event telling the frontend whether Nova's window is visible (payload: bool),
/// so the animation can pause while hidden.
const VISIBILITY_EVENT: &str = "nova-visibility";
const POWER_EVENT: &str = "nova-power";
const POWER_TIMEOUT: Duration = Duration::from_secs(15);
const WEB_TIMEOUT: Duration = Duration::from_millis(2500);
const TETHER_TIMEOUT: Duration = Duration::from_millis(2800);

fn write_startup_log(message: &str) {
    let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let directory = PathBuf::from(local_app_data).join("NOVA").join("logs");
    if fs::create_dir_all(&directory).is_err() {
        return;
    }
    let path = directory.join("startup.log");
    if fs::metadata(&path).is_ok_and(|metadata| metadata.len() > 512 * 1024) {
        let _ = fs::remove_file(&path);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {message}", diagnostic_timestamp());
    }
}

fn diagnostic_timestamp() -> String {
    // A monotonic timestamp is enough to order startup diagnostics and avoids
    // adding a date/time dependency to the shipped app.
    format!(
        "[{} ms]",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or_default()
    )
}

#[derive(Default)]
struct PowerState {
    active: Mutex<Option<String>>,
    generation: AtomicU64,
    mask: Mutex<DesktopMaskSettings>,
    tether_segments: Mutex<HashMap<String, TetherSegment>>,
    cast_segments: Mutex<HashMap<String, TetherSegment>>,
}

#[derive(Clone, serde::Serialize)]
struct TetherSegment {
    from_x: f64,
    from_y: f64,
    to_x: f64,
    to_y: f64,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct DesktopMaskSettings {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    style: String,
}

impl Default for DesktopMaskSettings {
    fn default() -> Self {
        Self {
            x: 0.2,
            y: 0.15,
            width: 0.6,
            height: 0.7,
            style: "frost".into(),
        }
    }
}

#[derive(Default)]
struct MaskState {
    hidden: Mutex<Vec<HiddenWindowRecord>>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct DesktopWorldSettings {
    scene: String,
    ambient: bool,
    layer: String,
}

impl Default for DesktopWorldSettings {
    fn default() -> Self {
        Self {
            scene: "paris".into(),
            ambient: true,
            layer: "stars".into(),
        }
    }
}

#[derive(Default)]
struct DesktopWorldState {
    settings: Mutex<DesktopWorldSettings>,
}

const WORLD_EVENT: &str = "nova-world-settings";

fn is_window_manager(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "window-mask" {
        Ok(())
    } else {
        Err("This action is only available in NOVA's window controls.".into())
    }
}

fn is_settings(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "settings" {
        Ok(())
    } else {
        Err("This action is only available in NOVA Settings.".into())
    }
}

#[tauri::command]
fn quit_app(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Only the NOVA companion can quit the application.".into());
    }
    restore_hidden_windows_logged(&app);
    app.exit(0);
    Ok(())
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct WindowSettings {
    position: Option<(i32, i32)>,
}

#[derive(Default)]
struct PositionSaveState {
    generation: AtomicU64,
}

fn window_settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("settings.json"))
}

fn save_main_position(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(position) = window.outer_position() else {
        return;
    };
    let Ok(path) = window_settings_path(app) else {
        return;
    };
    let mut settings = fs::read_to_string(&path)
        .ok()
        .and_then(|data| serde_json::from_str::<WindowSettings>(&data).ok())
        .unwrap_or_default();
    settings.position = Some((position.x, position.y));
    if let Ok(encoded) = serde_json::to_vec(&settings) {
        let _ = fs::write(path, encoded);
    }
}

fn restore_main_position(app: &AppHandle) {
    let Ok(path) = window_settings_path(app) else {
        return;
    };
    let Some(position) = fs::read_to_string(path)
        .ok()
        .and_then(|data| serde_json::from_str::<WindowSettings>(&data).ok())
        .and_then(|settings| settings.position)
    else {
        return;
    };
    if let Some(window) = app.get_webview_window("main") {
        let bounded = app
            .available_monitors()
            .ok()
            .and_then(|monitors| {
                let window_size = window.outer_size().ok()?;
                let monitor = monitors.iter().min_by_key(|monitor| {
                    let origin = monitor.position();
                    let size = monitor.size();
                    let right = origin.x.saturating_add(size.width as i32);
                    let bottom = origin.y.saturating_add(size.height as i32);
                    let dx = if position.0 < origin.x {
                        origin.x as i64 - position.0 as i64
                    } else if position.0 > right {
                        position.0 as i64 - right as i64
                    } else {
                        0
                    };
                    let dy = if position.1 < origin.y {
                        origin.y as i64 - position.1 as i64
                    } else if position.1 > bottom {
                        position.1 as i64 - bottom as i64
                    } else {
                        0
                    };
                    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
                })?;
                let origin = monitor.position();
                let size = monitor.size();
                let max_x = origin
                    .x
                    .saturating_add(size.width.saturating_sub(window_size.width) as i32);
                let max_y = origin
                    .y
                    .saturating_add(size.height.saturating_sub(window_size.height) as i32);
                Some((
                    position.0.clamp(origin.x, max_x),
                    position.1.clamp(origin.y, max_y),
                ))
            })
            .unwrap_or(position);
        let _ = window.set_position(tauri::PhysicalPosition::new(bounded.0, bounded.1));
    }
}

#[cfg(windows)]
fn startup_enabled() -> Result<bool, String> {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let name: Vec<u16> = "NOVA\0".encode_utf16().collect();
    let mut key: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        )
    };
    if status != 0 {
        return Ok(false);
    }
    let mut value_type = 0;
    let status = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            &mut value_type,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    unsafe { RegCloseKey(key) };
    Ok(status == 0 && value_type == REG_SZ)
}

#[cfg(not(windows))]
fn startup_enabled() -> Result<bool, String> {
    Ok(false)
}

#[cfg(windows)]
fn write_startup_entry(enabled: bool) -> Result<(), String> {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let name: Vec<u16> = "NOVA\0".encode_utf16().collect();
    let mut key: HKEY = std::ptr::null_mut();
    if enabled {
        let result = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        };
        if result != 0 {
            return Err(format!(
                "Windows could not enable startup (registry error {result})."
            ));
        }
        let executable = std::env::current_exe().map_err(|e| e.to_string())?;
        let value: Vec<u16> = format!("\"{}\"", executable.display())
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * std::mem::size_of::<u16>()) as u32,
            )
        };
        unsafe { RegCloseKey(key) };
        if result != 0 {
            return Err(format!(
                "Windows could not save the startup choice (registry error {result})."
            ));
        }
        Ok(())
    } else {
        let result = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut key,
            )
        };
        if result != 0 {
            return Ok(());
        }
        let result = unsafe { RegDeleteValueW(key, name.as_ptr()) };
        unsafe { RegCloseKey(key) };
        if result != 0 && result != 2 {
            return Err(format!(
                "Windows could not disable startup (registry error {result})."
            ));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
fn write_startup_entry(_enabled: bool) -> Result<(), String> {
    Err("Start with Windows is available on Windows only.".into())
}

#[derive(serde::Serialize)]
struct WindowCandidate {
    id: u64,
    title: String,
    process_id: u32,
}

#[derive(Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
struct HiddenWindowRecord {
    id: u64,
    process_id: u32,
    #[serde(default)]
    recovery_marker: Option<String>,
    #[serde(default)]
    restore_confirmed: bool,
}

static RECOVERY_MARKER_COUNTER: AtomicU64 = AtomicU64::new(1);
static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[cfg(windows)]
unsafe extern "system" fn collect_window(hwnd: HWND, data: LPARAM) -> windows_sys::core::BOOL {
    // Only called synchronously by EnumWindows; data points at the live vector below.
    let windows = unsafe { &mut *(data as *mut Vec<WindowCandidate>) };
    if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
        return 1;
    }
    // Keep Explorer's desktop/taskbar, tool windows, and DWM-cloaked windows out of the list.
    let extended_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    if extended_style & WS_EX_TOOLWINDOW != 0 {
        return 1;
    }
    let mut class_name = [0u16; 128];
    let class_len =
        unsafe { GetClassNameW(hwnd, class_name.as_mut_ptr(), class_name.len() as i32) };
    if class_len > 0 {
        let class_name = String::from_utf16_lossy(&class_name[..class_len as usize]);
        if matches!(
            class_name.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return 1;
        }
    }
    let mut cloaked = 0u32;
    let dwm_result = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            &mut cloaked as *mut _ as *mut core::ffi::c_void,
            std::mem::size_of_val(&cloaked) as u32,
        )
    };
    if dwm_result == 0 && cloaked != 0 {
        return 1;
    }
    let mut process_id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
    if process_id == unsafe { GetCurrentProcessId() } {
        return 1;
    }
    let mut title = [0u16; 512];
    let length = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
    if length <= 0 {
        return 1;
    }
    let title = String::from_utf16_lossy(&title[..length as usize])
        .trim()
        .to_string();
    if !title.is_empty() {
        windows.push(WindowCandidate {
            id: hwnd as isize as u64,
            title,
            process_id,
        });
    }
    1
}

#[cfg(windows)]
fn visible_application_windows() -> Result<Vec<WindowCandidate>, String> {
    let mut windows = Vec::new();
    // EnumWindows calls collect_window synchronously and does not retain the pointer.
    let ok = unsafe { EnumWindows(Some(collect_window), &mut windows as *mut _ as LPARAM) };
    if ok == 0 {
        return Err("Windows could not list open application windows.".into());
    }
    Ok(windows)
}

#[cfg(windows)]
struct TargetWindowSearch {
    process_id: u32,
    rect: Option<RECT>,
}

#[cfg(windows)]
unsafe extern "system" fn find_process_window(hwnd: HWND, data: LPARAM) -> windows_sys::core::BOOL {
    let search = unsafe { &mut *(data as *mut TargetWindowSearch) };
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return 1;
    }
    let mut process_id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
    if process_id != search.process_id {
        return 1;
    }
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0
        || rect.right - rect.left < 80
        || rect.bottom - rect.top < 60
    {
        return 1;
    }
    search.rect = Some(rect);
    0
}

#[cfg(windows)]
fn process_window_rect(process_id: u32) -> Option<RECT> {
    let mut search = TargetWindowSearch {
        process_id,
        rect: None,
    };
    // EnumWindows is synchronous; the callback does not retain this pointer.
    unsafe { EnumWindows(Some(find_process_window), &mut search as *mut _ as LPARAM) };
    search.rect
}

#[cfg(windows)]
fn start_launcher_tether(app: &AppHandle, target: RECT) -> Result<(), String> {
    let main = app
        .get_webview_window("main")
        .ok_or("NOVA's companion window is unavailable.")?;
    if !main.is_visible().unwrap_or(false) {
        return Ok(());
    }
    let origin = main.outer_position().map_err(|e| e.to_string())?;
    let size = main.outer_size().map_err(|e| e.to_string())?;
    let from_x = origin.x as f64 + size.width as f64 * 0.5;
    let from_y = origin.y as f64 + size.height as f64 * 0.5;
    let to_x = (target.left as f64 + target.right as f64) * 0.5;
    let to_y = (target.top as f64 + target.bottom as f64) * 0.5;
    let state = app.state::<PowerState>();
    let mut segments = state
        .tether_segments
        .lock()
        .map_err(|error| error.to_string())?;
    segments.clear();
    for monitor in app.available_monitors().map_err(|e| e.to_string())? {
        let monitor_origin = monitor.position();
        let scale = monitor.scale_factor();
        segments.insert(
            monitor_label(monitor_origin.x, monitor_origin.y),
            TetherSegment {
                from_x: (from_x - monitor_origin.x as f64) / scale,
                from_y: (from_y - monitor_origin.y as f64) / scale,
                to_x: (to_x - monitor_origin.x as f64) / scale,
                to_y: (to_y - monitor_origin.y as f64) / scale,
            },
        );
    }
    drop(segments);
    start_power(app, "tether").map_err(|e| e.to_string())
}

#[cfg(windows)]
fn schedule_launcher_tether(app: AppHandle, process_id: u32) {
    thread::spawn(move || {
        for _ in 0..40 {
            if let Some(rect) = process_window_rect(process_id) {
                if let Err(error) = start_launcher_tether(&app, rect) {
                    eprintln!("Could not show app-launch tether: {error}");
                }
                return;
            }
            thread::sleep(Duration::from_millis(125));
        }
    });
}

#[cfg(windows)]
fn prepare_launcher_cast(app: &AppHandle) -> Result<(), String> {
    let main = app
        .get_webview_window("main")
        .ok_or("NOVA's companion window is unavailable.")?;
    let position = main.outer_position().map_err(|e| e.to_string())?;
    let size = main.outer_size().map_err(|e| e.to_string())?;
    let center_x = position.x as f64 + size.width as f64 * 0.5;
    let center_y = position.y as f64 + size.height as f64 * 0.5;
    let monitors = app.available_monitors().map_err(|e| e.to_string())?;
    let target = monitors
        .iter()
        .find(|monitor| {
            let origin = monitor.position();
            let size = monitor.size();
            center_x >= origin.x as f64
                && center_x < origin.x as f64 + size.width as f64
                && center_y >= origin.y as f64
                && center_y < origin.y as f64 + size.height as f64
        })
        .or_else(|| monitors.first())
        .map(|monitor| {
            let origin = monitor.position();
            let size = monitor.size();
            (
                origin.x as f64 + size.width as f64 * 0.5,
                origin.y as f64 + size.height as f64 * 0.5,
            )
        })
        .ok_or("Windows did not report any display monitors.")?;
    let state = app.state::<PowerState>();
    let mut segments = state.cast_segments.lock().map_err(|e| e.to_string())?;
    segments.clear();
    // Add the same virtual-desktop cast to every monitor canvas. Segments that
    // cross monitor boundaries are clipped naturally by each transparent overlay.
    for monitor in monitors {
        let origin = monitor.position();
        let scale = monitor.scale_factor();
        segments.insert(
            monitor_label(origin.x, origin.y),
            TetherSegment {
                from_x: (center_x - origin.x as f64) / scale,
                from_y: (center_y - origin.y as f64) / scale,
                to_x: (target.0 - origin.x as f64) / scale,
                to_y: (target.1 - origin.y as f64) / scale,
            },
        );
    }
    Ok(())
}

#[cfg(not(windows))]
fn prepare_launcher_cast(_app: &AppHandle) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
fn get_current_cast_segment(
    window: WebviewWindow,
    state: State<'_, PowerState>,
) -> Result<Option<TetherSegment>, String> {
    if !window.label().starts_with("powers-") {
        return Err("Cast data is only available in a NOVA power window.".into());
    }
    state
        .cast_segments
        .lock()
        .map(|segments| segments.get(window.label()).cloned())
        .map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn schedule_launcher_tether(_app: AppHandle, _process_id: u32) {}

fn hidden_windows_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("hidden-windows.json"))
}

fn persist_hidden_windows(app: &AppHandle, handles: &[HiddenWindowRecord]) -> Result<(), String> {
    let path = hidden_windows_path(app)?;
    let encoded = serde_json::to_vec(handles).map_err(|e| e.to_string())?;
    atomic_replace(&path, &encoded).map_err(|e| e.to_string())
}

fn atomic_replace(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("missing parent directory"))?;
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    let (temp_path, mut file) = loop {
        let id = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(".{file_name}.{}.{}.tmp", std::process::id(), id));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => break (temp_path, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let result = (|| {
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            let source: Vec<u16> = temp_path.as_os_str().encode_wide().chain(Some(0)).collect();
            let destination: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let moved = unsafe {
                MoveFileExW(
                    source.as_ptr(),
                    destination.as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            };
            if moved == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        #[cfg(not(windows))]
        fs::rename(&temp_path, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

#[cfg(windows)]
fn recovery_marker_name() -> String {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let sequence = RECOVERY_MARKER_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!(
        "NOVA.HiddenWindow.{}.{}.{}",
        std::process::id(),
        nonce,
        sequence
    )
}

#[cfg(windows)]
fn wide_marker(marker: &str) -> Vec<u16> {
    marker.encode_utf16().chain(Some(0)).collect()
}

#[cfg(windows)]
fn marker_matches(hwnd: HWND, marker: &str) -> bool {
    let name = wide_marker(marker);
    unsafe { GetPropW(hwnd, name.as_ptr()) == 1usize as _ }
}

#[cfg(windows)]
fn window_is_expected(hwnd: HWND, process_id: u32) -> bool {
    if unsafe { IsWindow(hwnd) } == 0 {
        return false;
    }
    let mut actual_process_id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut actual_process_id) };
    actual_process_id == process_id
}

#[cfg(windows)]
fn remove_recovery_marker(
    hwnd: HWND,
    process_id: u32,
    marker: &str,
    require_visible: bool,
) -> Result<(), String> {
    let name = wide_marker(marker);
    if unsafe { IsWindow(hwnd) } == 0 {
        return Err("The window closed before NOVA could clean up its recovery marker.".into());
    }
    let mut actual_process_id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut actual_process_id) };
    if actual_process_id != process_id || !marker_matches(hwnd, marker) {
        return Err(
            "The window identity changed before NOVA could clean up its recovery marker.".into(),
        );
    }
    if require_visible && unsafe { IsWindowVisible(hwnd) } == 0 {
        return Err("NOVA kept the recovery record because the window is not visible.".into());
    }

    // Win32 provides no atomic identity-check-and-property-removal operation.
    // Keep the preflight immediately adjacent to this call and verify the same
    // process and marker state immediately afterward.
    let removed = unsafe { RemovePropW(hwnd, name.as_ptr()) };
    if removed != 1usize as _ {
        return Err("Windows did not confirm removal of NOVA's recovery marker.".into());
    }
    if unsafe { IsWindow(hwnd) } == 0 {
        return Err("The window closed while NOVA was cleaning up its recovery marker.".into());
    }
    let mut actual_process_id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut actual_process_id) };
    let identity_matches = unsafe { IsWindow(hwnd) } != 0 && actual_process_id == process_id;
    let marker_absent = unsafe { GetPropW(hwnd, name.as_ptr()) }.is_null();
    let visible = !require_visible || unsafe { IsWindowVisible(hwnd) } != 0;
    if !marker_cleanup_verified(
        removed == 1usize as _,
        identity_matches,
        marker_absent,
        visible,
    ) {
        return Err(
            "NOVA could not verify recovery-marker cleanup for the same visible window.".into(),
        );
    }
    Ok(())
}

fn marker_cleanup_verified(
    remove_api_succeeded: bool,
    identity_matches: bool,
    marker_absent: bool,
    visibility_ok: bool,
) -> bool {
    remove_api_succeeded && identity_matches && marker_absent && visibility_ok
}

#[cfg(not(windows))]
fn visible_application_windows() -> Result<Vec<WindowCandidate>, String> {
    Err("Application-window masking is available on Windows only.".into())
}

#[tauri::command]
fn list_application_windows(window: WebviewWindow) -> Result<Vec<WindowCandidate>, String> {
    is_window_manager(&window)?;
    visible_application_windows()
}

#[tauri::command]
async fn hide_application_window(
    app: AppHandle,
    window: WebviewWindow,
    window_id: u64,
) -> Result<(), String> {
    is_window_manager(&window)?;
    let candidate = visible_application_windows()?
        .into_iter()
        .find(|candidate| candidate.id == window_id)
        .ok_or("That window is no longer available. Refresh the list and try again.")?;
    let dialog_app = app.clone();
    let message = format!(
        "Temporarily hide this window? NOVA will not close it, and you can restore it from the tray.\n\n{}",
        candidate.title
    );
    let confirmed = tauri::async_runtime::spawn_blocking(move || {
        dialog_app
            .dialog()
            .message(message)
            .title("Hide application window")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Hide window".into(),
                "Cancel".into(),
            ))
            .blocking_show()
    })
    .await
    .map_err(|e| e.to_string())?;
    if !confirmed {
        return Ok(());
    }

    let still_same_window = visible_application_windows()?.into_iter().any(|current| {
        current.id == window_id
            && current.title == candidate.title
            && current.process_id == candidate.process_id
    });
    if !still_same_window {
        return Err(
            "That window changed while confirmation was open. Refresh the list and try again."
                .into(),
        );
    }

    #[cfg(windows)]
    {
        let hwnd = window_id as usize as HWND;
        let record = HiddenWindowRecord {
            id: window_id,
            process_id: candidate.process_id,
            recovery_marker: Some(recovery_marker_name()),
            restore_confirmed: false,
        };
        let marker = record.recovery_marker.as_deref().unwrap();
        let state = app.state::<MaskState>();
        let mut hidden = state.hidden.lock().map_err(|e| e.to_string())?;
        let marker_name = wide_marker(&marker);
        if !window_is_expected(hwnd, candidate.process_id) || unsafe { IsWindowVisible(hwnd) } == 0
        {
            return Err(
                "That window changed while confirmation was open. Refresh the list and try again."
                    .into(),
            );
        }
        if unsafe { SetPropW(hwnd, marker_name.as_ptr(), 1usize as _) } == 0 {
            return Err("Windows could not safely mark that window for recovery.".into());
        }
        if !window_is_expected(hwnd, record.process_id)
            || !marker_matches(hwnd, marker)
            || unsafe { IsWindowVisible(hwnd) } == 0
        {
            let cleanup = remove_recovery_marker(hwnd, record.process_id, marker, true);
            return Err(match cleanup {
                Ok(()) => {
                    "That window changed while NOVA was marking it. No hide was performed.".into()
                }
                Err(error) => format!("That window changed while NOVA was marking it; {error}"),
            });
        }
        if !hidden.contains(&record) {
            let mut next = hidden.clone();
            next.push(record.clone());
            if let Err(error) = persist_hidden_windows(&app, &next) {
                let cleanup = remove_recovery_marker(hwnd, record.process_id, marker, true);
                return Err(match cleanup {
                    Ok(()) => error,
                    Err(cleanup_error) => format!("{error}; {cleanup_error}"),
                });
            }
            *hidden = next;
        }
        if !window_is_expected(hwnd, record.process_id)
            || !marker_matches(hwnd, marker)
            || unsafe { IsWindowVisible(hwnd) } == 0
        {
            return Err(
                "NOVA kept the recovery record because the window identity changed before hiding."
                    .into(),
            );
        }
        unsafe { ShowWindow(hwnd, SW_HIDE) };
        if !window_is_expected(hwnd, record.process_id) || !marker_matches(hwnd, marker) {
            return Err(
                "NOVA kept the recovery record because the window identity changed during hiding."
                    .into(),
            );
        }
        thread::sleep(Duration::from_millis(80));
        if !window_is_expected(hwnd, record.process_id) || !marker_matches(hwnd, marker) {
            return Err(
                "NOVA kept the recovery record because the window identity changed after hiding."
                    .into(),
            );
        }
        if unsafe { IsWindowVisible(hwnd) } != 0 {
            return Err(
                "Windows did not hide that application. Its recovery record is retained.".into(),
            );
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Application-window masking is available on Windows only.".into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RestoreObservation {
    Gone,
    WrongProcess,
    MarkerMismatchHidden,
    MarkerMismatchVisible,
    Hidden,
    Visible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RestoreAction {
    Discard,
    Keep,
    Show,
    Confirm,
    Cleanup,
    Complete,
}

fn recovery_action(record: &HiddenWindowRecord, observation: RestoreObservation) -> RestoreAction {
    match observation {
        RestoreObservation::Gone | RestoreObservation::WrongProcess => RestoreAction::Discard,
        RestoreObservation::MarkerMismatchVisible if record.restore_confirmed => {
            RestoreAction::Complete
        }
        RestoreObservation::MarkerMismatchVisible => RestoreAction::Discard,
        RestoreObservation::MarkerMismatchHidden => RestoreAction::Keep,
        RestoreObservation::Visible if record.recovery_marker.is_none() => RestoreAction::Discard,
        RestoreObservation::Visible if record.restore_confirmed => RestoreAction::Cleanup,
        RestoreObservation::Visible => RestoreAction::Confirm,
        RestoreObservation::Hidden if record.recovery_marker.is_some() => RestoreAction::Show,
        RestoreObservation::Hidden => RestoreAction::Keep,
    }
}

#[cfg(windows)]
fn observe_window(record: &HiddenWindowRecord) -> (HWND, RestoreObservation) {
    let hwnd = record.id as usize as HWND;
    if unsafe { IsWindow(hwnd) } == 0 {
        return (hwnd, RestoreObservation::Gone);
    }
    let mut process_id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
    if process_id != record.process_id {
        return (hwnd, RestoreObservation::WrongProcess);
    }
    let visible = unsafe { IsWindowVisible(hwnd) } != 0;
    let marker_matches = record
        .recovery_marker
        .as_deref()
        .is_none_or(|marker| marker_matches(hwnd, marker));
    let observation = if !marker_matches && visible {
        RestoreObservation::MarkerMismatchVisible
    } else if !marker_matches {
        RestoreObservation::MarkerMismatchHidden
    } else if visible {
        RestoreObservation::Visible
    } else {
        RestoreObservation::Hidden
    };
    (hwnd, observation)
}

fn restore_hidden_windows(app: &AppHandle) -> Result<usize, String> {
    let state = app.state::<MaskState>();
    let Ok(mut current) = state.hidden.lock() else {
        return Err("NOVA could not access its in-memory recovery records.".into());
    };
    let mut handles = current.clone();
    let Ok(path) = hidden_windows_path(app) else {
        return Err("NOVA could not access its recovery file location.".into());
    };
    match fs::read_to_string(&path) {
        Ok(encoded) => match serde_json::from_str::<Vec<HiddenWindowRecord>>(&encoded) {
            Ok(saved) => handles.extend(saved),
            Err(error) => return Err(format!("NOVA could not read its recovery file: {error}")),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("NOVA could not read its recovery file: {error}")),
    }
    handles.sort_by_key(|record| (record.id, record.process_id));
    handles.dedup();

    #[cfg(windows)]
    {
        let mut pending = handles.clone();
        let mut restored = 0;
        let mut unresolved = false;
        for record in handles {
            let (_hwnd, observation) = observe_window(&record);
            match recovery_action(&record, observation) {
                RestoreAction::Discard | RestoreAction::Complete => {
                    pending.retain(|saved| saved != &record);
                }
                RestoreAction::Keep => unresolved = true,
                RestoreAction::Confirm | RestoreAction::Cleanup => {
                    let mut confirmed = record.clone();
                    confirmed.restore_confirmed = true;
                    replace_recovery_record(&mut pending, &record, confirmed);
                }
                RestoreAction::Show => {
                    let (fresh_hwnd, fresh_observation) = observe_window(&record);
                    if fresh_observation != RestoreObservation::Hidden {
                        match recovery_action(&record, fresh_observation) {
                            RestoreAction::Confirm => {
                                let mut confirmed = record.clone();
                                confirmed.restore_confirmed = true;
                                replace_recovery_record(&mut pending, &record, confirmed);
                            }
                            RestoreAction::Discard | RestoreAction::Complete => {
                                pending.retain(|saved| saved != &record);
                            }
                            RestoreAction::Keep | RestoreAction::Cleanup | RestoreAction::Show => {
                                unresolved = true;
                            }
                        }
                        continue;
                    }
                    // `observe_window` checked IsWindow, PID and the property marker
                    // immediately before the action. HWND identity can still change
                    // between separate Win32 calls; see the documented limitation.
                    unsafe { ShowWindowAsync(fresh_hwnd, SW_SHOWNOACTIVATE) };
                    let immediate = observe_window(&record).1;
                    let deadline = Instant::now() + Duration::from_millis(250);
                    let mut final_observation = immediate;
                    while final_observation == RestoreObservation::Hidden
                        && Instant::now() < deadline
                    {
                        thread::sleep(Duration::from_millis(10));
                        final_observation = observe_window(&record).1;
                    }
                    match final_observation {
                        RestoreObservation::Visible => {
                            let mut confirmed = record.clone();
                            confirmed.restore_confirmed = true;
                            replace_recovery_record(&mut pending, &record, confirmed);
                            if !record.restore_confirmed {
                                restored += 1;
                            }
                        }
                        RestoreObservation::Gone | RestoreObservation::WrongProcess => {
                            pending.retain(|saved| saved != &record);
                        }
                        RestoreObservation::Hidden
                        | RestoreObservation::MarkerMismatchHidden
                        | RestoreObservation::MarkerMismatchVisible => unresolved = true,
                    }
                }
            }
        }
        if let Err(error) = persist_hidden_windows(app, &pending) {
            return Err(format!(
                "NOVA restored windows but could not update recovery records: {error}"
            ));
        }
        *current = pending.clone();

        let mut final_pending = pending.clone();
        let mut cleanup_errors = Vec::new();
        for record in pending.iter().filter(|record| record.restore_confirmed) {
            let (hwnd, observation) = observe_window(record);
            match recovery_action(record, observation) {
                RestoreAction::Cleanup => {
                    if let Some(marker) = record.recovery_marker.as_deref() {
                        match remove_recovery_marker(hwnd, record.process_id, marker, true) {
                            Ok(()) => final_pending.retain(|saved| saved != record),
                            Err(error) => {
                                unresolved = true;
                                cleanup_errors.push(error);
                            }
                        }
                    }
                }
                RestoreAction::Complete | RestoreAction::Discard => {
                    final_pending.retain(|saved| saved != record);
                }
                RestoreAction::Keep | RestoreAction::Show | RestoreAction::Confirm => {
                    unresolved = true;
                }
            }
        }
        if final_pending != pending {
            if let Err(error) = persist_hidden_windows(app, &final_pending) {
                return Err(format!(
                    "NOVA restored windows but could not finish recovery cleanup: {error}"
                ));
            }
            *current = final_pending;
        }
        if unresolved || !current.is_empty() {
            if cleanup_errors.is_empty() {
                Err("Some windows remain unresolved; NOVA retained their recovery records.".into())
            } else {
                Err(format!(
                    "{} NOVA retained the affected recovery records.",
                    cleanup_errors.join("; ")
                ))
            }
        } else {
            Ok(restored)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = handles;
        Ok(0)
    }
}

fn replace_recovery_record(
    records: &mut [HiddenWindowRecord],
    old: &HiddenWindowRecord,
    new: HiddenWindowRecord,
) {
    if let Some(record) = records.iter_mut().find(|record| *record == old) {
        *record = new;
    }
}

fn restore_hidden_windows_logged(app: &AppHandle) {
    if let Err(error) = restore_hidden_windows(app) {
        write_startup_log(&format!("Window recovery remains pending: {error}"));
    }
}

#[tauri::command]
fn restore_application_windows(app: AppHandle, window: WebviewWindow) -> Result<usize, String> {
    is_window_manager(&window)?;
    restore_hidden_windows(&app)
}

#[tauri::command]
fn is_startup_enabled(window: WebviewWindow) -> Result<bool, String> {
    is_settings(&window)?;
    startup_enabled()
}

#[tauri::command]
async fn set_startup_enabled(
    app: AppHandle,
    window: WebviewWindow,
    enabled: bool,
) -> Result<bool, String> {
    is_settings(&window)?;
    if startup_enabled()? == enabled {
        return Ok(enabled);
    }
    let message = if enabled {
        "Allow NOVA to start when you sign in to this Windows account? You can turn this off in NOVA Settings."
    } else {
        "Remove NOVA from this Windows account's startup list?"
    };
    let confirm_app = app.clone();
    let confirmed = tauri::async_runtime::spawn_blocking(move || {
        confirm_app
            .dialog()
            .message(message)
            .title("Confirm Windows startup setting")
            .kind(MessageDialogKind::Info)
            .buttons(MessageDialogButtons::OkCancelCustom(
                if enabled { "Allow" } else { "Turn off" }.into(),
                "Cancel".into(),
            ))
            .blocking_show()
    })
    .await
    .map_err(|e| e.to_string())?;
    if !confirmed {
        return startup_enabled();
    }
    write_startup_entry(enabled)?;
    startup_enabled()
}

fn is_launcher(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "launcher" {
        Ok(())
    } else {
        Err("This action is only available in NOVA's launcher window.".into())
    }
}

fn launcher_config_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("launcher.json"))
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct LauncherConfig {
    selected_app: Option<String>,
    launch_power: String,
}

impl LauncherConfig {
    fn normalized(mut self) -> Result<Self, String> {
        if self.launch_power.is_empty() {
            self.launch_power = "none".into();
        }
        if !["none", "fire", "snow", "web", "lightning"].contains(&self.launch_power.as_str()) {
            return Err("Saved launcher power is invalid. Choose a supported power again.".into());
        }
        Ok(self)
    }
}

fn read_launcher_config(app: &AppHandle) -> Result<LauncherConfig, String> {
    let path = launcher_config_path(app)?;
    let encoded = match fs::read_to_string(path) {
        Ok(encoded) => encoded,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LauncherConfig {
                launch_power: "none".into(),
                ..LauncherConfig::default()
            });
        }
        Err(error) => {
            return Err(format!(
                "NOVA's launcher settings could not be read: {error}"
            ));
        }
    };
    if let Ok(config) = serde_json::from_str::<LauncherConfig>(&encoded) {
        return config.normalized();
    }
    // Migrate the prior format, which stored only the selected path as a JSON string.
    if let Ok(selected_app) = serde_json::from_str::<String>(&encoded) {
        return Ok(LauncherConfig {
            selected_app: Some(selected_app),
            launch_power: "none".into(),
        });
    }
    Err("NOVA's launcher settings could not be read. Remove or repair launcher.json in NOVA's config folder.".into())
}

fn save_launcher_config(app: &AppHandle, config: &LauncherConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec(config).map_err(|e| e.to_string())?;
    fs::write(launcher_config_path(app)?, bytes).map_err(|e| e.to_string())
}

fn validate_selected_exe(path: &Path) -> Result<(), String> {
    let display = path.to_string_lossy();
    if display.starts_with(r"\\") || display.starts_with("//") {
        return Err("Network paths aren't supported. Choose an app stored on this PC.".into());
    }
    if !path.is_absolute() || !path.is_file() {
        return Err("Choose an existing application file stored on this PC.".into());
    }
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err("For safety, NOVA can launch .exe files only.".into());
    }
    Ok(())
}

fn stored_exe(app: &AppHandle) -> Result<PathBuf, String> {
    let selected = read_launcher_config(app)?
        .selected_app
        .ok_or("Choose an app first.")?;
    let path = PathBuf::from(selected);
    validate_selected_exe(&path)?;
    Ok(path)
}

#[tauri::command]
async fn choose_launcher_app(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<String>, String> {
    is_launcher(&window)?;
    let dialog_app = app.clone();
    let selected = tauri::async_runtime::spawn_blocking(move || {
        dialog_app
            .dialog()
            .file()
            .add_filter("Windows applications", &["exe"])
            .blocking_pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(selected) = selected else {
        return Ok(None);
    };
    let path = selected.into_path().map_err(|e| e.to_string())?;
    validate_selected_exe(&path)?;

    let shown_path = path.to_string_lossy().to_string();
    let confirm_app = app.clone();
    let confirmation_text =
        format!("Save this application for NOVA to launch on this PC?\n\n{shown_path}");
    let confirmed = tauri::async_runtime::spawn_blocking(move || {
        confirm_app
            .dialog()
            .message(confirmation_text)
            .title("Confirm app selection")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Save app".into(),
                "Cancel".into(),
            ))
            .blocking_show()
    })
    .await
    .map_err(|e| e.to_string())?;
    if !confirmed {
        return Ok(None);
    }

    let mut config = read_launcher_config(&app)?;
    config.selected_app = Some(shown_path.clone());
    save_launcher_config(&app, &config)?;
    Ok(Some(shown_path))
}

#[tauri::command]
fn get_selected_app(app: AppHandle, window: WebviewWindow) -> Result<Option<String>, String> {
    is_launcher(&window)?;
    match stored_exe(&app) {
        Ok(path) => Ok(Some(path.to_string_lossy().to_string())),
        Err(message) if message == "Choose an app first." => Ok(None),
        Err(message) => Err(message),
    }
}

#[tauri::command]
fn get_launcher_power(app: AppHandle, window: WebviewWindow) -> Result<String, String> {
    is_launcher(&window)?;
    Ok(read_launcher_config(&app)?.launch_power)
}

#[tauri::command]
fn set_launcher_power(app: AppHandle, window: WebviewWindow, power: String) -> Result<(), String> {
    is_launcher(&window)?;
    if !["none", "fire", "snow", "web", "lightning"].contains(&power.as_str()) {
        return Err("Choose a supported NOVA power.".into());
    }
    let mut config = read_launcher_config(&app)?;
    config.launch_power = power;
    save_launcher_config(&app, &config)
}

#[tauri::command]
fn clear_selected_app(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    is_launcher(&window)?;
    let mut config = read_launcher_config(&app)?;
    config.selected_app = None;
    save_launcher_config(&app, &config)
}

/// Show or hide the main window and notify the frontend. Does not take focus.
fn set_visible(app: &AppHandle, visible: bool) {
    if let Some(window) = app.get_webview_window("main") {
        let result = if visible {
            window.show()
        } else {
            window.hide()
        };
        if result.is_ok() {
            let _ = app.emit(VISIBILITY_EVENT, visible);
        }
    }
}

/// Launch the Rust-stored, local executable only, after a native OS confirmation.
#[tauri::command]
async fn launch_selected_app(app: AppHandle, window: WebviewWindow) -> Result<bool, String> {
    is_launcher(&window)?;
    let config = read_launcher_config(&app)?;
    let selected = stored_exe(&app)?;
    let canonical = selected.canonicalize().map_err(|e| e.to_string())?;
    let executable = if let Some(path) = canonical.to_string_lossy().strip_prefix(r"\\?\") {
        PathBuf::from(path)
    } else {
        canonical
    };
    validate_selected_exe(&executable)?;
    let label = executable
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("selected application");
    let confirm_app = app.clone();
    let text = format!("Launch {label} now?\n\n{}", executable.display());
    let confirmed = tauri::async_runtime::spawn_blocking(move || {
        confirm_app
            .dialog()
            .message(text)
            .title("Confirm launch")
            .kind(MessageDialogKind::Info)
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Launch".into(),
                "Cancel".into(),
            ))
            .blocking_show()
    })
    .await
    .map_err(|e| e.to_string())?;
    if !confirmed {
        return Ok(false);
    }
    if config.launch_power != "none" {
        let effect = config.launch_power;
        prepare_launcher_cast(&app)?;
        let effect_app = app.clone();
        tauri::async_runtime::spawn_blocking(move || start_power(&effect_app, &effect))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        // Let the selected power complete its cast before the target app appears.
        // The brief tether after spawn then connects NOVA to the real app window.
        tauri::async_runtime::spawn_blocking(|| thread::sleep(Duration::from_millis(1350)))
            .await
            .map_err(|e| e.to_string())?;
    }
    let working_dir = executable
        .parent()
        .ok_or("Application folder is unavailable.")?;
    let child = Command::new(&executable)
        .current_dir(working_dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    schedule_launcher_tether(app.clone(), child.id());
    Ok(true)
}

fn open_launcher(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("launcher") {
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        "launcher",
        WebviewUrl::App("index.html?launcher=1".into()),
    )
    .title("NOVA App Launcher")
    .inner_size(360.0, 320.0)
    .resizable(false)
    .build()?;
    Ok(())
}

fn open_window_mask(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("window-mask") {
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        "window-mask",
        WebviewUrl::App("index.html?windows=1".into()),
    )
    .title("NOVA Window Controls")
    .inner_size(540.0, 620.0)
    .min_inner_size(420.0, 460.0)
    .resizable(true)
    .build()?;
    Ok(())
}

fn open_visual_mask(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("visual-mask") {
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        "visual-mask",
        WebviewUrl::App("index.html?visual-mask=1".into()),
    )
    .title("NOVA Desktop Visual Mask")
    .inner_size(420.0, 440.0)
    .resizable(false)
    .build()?;
    Ok(())
}

fn schedule_visual_mask(app: &AppHandle) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = open_visual_mask(&app) {
            eprintln!("Could not open desktop visual mask controls: {error}");
        }
    });
}

fn open_settings(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("settings") {
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        "settings",
        WebviewUrl::App("index.html?settings=1".into()),
    )
    .title("NOVA Settings")
    .inner_size(440.0, 330.0)
    .resizable(false)
    .build()?;
    Ok(())
}

fn open_screensaver(app: &AppHandle) -> tauri::Result<()> {
    for monitor in app.available_monitors()? {
        let origin = monitor.position();
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let label = format!("screensaver-{}", monitor_label(origin.x, origin.y));
        if let Some(window) = app.get_webview_window(&label) {
            window.show()?;
            continue;
        }
        WebviewWindowBuilder::new(
            app,
            &label,
            WebviewUrl::App("index.html?screensaver=1".into()),
        )
        .title("NOVA Screensaver")
        .position(origin.x as f64 / scale, origin.y as f64 / scale)
        .inner_size(size.width as f64 / scale, size.height as f64 / scale)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(true)
        .visible(false)
        .build()?
        .show()?;
    }
    Ok(())
}

fn stop_screensaver(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with("screensaver-") {
            let _ = window.close();
        }
    }
}

#[tauri::command]
fn exit_screensaver(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if !window.label().starts_with("screensaver-") {
        return Err("This action is only available in NOVA's screensaver.".into());
    }
    stop_screensaver(&app);
    Ok(())
}

#[cfg(windows)]
fn desktop_wallpaper_host() -> Result<HWND, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, SMTO_NORMAL, SendMessageTimeoutW,
    };
    let class = "Progman\0".encode_utf16().collect::<Vec<_>>();
    let progman = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
    if progman.is_null() {
        return Err("Windows Explorer's desktop host is unavailable. NOVA is still running in the system tray.".into());
    }

    // Windows builds differ in the undocumented parameters needed to create the
    // wallpaper WorkerW. Try both documented community patterns with bounded waits.
    let worker_class = "WorkerW\0".encode_utf16().collect::<Vec<_>>();
    let view_class = "SHELLDLL_DefView\0".encode_utf16().collect::<Vec<_>>();
    for (wparam, lparam) in [(0usize, 0isize), (0xDusize, 1isize)] {
        let mut result = 0usize;
        unsafe {
            SendMessageTimeoutW(
                progman,
                0x052C,
                wparam,
                lparam,
                SMTO_NORMAL,
                1000,
                &mut result,
            )
        };
        let mut top = progman;
        while !top.is_null() {
            let desktop_view = unsafe {
                FindWindowExW(
                    top,
                    std::ptr::null_mut(),
                    view_class.as_ptr(),
                    std::ptr::null(),
                )
            };
            if !desktop_view.is_null() {
                let wallpaper = unsafe {
                    FindWindowExW(
                        std::ptr::null_mut(),
                        top,
                        worker_class.as_ptr(),
                        std::ptr::null(),
                    )
                };
                if !wallpaper.is_null() {
                    return Ok(wallpaper);
                }
            }
            top = unsafe {
                FindWindowExW(
                    std::ptr::null_mut(),
                    top,
                    std::ptr::null(),
                    std::ptr::null(),
                )
            };
        }
    }
    Err("Windows did not expose a compatible desktop wallpaper layer after both supported WorkerW creation attempts. NOVA remains available in the system tray; no wallpaper window was shown.".into())
}

#[cfg(windows)]
fn attach_wallpaper_window(window: &WebviewWindow, monitor: &tauri::Monitor) -> Result<(), String> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetParent, GetWindowLongPtrW, GetWindowRect, SWP_NOACTIVATE, SWP_SHOWWINDOW,
        SetParent, SetWindowLongPtrW, SetWindowPos, WS_CHILD, WS_POPUP,
    };
    let host = desktop_wallpaper_host()?;
    let child = window.hwnd().map_err(|e| e.to_string())?.0 as HWND;
    if child.is_null() {
        return Err("NOVA's wallpaper window could not be created.".into());
    }
    let style = unsafe { GetWindowLongPtrW(child, GWL_STYLE) } as u32;
    unsafe { SetWindowLongPtrW(child, GWL_STYLE, ((style | WS_CHILD) & !WS_POPUP) as isize) };
    unsafe { SetParent(child, host) };
    if unsafe { GetParent(child) } != host {
        return Err("NOVA could not attach to the Windows wallpaper layer.".into());
    }
    let mut host_rect: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetWindowRect(host, &mut host_rect) } == 0 {
        return Err("Windows did not provide the wallpaper layer position.".into());
    }
    let monitor_origin = monitor.position();
    let monitor_size = monitor.size();
    let x = monitor_origin.x - host_rect.left;
    let y = monitor_origin.y - host_rect.top;
    let width = monitor_size.width as i32;
    let height = monitor_size.height as i32;
    if width <= 0 || height <= 0 {
        return Err("Windows returned an empty wallpaper layer.".into());
    }
    if unsafe {
        SetWindowPos(
            child,
            std::ptr::null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    } == 0
    {
        return Err("NOVA could not size its wallpaper layer.".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn attach_wallpaper_window(
    _window: &WebviewWindow,
    _monitor: &tauri::Monitor,
) -> Result<(), String> {
    Err("Live desktop worlds are available on Windows only.".into())
}

fn desktop_world_settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(window_settings_path(app)?.with_file_name("desktop-worlds.json"))
}

fn read_desktop_world_settings(app: &AppHandle) -> Result<DesktopWorldSettings, String> {
    let path = desktop_world_settings_path(app)?;
    Ok(fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

fn save_desktop_world_settings(
    app: &AppHandle,
    settings: &DesktopWorldSettings,
) -> Result<(), String> {
    let path = desktop_world_settings_path(app)?;
    let bytes = serde_json::to_vec(settings).map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| e.to_string())
}

fn open_desktop_worlds(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("worlds") {
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    WebviewWindowBuilder::new(app, "worlds", WebviewUrl::App("index.html?worlds=1".into()))
        .title("NOVA Desktop Worlds")
        .inner_size(470.0, 650.0)
        .min_inner_size(420.0, 500.0)
        .resizable(true)
        .build()?;
    Ok(())
}

#[tauri::command]
fn get_desktop_world_settings(
    window: WebviewWindow,
    app: AppHandle,
) -> Result<DesktopWorldSettings, String> {
    if window.label() != "worlds" && window.label() != "wallpaper" {
        return Err("Desktop world settings are only available in NOVA's world controls.".into());
    }
    read_desktop_world_settings(&app)
}

#[tauri::command]
fn set_desktop_world_settings(
    window: WebviewWindow,
    app: AppHandle,
    state: tauri::State<'_, DesktopWorldState>,
    scene: String,
    ambient: bool,
    layer: String,
) -> Result<(), String> {
    if window.label() != "worlds" {
        return Err("Only NOVA's world controls can change desktop world settings.".into());
    }
    if !["paris", "neon", "frozen", "tropical", "hq", "zen"].contains(&scene.as_str())
        || ![
            "none",
            "rain",
            "snow",
            "wind",
            "fog",
            "aurora",
            "stars",
            "water",
            "fireflies",
        ]
        .contains(&layer.as_str())
    {
        return Err("Choose a supported world and atmosphere layer.".into());
    }
    let settings = DesktopWorldSettings {
        scene,
        ambient,
        layer,
    };
    save_desktop_world_settings(&app, &settings)?;
    *state.settings.lock().map_err(|e| e.to_string())? = settings.clone();
    for (label, wallpaper) in app.webview_windows() {
        if label.starts_with("wallpaper-") {
            wallpaper
                .emit(WORLD_EVENT, &settings)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
fn start_desktop_wallpaper(window: WebviewWindow, app: AppHandle) -> Result<(), String> {
    if window.label() != "worlds" {
        return Err("Only NOVA's Desktop Worlds controls can start the live wallpaper.".into());
    }
    start_desktop_wallpaper_inner(&app)
}

fn start_desktop_wallpaper_inner(app: &AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    {
        // Fail before creating any webview if the Explorer host is unavailable.
        desktop_wallpaper_host()?;
        let result = start_desktop_wallpaper_windows(app);
        if result.is_err() {
            // Roll back any windows already attached on another monitor. This keeps a
            // partial setup from leaving invisible or stale wallpaper hosts behind.
            for (label, window) in app.webview_windows() {
                if label.starts_with("wallpaper-") {
                    let _ = window.hide();
                }
            }
        }
        result
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Live desktop worlds are available on Windows only. NOVA remains available in the system tray.".into())
    }
}

#[cfg(windows)]
fn start_desktop_wallpaper_windows(app: &AppHandle) -> Result<(), String> {
    let monitors = app.available_monitors().map_err(|e| e.to_string())?;
    if monitors.is_empty() {
        return Err("Windows did not report any display monitors. NOVA remains available in the system tray.".into());
    }
    let settings = read_desktop_world_settings(app)?;
    for monitor in monitors {
        let origin = monitor.position();
        let monitor_size = monitor.size();
        let suffix = monitor_label(origin.x, origin.y)
            .trim_start_matches("powers-")
            .to_owned();
        let label = format!("wallpaper-{suffix}");
        let wallpaper = if let Some(window) = app.get_webview_window(&label) {
            window
        } else {
            WebviewWindowBuilder::new(
                app,
                &label,
                WebviewUrl::App("index.html?wallpaper=1".into()),
            )
            .title("NOVA Live Wallpaper")
            .inner_size(1.0, 1.0)
            .decorations(false)
            .always_on_top(false)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .build()
            .map_err(|e| e.to_string())?
        };
        wallpaper
            .set_size(tauri::PhysicalSize::new(
                monitor_size.width,
                monitor_size.height,
            ))
            .map_err(|e| e.to_string())?;
        attach_wallpaper_window(&wallpaper, &monitor)?;
        wallpaper
            .set_ignore_cursor_events(true)
            .map_err(|e| e.to_string())?;
        wallpaper.show().map_err(|e| e.to_string())?;
        wallpaper
            .emit(WORLD_EVENT, &settings)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn stop_desktop_wallpaper(window: WebviewWindow, app: AppHandle) -> Result<(), String> {
    if window.label() != "worlds" {
        return Err("Only NOVA's Desktop Worlds controls can stop the live wallpaper.".into());
    }
    stop_desktop_wallpaper_inner(&app)
}

fn stop_desktop_wallpaper_inner(app: &AppHandle) -> Result<(), String> {
    for (label, window) in app.webview_windows() {
        if label.starts_with("wallpaper-") {
            window.hide().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn monitor_label(x: i32, y: i32) -> String {
    let encode = |value: i32| {
        if value < 0 {
            format!("n{}", value.unsigned_abs())
        } else {
            format!("p{value}")
        }
    };
    format!("powers-{}-{}", encode(x), encode(y))
}

fn hide_power_windows(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with("powers-") {
            let _ = window.hide();
        }
    }
}

fn start_power(app: &AppHandle, effect: &str) -> tauri::Result<()> {
    let generation = {
        let state = app.state::<PowerState>();
        if let Ok(mut active) = state.active.lock() {
            *active = Some(effect.to_string());
        }
        state.generation.fetch_add(1, Ordering::SeqCst) + 1
    };

    let monitors = app.available_monitors()?;
    for monitor in monitors {
        let origin = monitor.position();
        let size = monitor.size();
        let label = monitor_label(origin.x, origin.y);
        let window = if let Some(window) = app.get_webview_window(&label) {
            window
        } else {
            let url = WebviewUrl::App(format!("index.html?powers=1&effect={effect}").into());
            let window = WebviewWindowBuilder::new(app, &label, url)
                .title("NOVA Power")
                .position(0.0, 0.0)
                .inner_size(1.0, 1.0)
                .transparent(true)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focused(false)
                .visible(false)
                .build()?;
            window.set_ignore_cursor_events(true)?;
            window
        };
        let _ = window.set_position(tauri::PhysicalPosition::new(origin.x, origin.y));
        let _ = window.set_size(tauri::PhysicalSize::new(size.width, size.height));
        window.set_ignore_cursor_events(true)?;
        window.show()?;
        let _ = window.emit(POWER_EVENT, effect);
    }

    let app_handle = app.clone();
    let timeout = if effect == "tether" {
        TETHER_TIMEOUT
    } else if effect == "web" {
        WEB_TIMEOUT
    } else {
        POWER_TIMEOUT
    };
    thread::spawn(move || {
        thread::sleep(timeout);
        let state = app_handle.state::<PowerState>();
        if state.generation.load(Ordering::SeqCst) == generation {
            if let Ok(mut active) = state.active.lock() {
                *active = None;
            }
            hide_power_windows(&app_handle);
        }
    });
    Ok(())
}

fn schedule_power(app: &AppHandle, effect: &'static str) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if let Ok(mut casts) = app.state::<PowerState>().cast_segments.lock() {
            casts.clear();
        }
        if let Err(error) = start_power(&app, effect) {
            eprintln!("Power overlay failed: {error}");
        }
    });
}

fn schedule_launcher(app: &AppHandle) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = open_launcher(&app) {
            eprintln!("Could not open launcher window: {error}");
        }
    });
}

fn schedule_window_mask(app: &AppHandle) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = open_window_mask(&app) {
            eprintln!("Could not open window controls: {error}");
        }
    });
}

fn clear_power(app: &AppHandle) {
    let state = app.state::<PowerState>();
    state.generation.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut active) = state.active.lock() {
        *active = None;
    }
    hide_power_windows(app);
}

#[tauri::command]
fn get_current_power(
    window: WebviewWindow,
    state: State<'_, PowerState>,
) -> Result<Option<String>, String> {
    if !window.label().starts_with("powers-") {
        return Err("This action is only available in a NOVA power window.".into());
    }
    state
        .active
        .lock()
        .map(|active| active.clone())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_current_tether(
    window: WebviewWindow,
    state: State<'_, PowerState>,
) -> Result<Option<TetherSegment>, String> {
    if !window.label().starts_with("powers-") {
        return Err("This action is only available in a NOVA power window.".into());
    }
    state
        .tether_segments
        .lock()
        .map(|segments| segments.get(window.label()).cloned())
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn get_desktop_visual_mask_settings(
    window: WebviewWindow,
    state: State<'_, PowerState>,
) -> Result<DesktopMaskSettings, String> {
    if window.label() != "visual-mask" && !window.label().starts_with("powers-") {
        return Err("Visual mask settings are only available in NOVA's mask controls.".into());
    }
    state
        .mask
        .lock()
        .map(|value| value.clone())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_desktop_visual_mask(
    window: WebviewWindow,
    app: AppHandle,
    _preset: String,
    style: String,
) -> Result<(), String> {
    if window.label() != "visual-mask" {
        return Err("Only NOVA's visual mask controls can start a desktop mask.".into());
    }
    if !["frost", "dim", "ember", "web", "rug"].contains(&style.as_str()) {
        return Err("Choose a supported cover style.".into());
    }
    open_desktop_rug(&app, &style)
}

fn open_desktop_rug(app: &AppHandle, style: &str) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("desktop-rug") {
        window
            .emit("nova-rug-style", style)
            .map_err(|e| e.to_string())?;
        window.show().map_err(|e| e.to_string())?;
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        "desktop-rug",
        WebviewUrl::App(format!("index.html?rug=1&style={style}").into()),
    )
    .title("NOVA Desktop Cover")
    .inner_size(560.0, 330.0)
    .min_inner_size(420.0, 250.0)
    .center()
    .transparent(true)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .build()
    .map(|_| ())
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn close_desktop_rug(window: WebviewWindow) -> Result<(), String> {
    if window.label() != "desktop-rug" {
        return Err("Only the active desktop cover can be closed here.".into());
    }
    window.close().map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let previous_panic_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        write_startup_log(&format!("NOVA panic: {panic}"));
        previous_panic_hook(panic);
    }));
    write_startup_log("NOVA process starting.");

    let mut builder = tauri::Builder::default();

    // Single instance: must be the first plugin registered.
    // A second launch shows the existing window if it is hidden; it does not take focus.
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                if !window.is_visible().unwrap_or(true) {
                    set_visible(app, true);
                }
            }
        }));
    }

    builder
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            choose_launcher_app,
            get_selected_app,
            get_launcher_power,
            set_launcher_power,
            clear_selected_app,
            launch_selected_app,
            get_current_power,
            get_current_tether,
            get_current_cast_segment,
            get_desktop_visual_mask_settings,
            apply_desktop_visual_mask,
            close_desktop_rug,
            list_application_windows,
            hide_application_window,
            restore_application_windows,
            exit_screensaver,
            get_desktop_world_settings,
            set_desktop_world_settings,
            start_desktop_wallpaper,
            stop_desktop_wallpaper,
            is_startup_enabled,
            set_startup_enabled,
            quit_app
        ])
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                    let _ = window.app_handle().emit(VISIBILITY_EVENT, false);
                }
            }
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Moved(_)) {
                let app = window.app_handle().clone();
                let Some(save_state) = app.try_state::<PositionSaveState>() else {
                    return;
                };
                let generation = save_state.generation.fetch_add(1, Ordering::SeqCst) + 1;
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(250));
                    if app
                        .try_state::<PositionSaveState>()
                        .is_some_and(|state| state.generation.load(Ordering::SeqCst) == generation)
                    {
                        save_main_position(&app);
                    }
                });
            }
        })
        .setup(|app| {
            app.manage(PowerState::default());
            app.manage(MaskState::default());
            app.manage(PositionSaveState::default());
            let world_settings = read_desktop_world_settings(app.handle()).unwrap_or_default();
            app.manage(DesktopWorldState {
                settings: Mutex::new(world_settings),
            });
            // Recover windows hidden by a prior abnormal exit before showing the tray.
            restore_hidden_windows_logged(app.handle());
            restore_main_position(app.handle());
            // Tray menu: the only way to show/hide/quit Nova (no taskbar-dependent controls).
            let toggle = MenuItem::with_id(app, "toggle", "Show / Hide Nova", true, None::<&str>)?;
            let launcher = MenuItem::with_id(app, "launcher", "App launcher…", true, None::<&str>)?;
            let windows = MenuItem::with_id(
                app,
                "window-mask",
                "Hide / restore application windows…",
                true,
                None::<&str>,
            )?;
            let restore_windows = MenuItem::with_id(
                app,
                "restore-windows",
                "Restore hidden application windows",
                true,
                None::<&str>,
            )?;
            let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
            let worlds = MenuItem::with_id(app, "worlds", "Desktop worlds…", true, None::<&str>)?;
            let wallpaper_start = MenuItem::with_id(
                app,
                "wallpaper-start",
                "Start live wallpaper",
                true,
                None::<&str>,
            )?;
            let wallpaper_stop = MenuItem::with_id(
                app,
                "wallpaper-stop",
                "Pause live wallpaper",
                true,
                None::<&str>,
            )?;
            let screensaver_start = MenuItem::with_id(
                app,
                "screensaver-start",
                "Start NOVA screensaver",
                true,
                None::<&str>,
            )?;
            let screensaver_stop = MenuItem::with_id(
                app,
                "screensaver-stop",
                "Stop NOVA screensaver",
                true,
                None::<&str>,
            )?;
            let rain = MenuItem::with_id(app, "power-rain", "Rainfall", true, None::<&str>)?;
            let fire = MenuItem::with_id(app, "power-fire", "Fireball", true, None::<&str>)?;
            let snow = MenuItem::with_id(app, "power-snow", "Snowball", true, None::<&str>)?;
            let web = MenuItem::with_id(app, "power-web", "Spiderweb", true, None::<&str>)?;
            let lightning =
                MenuItem::with_id(app, "power-lightning", "Lightning", true, None::<&str>)?;
            let visual_mask = MenuItem::with_id(
                app,
                "visual-mask",
                "Desktop visual mask…",
                true,
                None::<&str>,
            )?;
            let clear = MenuItem::with_id(
                app,
                "power-clear",
                "Clear desktop effect",
                true,
                None::<&str>,
            )?;
            let quit = MenuItem::with_id(app, "quit", "Quit Nova", true, None::<&str>)?;
            let powers = Submenu::with_items(
                app,
                "Powers",
                true,
                &[&rain, &fire, &snow, &web, &lightning, &visual_mask, &clear],
            )?;
            let desktop = Submenu::with_items(
                app,
                "Desktop",
                true,
                &[
                    &worlds,
                    &wallpaper_start,
                    &wallpaper_stop,
                    &screensaver_start,
                    &screensaver_stop,
                ],
            )?;
            let windows_menu = Submenu::with_items(
                app,
                "Windows",
                true,
                &[&launcher, &windows, &restore_windows],
            )?;
            let menu = Menu::with_items(
                app,
                &[&toggle, &powers, &desktop, &windows_menu, &settings, &quit],
            )?;

            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("NOVA · left-click for controls")
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "toggle" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let visible = window.is_visible().unwrap_or(false);
                            set_visible(app, !visible);
                        }
                    }
                    "launcher" => schedule_launcher(app),
                    "window-mask" => schedule_window_mask(app),
                    "visual-mask" => schedule_visual_mask(app),
                    "restore-windows" => {
                        restore_hidden_windows_logged(app);
                    }
                    "settings" => {
                        let app = app.clone();
                        let _ = tauri::async_runtime::spawn_blocking(move || {
                            if let Err(error) = open_settings(&app) {
                                eprintln!("Could not open NOVA settings: {error}");
                            }
                        });
                    }
                    "worlds" => {
                        let app = app.clone();
                        let _ = tauri::async_runtime::spawn_blocking(move || {
                            if let Err(error) = open_desktop_worlds(&app) {
                                eprintln!("Could not open desktop worlds: {error}");
                            }
                        });
                    }
                    "wallpaper-start" => {
                        let app = app.clone();
                        let _ = tauri::async_runtime::spawn_blocking(move || {
                            if let Err(error) = start_desktop_wallpaper_inner(&app) {
                                eprintln!("Could not start live wallpaper: {error}");
                                if let Some(window) = app.get_webview_window("worlds") {
                                    let _ = window.emit("nova-world-error", error);
                                    let _ = window.show();
                                    let _ = window.set_focus();
                                }
                            }
                        });
                    }
                    "wallpaper-stop" => {
                        if let Err(error) = stop_desktop_wallpaper_inner(&app) {
                            eprintln!("Could not pause live wallpaper: {error}");
                        }
                    }
                    "screensaver-start" => {
                        let app = app.clone();
                        let _ = tauri::async_runtime::spawn_blocking(move || {
                            if let Err(error) = open_screensaver(&app) {
                                eprintln!("Could not start screensaver: {error}");
                            }
                        });
                    }
                    "screensaver-stop" => stop_screensaver(app),
                    "power-rain" => schedule_power(app, "rain"),
                    "power-fire" => schedule_power(app, "fire"),
                    "power-snow" => schedule_power(app, "snow"),
                    "power-web" => schedule_power(app, "web"),
                    "power-lightning" => schedule_power(app, "lightning"),
                    "power-clear" => clear_power(app),
                    "quit" => {
                        restore_hidden_windows_logged(app);
                        app.exit(0)
                    }
                    _ => {}
                })
                .build(app)?;

            write_startup_log("NOVA setup and tray initialization completed.");
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|error| {
            write_startup_log(&format!("Tauri application setup failed: {error}"));
            panic!("error while building Tauri application: {error}");
        })
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                save_main_position(app);
                restore_hidden_windows_logged(app);
            }
        });
}

#[cfg(test)]
mod recovery_tests {
    use super::*;

    fn record(marker: Option<&str>, restore_confirmed: bool) -> HiddenWindowRecord {
        HiddenWindowRecord {
            id: 123,
            process_id: 456,
            recovery_marker: marker.map(str::to_owned),
            restore_confirmed,
        }
    }

    #[test]
    fn recovery_action_preserves_unmarked_hidden_legacy_record() {
        assert_eq!(
            recovery_action(&record(None, false), RestoreObservation::Hidden),
            RestoreAction::Keep
        );
        assert_eq!(
            recovery_action(&record(None, false), RestoreObservation::Visible),
            RestoreAction::Discard
        );
    }

    #[test]
    fn recovery_action_confirms_visibility_before_marker_cleanup() {
        assert_eq!(
            recovery_action(&record(Some("marker"), false), RestoreObservation::Hidden),
            RestoreAction::Show
        );
        assert_eq!(
            recovery_action(&record(Some("marker"), false), RestoreObservation::Visible),
            RestoreAction::Confirm
        );
        assert_eq!(
            recovery_action(&record(Some("marker"), true), RestoreObservation::Visible),
            RestoreAction::Cleanup
        );
        assert_eq!(
            recovery_action(
                &record(Some("marker"), true),
                RestoreObservation::MarkerMismatchVisible
            ),
            RestoreAction::Complete
        );
    }

    #[test]
    fn recovery_action_keeps_hidden_windows_without_a_matching_marker() {
        for observation in [RestoreObservation::MarkerMismatchHidden] {
            assert_eq!(
                recovery_action(&record(Some("marker"), false), observation),
                RestoreAction::Keep
            );
        }
        assert_eq!(
            recovery_action(&record(None, false), RestoreObservation::Hidden),
            RestoreAction::Keep
        );
    }

    #[test]
    fn recovery_action_discards_closed_or_wrong_process_windows() {
        for observation in [RestoreObservation::Gone, RestoreObservation::WrongProcess] {
            assert_eq!(
                recovery_action(&record(Some("marker"), false), observation),
                RestoreAction::Discard
            );
        }
    }

    #[test]
    fn marker_cleanup_requires_api_success_and_post_action_identity_checks() {
        assert!(marker_cleanup_verified(true, true, true, true));
        assert!(!marker_cleanup_verified(false, true, true, true));
        assert!(!marker_cleanup_verified(true, false, true, true));
        assert!(!marker_cleanup_verified(true, true, false, true));
        assert!(!marker_cleanup_verified(true, true, true, false));
    }

    #[test]
    fn old_recovery_records_remain_readable_without_a_marker() {
        let record: HiddenWindowRecord =
            serde_json::from_str(r#"{"id":123,"process_id":456}"#).unwrap();
        assert_eq!(record.id, 123);
        assert_eq!(record.process_id, 456);
        assert_eq!(record.recovery_marker, None);
        assert!(!record.restore_confirmed);
    }

    #[test]
    fn atomic_replace_replaces_complete_contents() {
        let directory = std::env::temp_dir().join(format!(
            "nova-recovery-test-{}-{}",
            std::process::id(),
            TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("hidden-windows.json");
        fs::write(&path, b"old contents").unwrap();

        atomic_replace(&path, b"new complete contents").unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"new complete contents");
        let _ = fs::remove_dir_all(directory);
    }
}
