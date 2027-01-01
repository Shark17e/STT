use crate::config::Config;
use crate::models;
use std::path::Path;
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::Icon;
use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, HINSTANCE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetSystemMetrics, SetForegroundWindow, SetWindowTextW,
    SM_CXSCREEN, SM_CYSCREEN, WINDOW_STYLE, WS_BORDER, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};

pub const KEY_OPTIONS: [&str; 21] = [
    "space", "enter", "tab", "esc", "v", "c", "a", "s", "f1", "f2", "f3", "f4", "f5", "f6", "f7",
    "f8", "f9", "f10", "f11", "f12", "copilot",
];
pub const MODIFIERS: [&str; 4] = ["ctrl", "shift", "alt", "win"];

pub const COLOR_IDLE: &str = "#22c55e";
pub const COLOR_RECORDING: &str = "#ef4444";
pub const COLOR_PROCESSING: &str = "#f59e0b";
pub const COLOR_ERROR: &str = "#ef4444";

pub enum Status {
    Idle,
    Recording,
    Processing,
    Error(String),
}

pub enum UiMsg {
    Status(Status),
    Progress { label: String, pct: u32 },
    CapturePreview(String),
    CaptureDone { key: String, modifiers: Vec<String> },
    CaptureCancel,
}

pub fn make_icon(hex: &str) -> Icon {
    let r = u8::from_str_radix(hex.get(1..3).unwrap_or("00"), 16).unwrap_or(0);
    let g = u8::from_str_radix(hex.get(3..5).unwrap_or("00"), 16).unwrap_or(0);
    let b = u8::from_str_radix(hex.get(5..7).unwrap_or("00"), 16).unwrap_or(0);
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - 32.0;
            let dy = y as f32 + 0.5 - 32.0;
            if dx * dx + dy * dy <= 26.0 * 26.0 {
                let i = (y * size + x) * 4;
                rgba[i] = r;
                rgba[i + 1] = g;
                rgba[i + 2] = b;
                rgba[i + 3] = 255;
            }
        }
    }
    Icon::from_rgba(rgba, size as u32, size as u32).expect("icona tray")
}

pub fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub fn key_display(key: &str) -> String {
    match key.to_lowercase().as_str() {
        "space" => "Space".into(),
        "enter" => "Enter".into(),
        "tab" => "Tab".into(),
        "esc" => "Esc".into(),
        "backspace" => "Backspace".into(),
        "delete" => "Delete".into(),
        "insert" => "Insert".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "page_up" => "Page Up".into(),
        "page_down" => "Page Down".into(),
        "left" => "Left".into(),
        "up" => "Up".into(),
        "right" => "Right".into(),
        "down" => "Down".into(),
        "caps_lock" => "Caps Lock".into(),
        "num_lock" => "Num Lock".into(),
        "scroll_lock" => "Scroll Lock".into(),
        "print_screen" => "Print Screen".into(),
        "pause" => "Pause".into(),
        "menu" | "apps" => "Menu (tasto destro)".into(),
        "copilot" => "Copilot".into(),
        other => {
            if let Some(hex) = other.strip_prefix("vk:") {
                format!("VK 0x{}", hex.to_uppercase())
            } else if other.len() == 1 {
                other.to_uppercase()
            } else {
                capitalize(other)
            }
        }
    }
}

pub fn combo_display(modifiers: &[String], key: &str) -> String {
    fn rank(m: &str) -> u8 {
        match m.to_lowercase().as_str() {
            "win" => 0,
            "ctrl" => 1,
            "alt" => 2,
            "shift" => 3,
            _ => 4,
        }
    }
    let mut mods: Vec<&String> = modifiers.iter().collect();
    mods.sort_by_key(|m| rank(m));
    let mut parts: Vec<String> = mods.iter().map(|m| capitalize(m)).collect();
    parts.push(key_display(key));
    parts.join("+")
}

pub fn hotkey_display(cfg: &Config) -> String {
    let key = cfg.hotkey.key.to_lowercase();
    if key == "copilot" {
        let mut parts: Vec<String> = vec!["Win".into(), "Shift".into()];
        for m in &cfg.hotkey.modifiers {
            let c = capitalize(m);
            if !parts.iter().any(|p| p.eq_ignore_ascii_case(&c)) {
                parts.push(c);
            }
        }
        parts.push("Copilot".into());
        return parts.join("+");
    }
    combo_display(&cfg.hotkey.modifiers, &key)
}

pub fn build_menu(cfg: &Config, base_dir: &Path) -> Menu {
    let menu = Menu::new();
    let _ = menu.append(&MenuItem::new("Dictate-Win", false, None));
    let _ = menu.append(&MenuItem::new(format!("Hotkey: {}", hotkey_display(cfg)), false, None));
    let _ = menu.append(&MenuItem::new(format!("Base: {}", base_dir.display()), false, None));
    let _ = menu.append(&PredefinedMenuItem::separator());

    let active = cfg.tinyasr.language.trim().replace('_', "-").to_lowercase();
    let lang_menu = Submenu::new("Lingua", true);
    for row in &models::ASSETS.languages {
        if row.codes.len() == 1 {
            let code = &row.codes[0];
            let checked = code.replace('_', "-").to_lowercase() == active;
            let item = CheckMenuItem::with_id(
                format!("lang:{code}"),
                models::base_name(&row.base),
                true,
                checked,
                None,
            );
            let _ = lang_menu.append(&item);
        } else {
            let sub = Submenu::new(models::base_name(&row.base), true);
            for code in &row.codes {
                let checked = code.replace('_', "-").to_lowercase() == active;
                let item = CheckMenuItem::with_id(
                    format!("lang:{code}"),
                    models::variant_label(code),
                    true,
                    checked,
                    None,
                );
                let _ = sub.append(&item);
            }
            let _ = lang_menu.append(&sub);
        }
    }
    let _ = menu.append(&lang_menu);

    let active_mode = cfg.effective_mode();
    let mode_menu = Submenu::new("Modalità", true);
    for m in crate::config::Mode::ALL {
        let item = CheckMenuItem::with_id(
            format!("mode:{}", m.id()),
            m.label(),
            true,
            m == active_mode,
            None,
        );
        let _ = mode_menu.append(&item);
    }
    let _ = menu.append(&mode_menu);

    let mod_menu = Submenu::new("Modificatori", true);
    for m in MODIFIERS {
        let checked = cfg.hotkey.modifiers.iter().any(|x| x.eq_ignore_ascii_case(m));
        let item = CheckMenuItem::with_id(format!("mod:{m}"), m.to_uppercase(), true, checked, None);
        let _ = mod_menu.append(&item);
    }
    let _ = menu.append(&mod_menu);

    let key_menu = Submenu::new("Tasto", true);
    let _ = key_menu.append(&MenuItem::with_id("key:capture", "Rileva tasto...", true, None));
    let current_key = cfg.hotkey.key.to_lowercase();
    if !KEY_OPTIONS.iter().any(|k| *k == current_key) {
        let item = CheckMenuItem::with_id(
            format!("key:{current_key}"),
            key_display(&current_key),
            true,
            true,
            None,
        );
        let _ = key_menu.append(&item);
    }
    for k in KEY_OPTIONS {
        let label = if k == "copilot" { "copilot" } else { k };
        let item = CheckMenuItem::with_id(
            format!("key:{k}"),
            label,
            true,
            k == current_key.as_str(),
            None,
        );
        let _ = key_menu.append(&item);
    }
    let _ = menu.append(&key_menu);

    let autostart_item = CheckMenuItem::with_id(
        "autostart",
        "Avvia all'avvio di Windows",
        true,
        cfg.autostart,
        None,
    );
    let _ = menu.append(&autostart_item);

    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&MenuItem::with_id("exit", "Esci", true, None));
    menu
}

/// Small always-on-top window that shows the keys pressed while capturing a hotkey.
pub struct CapturePopup {
    hwnd: HWND,
}

impl CapturePopup {
    pub fn show(text: &str) -> Option<CapturePopup> {
        let w = 440i32;
        let h = 72i32;
        unsafe {
            let cx = GetSystemMetrics(SM_CXSCREEN);
            let cy = GetSystemMetrics(SM_CYSCREEN);
            let x = (cx - w) / 2;
            let y = (cy - h) / 3;
            let module = GetModuleHandleW(None).unwrap_or_default();
            // SS_CENTER (0x1) | SS_CENTERIMAGE (0x200) sono stili del controllo STATIC
            let style = WINDOW_STYLE(WS_POPUP.0 | WS_BORDER.0 | WS_VISIBLE.0 | 0x1 | 0x200);
            match CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                windows::core::w!("STATIC"),
                &HSTRING::from(text),
                style,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(HINSTANCE(module.0)),
                None,
            ) {
                Ok(hwnd) => {
                    let _ = SetForegroundWindow(hwnd);
                    Some(CapturePopup { hwnd })
                }
                Err(_) => None,
            }
        }
    }

    pub fn set_text(&self, text: &str) {
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(text));
        }
    }

    pub fn close(self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_display_matches_previous_labels() {
        let mut cfg = Config::default();
        assert_eq!(hotkey_display(&cfg), "Ctrl+Shift+Space");
        cfg.hotkey.modifiers.clear();
        cfg.hotkey.key = "copilot".into();
        assert_eq!(hotkey_display(&cfg), "Win+Shift+Copilot");
        cfg.hotkey.key = "v".into();
        assert_eq!(hotkey_display(&cfg), "V");
        cfg.hotkey.modifiers = vec!["ctrl".into(), "win".into()];
        cfg.hotkey.key = "f23".into();
        assert_eq!(hotkey_display(&cfg), "Win+Ctrl+F23");
        cfg.hotkey.modifiers = vec!["shift".into(), "win".into()];
        assert_eq!(hotkey_display(&cfg), "Win+Shift+F23");
    }

    #[test]
    fn captured_keys_are_readable() {
        assert_eq!(combo_display(&["win".into(), "shift".into()], "f23"), "Win+Shift+F23");
        assert_eq!(combo_display(&[], "menu"), "Menu (tasto destro)");
        assert_eq!(key_display("vk:ff"), "VK 0xFF");
        assert_eq!(key_display("5"), "5");
        assert_eq!(key_display("a"), "A");
    }
}
