use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "STT";

/// Attiva o disattiva l'avvio di STT all'accesso dell'utente (HKCU Run).
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("percorso STT: {e}"))?;
        set_run_value(VALUE_NAME, Some(exe.as_path()))
    } else {
        set_run_value(VALUE_NAME, None)
    }
}

fn set_run_value(name: &str, exe: Option<&Path>) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        let err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(RUN_KEY),
            None,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if err != ERROR_SUCCESS {
            return Err(format!("apertura registro (codice {})", err.0));
        }
        let result = if let Some(path) = exe {
            let quoted = format!("\"{}\"", path.display());
            let wide: Vec<u16> = OsStr::new(&quoted)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            let e = RegSetValueExW(hkey, &HSTRING::from(name), None, REG_SZ, Some(bytes));
            if e == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("scrittura registro (codice {})", e.0))
            }
        } else {
            let e = RegDeleteValueW(hkey, &HSTRING::from(name));
            if e == ERROR_SUCCESS || e == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("rimozione registro (codice {})", e.0))
            }
        };
        let _ = RegCloseKey(hkey);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_value_roundtrip() {
        let name = format!("STT_autostart_test_{}", std::process::id());
        let path = Path::new(r"C:\Program Files\STT\STT.exe");
        let reg_key = format!("HKCU\\{RUN_KEY}");
        let result = (|| -> Result<(), String> {
            set_run_value(&name, Some(path))?;
            let out = std::process::Command::new("reg")
                .args(["query", &reg_key, "/v", &name])
                .output()
                .map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(format!(
                    "valore non trovato in HKCU Run (status={:?}, stdout={}, stderr={})",
                    out.status,
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            let text = String::from_utf8_lossy(&out.stdout);
            if !text.contains(r"C:\Program Files\STT\STT.exe") {
                return Err(format!("valore inatteso: {text}"));
            }
            set_run_value(&name, None)?;
            let out2 = std::process::Command::new("reg")
                .args(["query", &reg_key, "/v", &name])
                .output()
                .map_err(|e| e.to_string())?;
            if out2.status.success() {
                return Err("valore non rimosso".into());
            }
            Ok(())
        })();
        let _ = set_run_value(&name, None);
        if let Err(e) = result {
            panic!("{e}");
        }
    }
}
