mod config;
mod translate;

use config::AppConfig;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, WebviewUrl, WebviewWindowBuilder,
};

struct AppState {
    config: Mutex<AppConfig>,
    captured_text: Mutex<String>,
    session_id: AtomicU64,
}

#[tauri::command]
async fn start_translate(text: String, app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let config = state.config.lock().unwrap().clone();
    let session_id = state.session_id.load(Ordering::SeqCst);
    let app_chunk = app.clone();
    let app_check = app.clone();

    match translate::translate_stream(
        &text,
        &config.api_key,
        &config.tone,
        &config.english_variant,
        move |chunk| {
            // Only emit if this session is still current
            if app_chunk.state::<AppState>().session_id.load(Ordering::SeqCst) == session_id {
                app_chunk.emit("translate-chunk", &chunk).ok();
            }
        },
        move || {
            // Return true if this session has been superseded
            app_check.state::<AppState>().session_id.load(Ordering::SeqCst) != session_id
        },
    )
    .await
    {
        Ok(full_text) => {
            // Only emit if still current session
            if app.state::<AppState>().session_id.load(Ordering::SeqCst) == session_id {
                app.emit("translate-done", &full_text).ok();
            }
        }
        Err(err) => {
            if app.state::<AppState>().session_id.load(Ordering::SeqCst) == session_id {
                app.emit("translate-error", &err).ok();
            }
        }
    }
    Ok(())
}

#[tauri::command]
fn get_config(state: tauri::State<'_, AppState>) -> AppConfig {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
fn save_config_cmd(new_config: AppConfig, state: tauri::State<'_, AppState>) -> Result<(), String> {
    config::save_config(&new_config)?;
    let mut current = state.config.lock().unwrap();
    *current = new_config;
    Ok(())
}

#[tauri::command]
fn close_popup(app: tauri::AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with("popup") {
            window.destroy().ok();
        }
    }
}

#[tauri::command]
fn copy_to_clipboard(text: String) -> Result<(), String> {
    use std::io::Write;
    let mut child = Command::new("pbcopy")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("클립보드 쓰기 실패: {}", e))?;
    if let Some(ref mut stdin) = child.stdin {
        stdin.write_all(text.as_bytes())
            .map_err(|e| format!("클립보드 쓰기 실패: {}", e))?;
    }
    child.wait().map_err(|e| format!("클립보드 쓰기 실패: {}", e))?;
    Ok(())
}

/// Read selected text directly from the focused UI element via macOS Accessibility API.
/// No clipboard manipulation needed.
#[cfg(target_os = "macos")]
mod ax {
    use std::ffi::c_void;

    type AXUIElementRef = *mut c_void;
    type CFStringRef = *const c_void;
    type CFTypeRef = *mut c_void;
    type AXError = i32;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXUIElementCreateSystemWide() -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> AXError;
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *mut c_void);
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external: bool,
        ) -> CFStringRef;
        fn CFStringGetLength(string: CFStringRef) -> isize;
        fn CFStringGetCString(
            string: CFStringRef,
            buffer: *mut i8,
            buffer_size: isize,
            encoding: u32,
        ) -> bool;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCFBooleanTrue: *const c_void;
    }

    const UTF8: u32 = 0x08000100;

    unsafe fn make_cfstring(s: &str) -> CFStringRef {
        CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as isize, UTF8, false)
    }

    unsafe fn cfstring_to_string(cf: CFStringRef) -> Option<String> {
        let len = CFStringGetLength(cf);
        let buf_size = len * 4 + 1;
        let mut buf = vec![0i8; buf_size as usize];
        if CFStringGetCString(cf, buf.as_mut_ptr(), buf_size, UTF8) {
            Some(std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
        } else {
            None
        }
    }

    /// Check if this process has Accessibility permission. If not, show the system prompt.
    pub fn ensure_accessibility() -> bool {
        unsafe {
            let key = make_cfstring("AXTrustedCheckOptionPrompt");
            let keys: [*const c_void; 1] = [key];
            let values: [*const c_void; 1] = [kCFBooleanTrue];
            let options = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            let trusted = AXIsProcessTrustedWithOptions(options);
            CFRelease(options as *mut c_void);
            CFRelease(key as *mut c_void);
            trusted
        }
    }

    pub fn get_selected_text() -> Option<String> {
        unsafe {
            let system_wide = AXUIElementCreateSystemWide();

            // Get the focused UI element
            let attr_focused = make_cfstring("AXFocusedUIElement");
            let mut focused_el: CFTypeRef = std::ptr::null_mut();
            let err = AXUIElementCopyAttributeValue(system_wide, attr_focused, &mut focused_el);
            CFRelease(attr_focused as *mut c_void);

            if err != 0 || focused_el.is_null() {
                CFRelease(system_wide);
                return None;
            }

            // Read AXSelectedText from the focused element
            let attr_selected = make_cfstring("AXSelectedText");
            let mut selected_val: CFTypeRef = std::ptr::null_mut();
            let err = AXUIElementCopyAttributeValue(
                focused_el as AXUIElementRef,
                attr_selected,
                &mut selected_val,
            );
            CFRelease(attr_selected as *mut c_void);
            CFRelease(focused_el);
            CFRelease(system_wide);

            if err != 0 || selected_val.is_null() {
                return None;
            }

            let result = cfstring_to_string(selected_val as CFStringRef);
            CFRelease(selected_val);
            result
        }
    }
}

#[tauri::command]
fn get_selected_text() -> Result<String, String> {
    // Try Accessibility API first (no clipboard needed)
    #[cfg(target_os = "macos")]
    if let Some(text) = ax::get_selected_text() {
        if !text.is_empty() {
            return Ok(text);
        }
    }

    Err("선택된 텍스트를 가져올 수 없습니다. 손쉬운 사용(Accessibility) 권한을 확인해주세요.".to_string())
}

fn show_popup(app: &tauri::AppHandle) {
    // Increment session to cancel any in-flight streaming
    app.state::<AppState>().session_id.fetch_add(1, Ordering::SeqCst);

    // Capture text BEFORE creating popup (while the source app still has focus)
    let text = get_selected_text().unwrap_or_default();
    if let Ok(mut captured) = app.state::<AppState>().captured_text.lock() {
        *captured = text;
    }

    // Destroy all existing popup windows
    for (label, window) in app.webview_windows() {
        if label.starts_with("popup") {
            window.destroy().ok();
        }
    }

    // Get cursor position to find the current monitor/desktop
    let cursor_pos = Command::new("osascript")
        .args(["-e", "tell application \"System Events\" to get position of the cursor"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default();

    let (pos_x, pos_y) = if let Some((cx, _cy)) = cursor_pos.trim().split_once(", ") {
        let cursor_x: f64 = cx.parse().unwrap_or(0.0);
        // Find which monitor the cursor is on
        let mut target_x = cursor_x;
        if let Ok(monitors) = app.available_monitors() {
            for monitor in monitors {
                let pos = monitor.position();
                let size = monitor.size();
                let scale = monitor.scale_factor();
                let logical_x = pos.x as f64 / scale;
                let logical_w = size.width as f64 / scale;
                if cursor_x >= logical_x && cursor_x < logical_x + logical_w {
                    target_x = logical_x + logical_w - 420.0 - 16.0;
                    break;
                }
            }
        }
        (target_x, 40.0)
    } else {
        match app.primary_monitor() {
            Ok(Some(monitor)) => {
                let size = monitor.size();
                let scale = monitor.scale_factor();
                let logical_w = size.width as f64 / scale;
                ((logical_w - 420.0 - 16.0), 40.0)
            }
            _ => (800.0, 40.0),
        }
    };

    let session = app.state::<AppState>().session_id.load(Ordering::SeqCst);
    let label = format!("popup-{}", session);
    let _window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title("Translate")
        .inner_size(420.0, 240.0)
        .position(pos_x, pos_y)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .focused(false)
        .visible(true)
        .build()
        .ok();
}

#[tauri::command]
fn get_captured_text(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let text = state.captured_text.lock().unwrap().clone();
    if text.is_empty() {
        Err("선택된 텍스트가 없습니다.".to_string())
    } else {
        Ok(text)
    }
}

fn show_settings(app: &tauri::AppHandle) {
    // Temporarily activate the app so the settings window comes to front
    #[cfg(target_os = "macos")]
    {
        use objc::{msg_send, sel, sel_impl};
        unsafe {
            let ns_app: *mut objc::runtime::Object =
                msg_send![objc::class!(NSApplication), sharedApplication];
            let _: () = msg_send![ns_app, activateIgnoringOtherApps: true];
        }
    }

    if let Some(window) = app.get_webview_window("settings") {
        window.show().ok();
        window.set_focus().ok();
        return;
    }

    let _window =
        WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("settings.html".into()))
            .title("설정 - Nativ")
            .inner_size(500.0, 480.0)
            .resizable(false)
            .center()
            .focused(true)
            .visible(true)
            .build()
            .ok();
}

fn register_shortcut(app: &tauri::AppHandle, shortcut_str: &str) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;

    // Unregister all existing shortcuts first
    app.global_shortcut().unregister_all().ok();

    let app_handle = app.clone();
    let shortcut_parsed: Result<tauri_plugin_global_shortcut::Shortcut, _> = shortcut_str.parse();

    match shortcut_parsed {
        Ok(shortcut) => {
            if let Err(e) = app.global_shortcut().on_shortcut(shortcut, move |_app, _shortcut, event| {
                if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                    show_popup(&app_handle);
                }
            }) {
                eprintln!("단축키 등록 실패: {}", e);
            }
        }
        Err(e) => {
            eprintln!("단축키 파싱 실패: {} - {}", shortcut_str, e);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_config = config::load_config();
    let shortcut_str = app_config.shortcut.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(AppState {
            config: Mutex::new(app_config),
            captured_text: Mutex::new(String::new()),
            session_id: AtomicU64::new(0),
        })
        .invoke_handler(tauri::generate_handler![
            start_translate,
            get_config,
            save_config_cmd,
            get_selected_text,
            get_captured_text,
            close_popup,
            copy_to_clipboard
        ])
        .setup(move |app| {
            // System tray
            let settings_i =
                MenuItem::with_id(app, "settings", "설정", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&settings_i, &quit_i])?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "settings" => show_settings(app),
                    "quit" => {
                        std::process::exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            // Register global shortcut
            let tauri_shortcut = shortcut_str
                .replace("Cmd+", "Super+")
                .replace("Cmd+", "Super+");
            register_shortcut(app.handle(), &tauri_shortcut);

            // Don't show main window on startup (tray-only app)
            // Close the default main window if it exists
            if let Some(window) = app.get_webview_window("main") {
                window.close().ok();
            }

            // macOS: check Accessibility permission (prompts if not granted)
            #[cfg(target_os = "macos")]
            ax::ensure_accessibility();

            // macOS: set activation policy to Accessory so the app
            // doesn't switch Spaces when creating windows
            #[cfg(target_os = "macos")]
            {
                use objc::{msg_send, sel, sel_impl};
                unsafe {
                    let ns_app: *mut objc::runtime::Object =
                        msg_send![objc::class!(NSApplication), sharedApplication];
                    // NSApplicationActivationPolicyAccessory = 1
                    let _: () = msg_send![ns_app, setActivationPolicy: 1i64];
                }
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                api.prevent_exit();
            }
        });
}
