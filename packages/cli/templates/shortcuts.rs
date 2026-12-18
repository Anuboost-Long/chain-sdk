// Bridges the shortcuts capability contract (capabilities/shortcuts in
// chain-sdk). On macOS the default menu owns Undo, Redo, Select All and the standard
// accelerators, so the page never sees them; for the actions package.json
// declares under "chain.shortcuts" (CHAIN_SHORTCUTS, set by `chain dev`/
// `chain build`) the menu item is replaced by one that tells the page which
// action was pressed. Windows and Linux have no default menu, so the SDK
// listens for the keys itself. See agent-docs/capabilities/shortcuts/.

use tauri::{Emitter, Manager};

#[derive(Clone, serde::Serialize)]
struct ShortcutPayload {
    action: String,
}

fn declared() -> Vec<String> {
    option_env!("CHAIN_SHORTCUTS").and_then(|json| serde_json::from_str(json).ok()).unwrap_or_default()
}

pub fn setup(app: &tauri::App) -> tauri::Result<()> {
    let actions = declared();
    if actions.is_empty() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        use tauri::menu::{Menu, MenuItem, MenuItemKind};
        let menu = Menu::default(app.handle())?;
        let take_over = |submenu: &tauri::menu::Submenu<tauri::Wry>, title: &str, id: &str, accelerator: &str| -> tauri::Result<()> {
            let item = MenuItem::with_id(app, format!("chain-shortcut-{id}"), title, true, Some(accelerator))?;
            let mut position = 0;
            for (index, existing) in submenu.items()?.iter().enumerate() {
                if let MenuItemKind::Predefined(predefined) = existing {
                    if predefined.text()? == title {
                        submenu.remove(predefined)?;
                        position = index;
                        break;
                    }
                }
            }
            submenu.insert(&item, position)
        };
        for kind in menu.items()? {
            let MenuItemKind::Submenu(submenu) = kind else { continue };
            match submenu.text()?.as_str() {
                "Edit" => {
                    if actions.iter().any(|a| a == "undo") {
                        take_over(&submenu, "Undo", "undo", "CmdOrCtrl+Z")?;
                    }
                    if actions.iter().any(|a| a == "redo") {
                        take_over(&submenu, "Redo", "redo", "CmdOrCtrl+Shift+Z")?;
                    }
                    if actions.iter().any(|a| a == "selectAll") {
                        take_over(&submenu, "Select All", "selectAll", "CmdOrCtrl+A")?;
                    }
                }
                "File" if actions.iter().any(|a| a == "save") => {
                    submenu.prepend(&MenuItem::with_id(app, "chain-shortcut-save", "Save", true, Some("CmdOrCtrl+S"))?)?;
                }
                _ => {}
            }
        }
        app.set_menu(menu)?;
    }
    Ok(())
}

/// Sends the pressed action to the window that has focus.
pub fn on_menu_event(app: &tauri::AppHandle, id: &str) {
    let Some(action) = id.strip_prefix("chain-shortcut-") else { return };
    let window = app
        .webview_windows()
        .into_values()
        .find(|w| w.is_focused().unwrap_or(false))
        .or_else(|| app.webview_windows().into_values().next());
    if let Some(window) = window {
        let _ = window.emit_to(
            tauri::EventTarget::webview(window.label()),
            "chain://shortcut",
            ShortcutPayload { action: action.to_string() },
        );
    }
}
