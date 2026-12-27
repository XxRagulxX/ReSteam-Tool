use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{image::Image, AppHandle, Manager};

use crate::platform;

const APP_NAME: &str = "Steam Game Idler";

/// The only way to recover the window once `close_to_tray`/`start_minimized` has hidden it (see
/// `settings::Settings` and `lib.rs::setup_window`) - a frameless/custom-chrome window has no OS
/// taskbar entry to click once hidden. Tray menu (`Show`/`Reset Window Position`/
/// `Check for updates..`/`Quit`), with the update item dropped for builds that can't self-update
/// (see `platform::can_auto_update`'s doc comment - not the same thing as `is_portable`).
pub fn setup(app_handle: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app_handle, "show", "Show", true, None::<&str>)?;
    let recenter = MenuItem::with_id(
        app_handle,
        "recenter",
        "Reset Window Position",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app_handle, "quit", "Quit", true, None::<&str>)?;

    let menu = Menu::with_items(app_handle, &[&show, &recenter, &quit])?;

    let tray = TrayIconBuilder::with_id("main");
    // macOS menu bar icons are monochrome templates the system tints for light/dark menu bars.
    #[cfg(target_os = "macos")]
    let tray = tray.icon_templated(Image::from_bytes(include_bytes!(
        "../icons/tray-template.png"
    ))?);
    #[cfg(not(target_os = "macos"))]
    let tray = tray.icon(Image::from_bytes(include_bytes!("../icons/32x32.png"))?);

    // The name shown on hover. Linux desktops read it from the title, and some show nothing for a
    // tooltip without one. On macOS a title would be drawn as text beside the icon instead.
    #[cfg(target_os = "linux")]
    let tray = tray.title(APP_NAME);
    #[cfg(not(target_os = "linux"))]
    let tray = tray.tooltip(APP_NAME);

    tray.menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "recenter" => recenter_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app_handle)?;

    Ok(())
}

/// Rebuilds the tray menu with translated labels. Called from the frontend (`useTraySync.ts`) on
/// mount and whenever the user's language changes - the tray itself has no React tree to read
/// `useTranslation()` from, so the frontend pushes the already-translated strings down instead.
/// Mirrors `main`'s `update_tray_menu` command.
#[tauri::command]
pub fn update_tray_menu(
    app_handle: AppHandle,
    show: String,
    recenter: String,
    quit: String,
) -> Result<(), String> {
    let show_item = MenuItem::with_id(&app_handle, "show", &show, true, None::<&str>)
        .map_err(|err| err.to_string())?;
    let recenter_item = MenuItem::with_id(&app_handle, "recenter", &recenter, true, None::<&str>)
        .map_err(|err| err.to_string())?;
    let quit_item = MenuItem::with_id(&app_handle, "quit", &quit, true, None::<&str>)
        .map_err(|err| err.to_string())?;

    let menu = Menu::with_items(&app_handle, &[&show_item, &recenter_item, &quit_item])
        .map_err(|err| err.to_string())?;

    let Some(tray) = app_handle.tray_by_id("main") else {
        return Err("tray icon not found".to_string());
    };
    tray.set_menu(Some(menu)).map_err(|err| err.to_string())
}

pub(crate) fn show_main_window(app_handle: &AppHandle) {
    let Some(window) = app_handle.get_webview_window("main") else {
        tracing::warn!("tray: show requested but the main window handle is missing");
        return;
    };

    // `hide()`'d (not minimized) windows don't need `unminimize()`, but `start_minimized`
    // launches leave the window in whatever minimize state Windows/window-state restored - cover
    // both origins here rather than assuming which one the window was last left in.
    if let Err(err) = window.unminimize() {
        tracing::warn!(?err, "tray: failed to unminimize main window");
    }
    if let Err(err) = window.show() {
        tracing::warn!(?err, "tray: failed to show main window");
    }
    if let Err(err) = window.set_focus() {
        tracing::warn!(?err, "tray: failed to focus main window");
    }
}

/// Must match `tauri.conf.json`'s `app.windows[0].width`/`height` - the size a brand-new install
/// gets on first launch, and what "Reset Window Position" restores a resized/maximized window to.
const DEFAULT_WINDOW_WIDTH: u32 = 1300;
const DEFAULT_WINDOW_HEIGHT: u32 = 850;

/// Forces the window onto a detected monitor (preferring the primary monitor), resets it to the
/// default size, and centers it - recovers a window left off-screen or badly sized, e.g. after a
/// monitor is unplugged, a multi-monitor layout changes, or the user resized/maximized it into an
/// awkward state. Mirrors `main`'s `recenter_window`. Each step is logged-and-continued rather than
/// aborting the whole action, since a failure part-way through (e.g. no monitor detected) should
/// still fall through to showing/focusing whatever position the window already has.
fn recenter_window(app_handle: &AppHandle) {
    let Some(window) = app_handle.get_webview_window("main") else {
        tracing::warn!("tray: recenter requested but the main window handle is missing");
        return;
    };

    if let Err(err) = window.unminimize() {
        tracing::warn!(
            ?err,
            "tray: failed to unminimize main window before recenter"
        );
    }

    // A maximized window ignores `set_size` on most backends, so it must be unmaximized first for
    // the size reset below to actually take visual effect.
    match window.is_maximized() {
        Ok(true) => {
            if let Err(err) = window.unmaximize() {
                tracing::warn!(?err, "tray: failed to unmaximize main window for recenter");
            }
        }
        Ok(false) => {}
        Err(err) => tracing::warn!(?err, "tray: failed to read maximized state for recenter"),
    }

    if let Err(err) = window.set_size(tauri::Size::Logical(tauri::LogicalSize {
        width: DEFAULT_WINDOW_WIDTH as f64,
        height: DEFAULT_WINDOW_HEIGHT as f64,
    })) {
        tracing::warn!(?err, "tray: failed to reset main window size for recenter");
    }

    let monitor = window
        .primary_monitor()
        .inspect_err(|err| tracing::warn!(?err, "tray: failed to read primary monitor"))
        .ok()
        .flatten()
        .or_else(|| {
            window
                .available_monitors()
                .inspect_err(|err| tracing::warn!(?err, "tray: failed to list monitors"))
                .ok()
                .and_then(|monitors| monitors.into_iter().next())
        });

    if let Some(monitor) = monitor {
        match window.outer_size() {
            Ok(window_size) => {
                let monitor_pos = monitor.position();
                let monitor_size = monitor.size();
                let x = monitor_pos.x + (monitor_size.width as i32 - window_size.width as i32) / 2;
                let y =
                    monitor_pos.y + (monitor_size.height as i32 - window_size.height as i32) / 2;

                if let Err(err) =
                    window.set_position(tauri::Position::Physical(tauri::PhysicalPosition { x, y }))
                {
                    tracing::warn!(?err, "tray: failed to set window position for recenter");
                }
            }
            Err(err) => tracing::warn!(?err, "tray: failed to read window size for recenter"),
        }
    } else {
        tracing::warn!("tray: recenter requested but no monitor could be detected");
    }

    if let Err(err) = window.show() {
        tracing::warn!(?err, "tray: failed to show main window after recenter");
    }
    if let Err(err) = window.set_focus() {
        tracing::warn!(?err, "tray: failed to focus main window after recenter");
    }
}
