use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VIRTUAL_KEY,
};

fn key_event(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn paste_text(text: &str) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("Appunti: {e}"))?;
    clipboard.set_text(text).map_err(|e| format!("Appunti: {e}"))?;
    drop(clipboard);
    std::thread::sleep(Duration::from_millis(100));
    let inputs = [
        key_event(0x11, false), // Ctrl giù
        key_event(0x56, false), // V giù
        key_event(0x56, true),  // V su
        key_event(0x11, true),  // Ctrl su
    ];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent == 0 {
        return Err("Invio Ctrl+V fallito".to_string());
    }
    Ok(())
}

/// Applica una modifica alla casella attiva in un'unica sequenza: `backspaces` Backspace,
/// poi il testo in Unicode (senza toccare gli appunti).
pub fn apply_edit(backspaces: usize, text: &str) -> Result<(), String> {
    let mut inputs: Vec<INPUT> = Vec::new();
    for _ in 0..backspaces {
        inputs.push(key_event(0x08, false)); // Backspace giù
        inputs.push(key_event(0x08, true)); // Backspace su
    }
    for unit in text.encode_utf16() {
        let mut ki = KEYBDINPUT {
            wVk: VIRTUAL_KEY(0),
            wScan: unit,
            dwFlags: KEYEVENTF_UNICODE,
            time: 0,
            dwExtraInfo: 0,
        };
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki },
        });
        ki.dwFlags = KEYEVENTF_UNICODE | KEYEVENTF_KEYUP;
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki },
        });
    }
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent == 0 {
        return Err("Scrittura testo fallita".to_string());
    }
    Ok(())
}
