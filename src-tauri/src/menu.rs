//! The macOS app menu.
//!
//! The default Tauri menu maps Cmd+W to "Close Window". Canopy has tabs, so
//! Cmd+W must close the active tab instead. This menu is the default menu with
//! two changes: **File > Close Tab** (`CmdOrCtrl+W`) sends `menu:close-tab` to
//! the main window, and **Close Window** moves to `CmdOrCtrl+Shift+W`.
//!
//! Windows and Linux have no menu bar. The frontend handles Ctrl+W there.

use tauri::menu::{AboutMetadata, Menu, MenuBuilder, MenuEvent, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, Runtime};

/// Label of the main window (see `tauri.conf.json`).
const MAIN_WINDOW: &str = "main";

/// Menu item id of File > Close Tab.
const CLOSE_TAB_ID: &str = "close-tab";

/// Menu item id of File > Close Window.
const CLOSE_WINDOW_ID: &str = "close-window";

/// Event that tells the frontend to close the active tab. No payload.
const CLOSE_TAB_EVENT: &str = "menu:close-tab";

/// Builds the app menu. Call it from `tauri::Builder::menu`.
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let pkg_info = app.package_info();
    let about = AboutMetadata {
        name: Some(pkg_info.name.clone()),
        version: Some(pkg_info.version.to_string()),
        copyright: app.config().bundle.copyright.clone(),
        ..Default::default()
    };

    let app_menu = SubmenuBuilder::new(app, &pkg_info.name)
        .about(Some(about))
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;

    // The predefined "Close Window" item has a fixed Cmd+W accelerator, so
    // Close Window is a custom item that `handle_event` closes.
    let close_tab = MenuItemBuilder::with_id(CLOSE_TAB_ID, "Close Tab")
        .accelerator("CmdOrCtrl+W")
        .build(app)?;
    let close_window = MenuItemBuilder::with_id(CLOSE_WINDOW_ID, "Close Window")
        .accelerator("CmdOrCtrl+Shift+W")
        .build(app)?;
    let file_menu = SubmenuBuilder::new(app, "File")
        .item(&close_tab)
        .item(&close_window)
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;

    let view_menu = SubmenuBuilder::new(app, "View").fullscreen().build()?;

    let window_menu = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .build()?;

    MenuBuilder::new(app)
        .items(&[&app_menu, &file_menu, &edit_menu, &view_menu, &window_menu])
        .build()
}

/// Handles a click on a custom menu item. Call it from
/// `tauri::Builder::on_menu_event`.
pub fn handle_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    match event.id().as_ref() {
        CLOSE_TAB_ID => {
            if let Err(err) = app.emit_to(MAIN_WINDOW, CLOSE_TAB_EVENT, ()) {
                log::warn!("cannot send {CLOSE_TAB_EVENT}: {err}");
            }
        }
        CLOSE_WINDOW_ID => {
            if let Some(window) = app.get_webview_window(MAIN_WINDOW)
                && let Err(err) = window.close()
            {
                log::warn!("cannot close the main window: {err}");
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tauri::Listener;
    use tauri::menu::MenuId;
    use tauri::test::mock_app;
    use tauri::webview::WebviewWindowBuilder;

    use super::*;

    fn click(id: &str) -> MenuEvent {
        MenuEvent {
            id: MenuId::new(id),
        }
    }

    #[test]
    fn close_tab_sends_the_event_to_the_main_window() {
        let app = mock_app();
        WebviewWindowBuilder::new(&app, MAIN_WINDOW, Default::default())
            .build()
            .unwrap();
        let received = Arc::new(AtomicUsize::new(0));
        let counter = received.clone();
        app.get_webview_window(MAIN_WINDOW)
            .unwrap()
            .listen(CLOSE_TAB_EVENT, move |_| {
                counter.fetch_add(1, Ordering::SeqCst);
            });

        handle_event(app.handle(), click(CLOSE_TAB_ID));

        assert_eq!(received.load(Ordering::SeqCst), 1);
        // Close Tab must not close the window.
        assert!(app.get_webview_window(MAIN_WINDOW).is_some());
    }
}
