//! The window, the icon beside the clock, and Windows notifications.
//!
//! Closing the window only hides it. Mukhbir goes on watching, or there would be no alerts.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mukhbir_core::Notice;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Webview, Window, WindowEvent};
use tauri_plugin_notification::NotificationExt;

use crate::monitor::Monitor;

const MAIN: &str = "main";

pub fn add_tray_icon(app: &App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Mukhbir", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("Mukhbir")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Clicking a notification opens the alerts.
pub fn open_alerts_on_click(
    app: &App,
    monitor: Arc<Monitor>,
) -> tauri_plugin_notification::Result<()> {
    let handle = app.handle().clone();
    app.notification().on_action(move |_| {
        monitor.want_alerts();
        show(&handle);
    })
}

/// Windows started Mukhbir, so the window stays closed until someone asks for it.
pub fn stay_in_tray(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        pause_when_unseen(&window.as_ref().window());
    }
}

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        // If one of these fails, the others can still help.
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        pause_when_unseen(&window.as_ref().window());
    }
}

pub fn notify(app: &AppHandle, notice: Notice) {
    // When this fails, the alert is still listed in the window.
    let _ = app
        .notification()
        .builder()
        .title(notice.title)
        .body(notice.text)
        .show();
}

pub fn on_event(window: &Window, event: &WindowEvent) {
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = window.hide();
            pause_when_unseen(window);
            explain_once(window.app_handle());
        }
        // Minimising and restoring arrive as size changes.
        WindowEvent::Resized(_) => pause_when_unseen(window),
        _ => {}
    }
}

fn explain_once(app: &AppHandle) {
    let app = app.clone();
    // The database can be busy for a moment, and the window must not wait for it.
    std::thread::spawn(move || {
        if app.state::<Arc<Monitor>>().first_time("closedToTray") {
            let notice = Notice {
                title: "Mukhbir is still watching".into(),
                text:
                    "To close it completely, right-click its icon beside the clock and choose Quit."
                        .into(),
            };
            notify(&app, notice);
        }
    });
}

/// The page doesn't notice by itself that nobody can see the window, and would go on drawing.
/// Hiding it inside the window makes it stop.
fn pause_when_unseen(window: &Window) {
    static PAUSED: AtomicBool = AtomicBool::new(false);
    let is_seen = window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false);
    if PAUSED.swap(!is_seen, Ordering::Relaxed) == !is_seen {
        return;
    }
    if let Some(page) = window.get_webview_window(window.label()) {
        let page: &Webview = page.as_ref();
        // If this fails, the page only uses more power than it needs to.
        let _ = if is_seen { page.show() } else { page.hide() };
    }
}
