#[cfg(target_os = "macos")]
mod macos_popover;

use arboard::Clipboard;
use glassdeck_agent::{AgentHandle, AgentSnapshot, DEFAULT_PORT, start_agent};
use serde::Serialize;
#[cfg(target_os = "macos")]
use std::sync::Mutex;
use std::{
    process::Command,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
#[cfg(not(target_os = "macos"))]
use tauri_plugin_positioner::{Position, WindowExt};

struct DesktopState {
    agent: Result<AgentHandle, String>,
    pinned: AtomicBool,
    shown_at_ms: AtomicU64,
    #[cfg(not(target_os = "macos"))]
    last_blur_ms: AtomicU64,
    #[cfg(target_os = "macos")]
    last_tray_pt: Mutex<Option<macos_popover::NSPoint>>,
}

#[derive(Serialize)]
struct HubStatus {
    ok: bool,
    error: Option<String>,
    snapshot: Option<AgentSnapshot>,
    autostart: bool,
    pinned: bool,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn show_main_window(app: &AppHandle, from_tray: bool) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };

    let state = app.state::<DesktopState>();
    state.shown_at_ms.store(now_ms(), Ordering::Relaxed);

    #[cfg(target_os = "macos")]
    {
        if let Ok(ns_win) = win.ns_window() {
            let pt = macos_popover::present_popover(ns_win, from_tray);
            if from_tray {
                if let Ok(mut guard) = state.last_tray_pt.lock() {
                    *guard = Some(pt);
                }
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        if from_tray {
            if win.move_window_constrained(Position::TrayCenter).is_err() {
                let _ = win.move_window_constrained(Position::BottomRight);
            }
        } else {
            let _ = win.move_window_constrained(Position::BottomRight);
        }
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn hide_main_window(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    #[cfg(target_os = "macos")]
    {
        if let Ok(ns_win) = win.ns_window() {
            macos_popover::hide_popover(ns_win);
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = win.hide();
    }
}

fn toggle_main_window(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };

    #[cfg(not(target_os = "macos"))]
    {
        let state = app.state::<DesktopState>();
        let since_blur = now_ms().saturating_sub(state.last_blur_ms.load(Ordering::Relaxed));
        if since_blur < 260 {
            return;
        }
    }

    if win.is_visible().unwrap_or(false) {
        hide_main_window(app);
    } else {
        show_main_window(app, true);
    }
}

#[cfg(target_os = "macos")]
fn spawn_macos_outside_click_watcher(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(45));

        let Some(win) = app.get_webview_window("main") else {
            continue;
        };
        if !win.is_visible().unwrap_or(false) {
            continue;
        }

        let state = app.state::<DesktopState>();
        if state.pinned.load(Ordering::Relaxed) {
            continue;
        }

        if now_ms().saturating_sub(state.shown_at_ms.load(Ordering::Relaxed)) < 320 {
            continue;
        }

        let app_for_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(w) = app_for_main.get_webview_window("main") else {
                return;
            };
            if !w.is_visible().unwrap_or(false) {
                return;
            }
            let st = app_for_main.state::<DesktopState>();
            if st.pinned.load(Ordering::Relaxed) {
                return;
            }

            if macos_popover::pressed_mouse_buttons() == 0 {
                return;
            }

            let mouse = macos_popover::mouse_location();

            if let Ok(guard) = st.last_tray_pt.lock() {
                if let Some(tray_pt) = *guard {
                    if (mouse.x - tray_pt.x).abs() <= 24.0 && (mouse.y - tray_pt.y).abs() <= 24.0 {
                        return;
                    }
                }
            }

            if let Ok(ns_win) = w.ns_window() {
                let frame = macos_popover::window_frame(ns_win);
                if !macos_popover::point_in_rect(mouse, frame) {
                    macos_popover::hide_popover(ns_win);
                }
            }
        });
    });
}

#[tauri::command]
fn get_hub_status(app: AppHandle, state: State<'_, DesktopState>) -> HubStatus {
    let autostart = app.autolaunch().is_enabled().unwrap_or(false);
    let pinned = state.pinned.load(Ordering::Relaxed);
    match &state.agent {
        Ok(handle) => HubStatus {
            ok: true,
            error: None,
            snapshot: Some(handle.snapshot()),
            autostart,
            pinned,
        },
        Err(err) => HubStatus {
            ok: false,
            error: Some(err.clone()),
            snapshot: None,
            autostart,
            pinned,
        },
    }
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())?;
    } else {
        manager.disable().map_err(|e| e.to_string())?;
    }
    Ok(manager.is_enabled().unwrap_or(enabled))
}

#[tauri::command]
fn set_lan_lock(state: State<'_, DesktopState>, enabled: bool) -> Result<AgentSnapshot, String> {
    let handle = state.agent.as_ref().map_err(|e| e.clone())?;
    Ok(handle.set_lan_lock(enabled))
}

#[tauri::command]
fn rotate_token(state: State<'_, DesktopState>) -> Result<AgentSnapshot, String> {
    let handle = state.agent.as_ref().map_err(|e| e.clone())?;
    Ok(handle.rotate_token())
}

#[tauri::command]
fn set_pinned(state: State<'_, DesktopState>, pinned: bool) -> bool {
    state.pinned.store(pinned, Ordering::Relaxed);
    pinned
}

#[tauri::command]
fn copy_to_clipboard(text: String) -> Result<(), String> {
    let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_target(state: State<'_, DesktopState>, target: String) {
    if let Ok(handle) = &state.agent {
        handle.open_target(&target);
    }
}

#[tauri::command]
fn open_accessibility_settings() {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn();
    }
}

#[tauri::command]
fn hide_window(app: AppHandle) {
    hide_main_window(&app);
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app, false);
        }))
        .plugin(tauri_plugin_positioner::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--silent"]),
        ))
        .invoke_handler(tauri::generate_handler![
            get_hub_status,
            set_autostart,
            set_lan_lock,
            rotate_token,
            set_pinned,
            copy_to_clipboard,
            open_target,
            open_accessibility_settings,
            hide_window,
            quit_app,
        ])
        .setup(|app| {
            // CRITICAL ORDER ON MACOS:
            // 1. Set Accessory activation policy BEFORE creating the window so macOS
            //    honors CanJoinAllSpaces | FullScreenAuxiliary over Full-Screen Spaces.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // 2. Create the main popover window programmatically AFTER policy is set.
            let win = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("GlassDeck")
                .inner_size(392.0, 604.0)
                .resizable(false)
                .decorations(false)
                .transparent(true)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .shadow(false)
                .visible_on_all_workspaces(true)
                .build()?;

            // 3. Apply native AppKit Full-Screen overlay flags immediately.
            #[cfg(target_os = "macos")]
            if let Ok(ns_win) = win.ns_window() {
                macos_popover::configure_popover_window(ns_win);
            }

            let agent_result = tauri::async_runtime::block_on(start_agent(DEFAULT_PORT));
            app.manage(DesktopState {
                agent: agent_result,
                pinned: AtomicBool::new(false),
                shown_at_ms: AtomicU64::new(0),
                #[cfg(not(target_os = "macos"))]
                last_blur_ms: AtomicU64::new(0),
                #[cfg(target_os = "macos")]
                last_tray_pt: Mutex::new(None),
            });

            #[cfg(target_os = "macos")]
            spawn_macos_outside_click_watcher(app.handle().clone());

            let open_i = MenuItem::with_id(app, "open", "Open GlassDeck Hub", true, None::<&str>)?;
            let browser_i =
                MenuItem::with_id(app, "browser", "Open Deck in Browser", true, None::<&str>)?;
            let inbox_i =
                MenuItem::with_id(app, "inbox", "Open Clip Inbox", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit GlassDeck", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &browser_i, &inbox_i, &sep, &quit_i])?;

            let tray_icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))?;

            let builder = TrayIconBuilder::with_id("glassdeck-tray");
            #[cfg(target_os = "macos")]
            let builder = builder.icon_templated(tray_icon);
            #[cfg(not(target_os = "macos"))]
            let builder = builder.icon(tray_icon);

            let _tray = builder
                .tooltip("GlassDeck · Local Command Hub")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_main_window(app, true),
                    "browser" => {
                        let st = app.state::<DesktopState>();
                        if let Ok(handle) = &st.agent {
                            let url = handle.snapshot().http_url;
                            handle.open_target(&url);
                        }
                    }
                    "inbox" => {
                        let st = app.state::<DesktopState>();
                        if let Ok(handle) = &st.agent {
                            handle.open_target("inbox");
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    let app = tray.app_handle();
                    #[cfg(not(target_os = "macos"))]
                    tauri_plugin_positioner::on_tray_event(app, &event);
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_main_window(app);
                    }
                })
                .build(app)?;

            let silent = std::env::args().any(|a| a == "--silent");
            if !silent {
                show_main_window(app.handle(), false);
            }

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                hide_main_window(window.app_handle());
            }
            #[cfg(not(target_os = "macos"))]
            WindowEvent::Focused(false) => {
                let st = window.app_handle().state::<DesktopState>();
                if !st.pinned.load(Ordering::Relaxed) {
                    st.last_blur_ms.store(now_ms(), Ordering::Relaxed);
                    let _ = window.hide();
                }
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("error while running GlassDeck Desktop");
}