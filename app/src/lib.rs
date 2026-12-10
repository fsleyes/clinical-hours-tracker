//! The desktop shell: main window, tray icon with a Quick Log popup, and the `api` command.

mod api;

use api::AppState;
use serde_json::Value;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Rect, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const QUICK_W: f64 = 440.0;
const QUICK_H: f64 = 600.0;

#[tauri::command]
async fn api(app: AppHandle, state: State<'_, Mutex<AppState>>, method: String, args: Value) -> Result<Value, String> {
    let result = {
        let mut st = state.lock().map_err(|_| "The app is busy — try again.".to_string())?;
        api::call(&app, &mut st, &method, &args)
    };
    if result.is_ok() && !api::is_read_only(&method) { let _ = app.emit("changed", &method); }
    result
}

/// Show (or bring back) the main window; `section` jumps to a page.
fn show_main(app: &AppHandle, section: Option<&str>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(s) = section { let _ = w.emit("navigate", s); }
    }
    if let Some(q) = app.get_webview_window("quick") { let _ = q.hide(); }
}

/// The light / dark setting from Setup → Appearance (`None` follows the computer).
fn chosen_theme(app: &AppHandle) -> Option<tauri::Theme> {
    app.state::<Mutex<AppState>>().lock().ok().and_then(|st| api::native_theme(&st.config.appearance))
}

/// Windows 11's Mica backdrop behind the main window (see body.mica in styles.css). It's built on
/// every platform, not just Windows, so a Mac build catches any change in Tauri's API here too.
#[cfg_attr(not(windows), allow(dead_code))]
fn mica() -> tauri::utils::config::WindowEffectsConfig {
    tauri::window::EffectsBuilder::new().effect(tauri::window::Effect::Mica).build()
}

fn main_window(app: &AppHandle) -> tauri::Result<()> {
    let b = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Clinical Hours Tracker")
        .theme(chosen_theme(app))
        .inner_size(1280.0, 860.0)
        .min_inner_size(1080.0, 700.0)
        .center()
        .visible(true);
    #[cfg(windows)]
    let b = b.transparent(true).effects(mica());
    let w = b.build()?;
    let handle = app.clone();
    w.on_window_event(move |e| {
        // Closing the window keeps the app running in the tray / menu bar, like the Mac app.
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            if let Some(w) = handle.get_webview_window("main") { let _ = w.hide(); }
        }
    });
    Ok(())
}

fn quick_window(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window("quick") { return Ok(w); }
    let w = WebviewWindowBuilder::new(app, "quick", WebviewUrl::App("index.html#quick".into()))
        .title("Quick Log")
        .theme(chosen_theme(app))
        .inner_size(QUICK_W, QUICK_H)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    let handle = app.clone();
    w.on_window_event(move |e| match e {
        WindowEvent::Focused(false) => { if let Some(q) = handle.get_webview_window("quick") { let _ = q.hide(); } }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if let Some(q) = handle.get_webview_window("quick") { let _ = q.hide(); }
        }
        _ => {}
    });
    Ok(w)
}

/// Toggle the Quick Log popup next to the tray icon (above it on Windows, below it on a Mac).
fn toggle_quick(app: &AppHandle, rect: Rect) {
    let Ok(w) = quick_window(app) else { return };
    if w.is_visible().unwrap_or(false) { let _ = w.hide(); return; }
    let scale = w.scale_factor().unwrap_or(1.0);
    let pos: PhysicalPosition<f64> = rect.position.to_physical(scale);
    let size: tauri::PhysicalSize<f64> = rect.size.to_physical(scale);
    let (ww, wh) = (QUICK_W * scale, QUICK_H * scale);
    let mut x = pos.x + size.width / 2.0 - ww / 2.0;
    let mut y = pos.y + size.height + 6.0 * scale;
    if let Ok(Some(m)) = w.monitor_from_point(pos.x, pos.y).or_else(|_| w.current_monitor()) {
        let (mp, ms) = (m.position(), m.size());
        let (mx, my, mw, mh) = (mp.x as f64, mp.y as f64, ms.width as f64, ms.height as f64);
        if pos.y > my + mh / 2.0 { y = pos.y - wh - 6.0 * scale; }      // taskbar at the bottom
        x = x.clamp(mx + 8.0, mx + mw - ww - 8.0);
        y = y.clamp(my + 8.0, my + mh - wh - 8.0);
    }
    let _ = w.set_position(PhysicalPosition::new(x, y));
    let _ = w.show();
    let _ = w.set_focus();
    let _ = w.emit("quick-shown", ());
}

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app, None)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Mutex::new(AppState::new()))
        .invoke_handler(tauri::generate_handler![api, show_main_cmd, hide_quick, quit])
        .setup(|app| {
            let h = app.handle().clone();
            #[cfg(target_os = "macos")]
            app.set_menu(Menu::default(&h)?)?;           // Edit menu: copy / paste / undo in text fields
            h.set_theme(chosen_theme(&h));
            main_window(&h)?;
            let open = MenuItem::with_id(&h, "open", "Open Clinical Hours Tracker", true, None::<&str>)?;
            let quick = MenuItem::with_id(&h, "quick", "Quick Log…", true, None::<&str>)?;
            let quit = MenuItem::with_id(&h, "quit", "Quit Clinical Hours Tracker", true, None::<&str>)?;
            let menu = Menu::with_items(&h, &[&open, &quick, &PredefinedMenuItem::separator(&h)?, &quit])?;
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("Clinical Hours Tracker — Quick Log")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id().as_ref() {
                    "open" => show_main(app, None),
                    "quick" => {
                        if let Some(t) = app.tray_by_id("main") {
                            if let Ok(Some(r)) = t.rect() { toggle_quick(app, r); }
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = ev {
                        toggle_quick(tray.app_handle(), rect);
                    }
                });
            // a monochrome template icon in the Mac menu bar; the colour app icon in the Windows tray
            #[cfg(target_os = "macos")]
            { tray = tray.icon(tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?).icon_as_template(true); }
            #[cfg(not(target_os = "macos"))]
            { tray = tray.icon(tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?); }
            tray.build(&h)?;
            // debug builds only: open the Quick Log popup at launch so it can be checked without the tray
            #[cfg(debug_assertions)]
            if std::env::var("APPIC_DEBUG_QUICK").map_or(false, |v| !v.is_empty()) { let _ = quick_window(&h)?.show(); }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while starting Clinical Hours Tracker");

    app.run(|app, event| match event {
        RunEvent::ExitRequested { .. } | RunEvent::Exit => {
            if let Ok(st) = app.state::<Mutex<AppState>>().lock() { st.backup_on_quit(); }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show_main(app, None),
        _ => {}
    });
}

#[tauri::command]
fn show_main_cmd(app: AppHandle, section: Option<String>) { show_main(&app, section.as_deref()); }

#[tauri::command]
fn hide_quick(app: AppHandle) { if let Some(q) = app.get_webview_window("quick") { let _ = q.hide(); } }

#[tauri::command]
fn quit(app: AppHandle) { app.exit(0); }
