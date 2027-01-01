use crate::config::HotkeyConfig;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc;
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN,
    WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

const F23_VK: u32 = 0x86;
const VK_ESCAPE: u32 = 0x1B;

pub enum CaptureEvent {
    Preview(String),
    Done { key: String, modifiers: Vec<String> },
    Cancel,
}

struct HookState {
    trigger: Box<dyn Fn() + Send + Sync>,
    target_vk: u32,
    copilot: bool,
    expected: u8,
    required: u8,
}

static HOOK: LazyLock<Mutex<Option<HookState>>> = LazyLock::new(|| Mutex::new(None));
static CAPTURE_CB: LazyLock<Mutex<Option<Box<dyn Fn(CaptureEvent) + Send + Sync>>>> =
    LazyLock::new(|| Mutex::new(None));
static PRESSED: AtomicU8 = AtomicU8::new(0);
static CAPTURING: AtomicBool = AtomicBool::new(false);
static SUPPRESS_UP: AtomicU32 = AtomicU32::new(0);
static START: LazyLock<std::time::Instant> = LazyLock::new(std::time::Instant::now);
static MENU_SUPPRESS_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    START.elapsed().as_millis() as u64
}

/// Windows trasforma il combo Copilot (Win+Shift+F23) nel tasto Menu (VK_APPS 0x5D):
/// per un breve intervallo dopo il trigger sopprimiamo quel tasto sintetizzato.
fn suppress_menu_for(ms: u64) {
    MENU_SUPPRESS_UNTIL_MS.store(now_ms() + ms, Ordering::SeqCst);
}

fn mod_bit(vk: u32) -> u8 {
    match vk {
        0xA2 | 0xA3 => 1, // ctrl
        0xA0 | 0xA1 => 2, // shift
        0xA4 | 0xA5 => 4, // alt
        0x5B | 0x5C => 8, // win
        _ => 0,
    }
}

fn mod_mask(names: &[String]) -> u8 {
    names.iter().fold(0, |m, n| match n.to_lowercase().as_str() {
        "ctrl" => m | 1,
        "shift" => m | 2,
        "alt" => m | 4,
        "win" => m | 8,
        _ => m,
    })
}

fn modifier_names(mask: u8) -> Vec<String> {
    let mut v = Vec::new();
    for (bit, name) in [(1u8, "ctrl"), (2, "shift"), (4, "alt"), (8, "win")] {
        if mask & bit != 0 {
            v.push(name.to_string());
        }
    }
    v
}

fn preview_text(mask: u8) -> String {
    let names = modifier_names(mask);
    if names.is_empty() {
        "Premi un tasto...".to_string()
    } else {
        names
            .iter()
            .map(|n| crate::tray::capitalize(n))
            .collect::<Vec<_>>()
            .join("+")
    }
}

/// Name for a virtual-key code seen in the keyboard hook.
pub fn vk_name(vk: u32) -> String {
    match vk {
        0x08 => "backspace".into(),
        0x09 => "tab".into(),
        0x0D => "enter".into(),
        0x13 => "pause".into(),
        0x14 => "caps_lock".into(),
        0x1B => "esc".into(),
        0x20 => "space".into(),
        0x21 => "page_up".into(),
        0x22 => "page_down".into(),
        0x23 => "end".into(),
        0x24 => "home".into(),
        0x25 => "left".into(),
        0x26 => "up".into(),
        0x27 => "right".into(),
        0x28 => "down".into(),
        0x2C => "print_screen".into(),
        0x2D => "insert".into(),
        0x2E => "delete".into(),
        0x5D => "menu".into(),
        0x90 => "num_lock".into(),
        0x91 => "scroll_lock".into(),
        0x30..=0x39 => char::from_u32(vk).unwrap_or('?').to_string(),
        0x41..=0x5A => char::from_u32(vk - 0x41 + 'a' as u32)
            .unwrap_or('?')
            .to_string(),
        0x70..=0x87 => format!("f{}", vk - 0x70 + 1),
        _ => format!("vk:{vk:02x}"),
    }
}

fn key_to_vk(key: &str) -> Option<u32> {
    let k = key.to_lowercase();
    Some(match k.as_str() {
        "space" => 0x20,
        "enter" => 0x0D,
        "tab" => 0x09,
        "esc" => 0x1B,
        "backspace" => 0x08,
        "delete" => 0x2E,
        "insert" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "page_up" => 0x21,
        "page_down" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "caps_lock" => 0x14,
        "num_lock" => 0x90,
        "scroll_lock" => 0x91,
        "print_screen" => 0x2C,
        "pause" => 0x13,
        "menu" | "apps" => 0x5D,
        "copilot" | "f23" => F23_VK,
        other => {
            if let Some(hex) = other.strip_prefix("vk:") {
                return u32::from_str_radix(hex, 16).ok();
            }
            if let Some(num) = other.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
                if (1..=24).contains(&num) {
                    return Some(0x70 + num - 1);
                }
            }
            if k.len() == 1 {
                let c = k.chars().next()?.to_ascii_uppercase();
                if c.is_ascii_uppercase() || c.is_ascii_digit() {
                    return Some(c as u32);
                }
            }
            return None;
        }
    })
}

fn emit_capture(ev: CaptureEvent) {
    if let Ok(g) = CAPTURE_CB.lock() {
        if let Some(cb) = g.as_ref() {
            cb(ev);
        }
    }
}

/// Match del combo Copilot: Win+Shift premuti e nessun altro modificatore oltre a quelli attesi (ctrl/alt).
fn copilot_match(pressed: u8, expected: u8) -> bool {
    pressed & 8 != 0 && pressed & 2 != 0 && (pressed & 0b0101) == expected
}

pub fn start_capture() {
    CAPTURING.store(true, Ordering::SeqCst);
}

pub fn cancel_capture() {
    CAPTURING.store(false, Ordering::SeqCst);
}

pub fn is_capturing() -> bool {
    CAPTURING.load(Ordering::SeqCst)
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let vk = kb.vkCode;
        let msg = wparam.0 as u32;
        let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        let bit = mod_bit(vk);
        if bit != 0 {
            if down {
                PRESSED.fetch_or(bit, Ordering::SeqCst);
            } else if up {
                PRESSED.fetch_and(!bit, Ordering::SeqCst);
            }
        }

        // swallow autorepeat and key-up of a key already consumed by hotkey or capture
        if SUPPRESS_UP.load(Ordering::SeqCst) == vk {
            if up {
                SUPPRESS_UP.store(0, Ordering::SeqCst);
            }
            return LRESULT(1);
        }

        // il tasto Menu sintetizzato da Windows dopo il combo Copilot (e il suo key-up iniettato)
        if now_ms() < MENU_SUPPRESS_UNTIL_MS.load(Ordering::SeqCst)
            && (vk == 0x5D || (vk == F23_VK && up))
        {
            return LRESULT(1);
        }

        if CAPTURING.load(Ordering::SeqCst) {
            if bit != 0 {
                emit_capture(CaptureEvent::Preview(preview_text(PRESSED.load(Ordering::SeqCst))));
                return LRESULT(1);
            }
            if down {
                SUPPRESS_UP.store(vk, Ordering::SeqCst);
                CAPTURING.store(false, Ordering::SeqCst);
                if vk == VK_ESCAPE {
                    emit_capture(CaptureEvent::Cancel);
                } else {
                    if vk == F23_VK {
                        suppress_menu_for(200);
                    }
                    emit_capture(CaptureEvent::Done {
                        key: vk_name(vk),
                        modifiers: modifier_names(PRESSED.load(Ordering::SeqCst)),
                    });
                }
            }
            return LRESULT(1);
        }

        if let Ok(guard) = HOOK.try_lock() {
            if let Some(st) = guard.as_ref() {
                if st.copilot {
                    if vk == F23_VK && down {
                        let p = PRESSED.load(Ordering::SeqCst);
                        if copilot_match(p, st.expected) {
                            SUPPRESS_UP.store(vk, Ordering::SeqCst);
                            suppress_menu_for(200);
                            (st.trigger)();
                            return LRESULT(1);
                        }
                    }
                } else if down && vk == st.target_vk {
                    let p = PRESSED.load(Ordering::SeqCst);
                    if p & st.required == st.required {
                        SUPPRESS_UP.store(vk, Ordering::SeqCst);
                        if vk == F23_VK {
                            suppress_menu_for(200);
                        }
                        (st.trigger)();
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

pub struct HotkeyHandle {
    tid: u32,
    join: thread::JoinHandle<()>,
}

impl HotkeyHandle {
    pub fn stop(self) {
        unsafe {
            let _ = PostThreadMessageW(self.tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let _ = self.join.join();
    }
}

pub fn start(
    cfg: &HotkeyConfig,
    trigger: impl Fn() + Send + Sync + 'static,
    on_capture: impl Fn(CaptureEvent) + Send + Sync + 'static,
) -> Result<HotkeyHandle, String> {
    let key = cfg.key.to_lowercase();
    let copilot = key == "copilot" || key == "f23";
    let target_vk = key_to_vk(&key).ok_or_else(|| format!("Tasto non valido: {}", cfg.key))?;
    let mask = mod_mask(&cfg.modifiers);
    {
        let mut g = HOOK.lock().unwrap();
        *g = Some(HookState {
            trigger: Box::new(trigger),
            target_vk,
            copilot,
            expected: mask & 0b0101,
            required: mask,
        });
    }
    *CAPTURE_CB.lock().unwrap() = Some(Box::new(on_capture));
    CAPTURING.store(false, Ordering::SeqCst);
    PRESSED.store(0, Ordering::SeqCst);

    let (tx, rx) = mpsc::channel::<Result<u32, String>>();
    let join = thread::spawn(move || unsafe {
        let module = GetModuleHandleW(None).unwrap_or_default();
        match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(HINSTANCE(module.0)), 0) {
            Ok(hook) => {
                let _ = tx.send(Ok(GetCurrentThreadId()));
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
            }
            Err(e) => {
                let _ = tx.send(Err(format!("Hotkey non registrato: {e}")));
            }
        }
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(tid)) => Ok(HotkeyHandle { tid, join }),
        Ok(Err(e)) => {
            let _ = join.join();
            Err(e)
        }
        Err(_) => Err("Hotkey non registrato".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_and_modifier_mapping() {
        assert_eq!(key_to_vk("space"), Some(0x20));
        assert_eq!(key_to_vk("copilot"), Some(F23_VK));
        assert_eq!(key_to_vk("f12"), Some(0x7B));
        assert_eq!(key_to_vk("f24"), Some(0x87));
        assert_eq!(key_to_vk("v"), Some(0x56));
        assert_eq!(key_to_vk("menu"), Some(0x5D));
        assert_eq!(key_to_vk("vk:86"), Some(0x86));
        assert_eq!(key_to_vk("nonesiste"), None);
        let mods = vec!["ctrl".to_string(), "shift".to_string()];
        assert_eq!(mod_mask(&mods), 3);
    }

    #[test]
    fn copilot_combo_matches_only_with_win_and_shift() {
        // bit: ctrl=1, shift=2, alt=4, win=8
        assert!(copilot_match(8 | 2, 0)); // Win+Shift
        assert!(copilot_match(8 | 2 | 1, 1)); // Win+Shift+Ctrl con extra ctrl configurato
        assert!(!copilot_match(8 | 2 | 1, 0)); // ctrl inatteso
        assert!(!copilot_match(8 | 2 | 4, 0)); // alt inatteso
        assert!(!copilot_match(2, 0)); // senza Win
        assert!(!copilot_match(8, 0)); // senza Shift
    }

    #[test]
    fn vk_names_roundtrip() {
        for vk in [0x20u32, 0x0D, 0x1B, 0x5D, 0x56, 0x70, 0x86, 0x78] {
            let name = vk_name(vk);
            assert_eq!(key_to_vk(&name), Some(vk), "{name}");
        }
        assert_eq!(vk_name(0x86), "f23");
        assert_eq!(vk_name(0x5D), "menu");
        assert_eq!(vk_name(0xFF), "vk:ff");
    }
}
