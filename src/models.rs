use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const ASSET: &str = include_str!("../assets/models.json");
const BASE_URL: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/";

#[derive(Deserialize)]
pub struct FileInfo {
    pub file: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
pub struct Pack {
    pub file: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
pub struct LangRow {
    pub base: String,
    pub codes: Vec<String>,
}

#[derive(Deserialize)]
pub struct Assets {
    pub packs: HashMap<String, Pack>,
    pub vad: FileInfo,
    pub languages: Vec<LangRow>,
    #[serde(rename = "codePack")]
    pub code_pack: HashMap<String, String>,
}

pub static ASSETS: LazyLock<Assets> =
    LazyLock::new(|| serde_json::from_str(ASSET).expect("assets/models.json non valido"));

const NAMES: &[(&str, &str)] = &[
    ("af", "Afrikaans"),
    ("am", "አማርኛ"),
    ("ar", "العربية"),
    ("as", "অসমীয়া"),
    ("az", "Azərbaycan dili"),
    ("ba", "Башҡортса"),
    ("be", "Беларуская"),
    ("bg", "Български"),
    ("bn", "বাংলা"),
    ("bs", "Bosanski"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("en", "English"),
    ("es", "Español"),
    ("et", "Eesti"),
    ("fa", "فارسی"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("gu", "ગુજરાતી"),
    ("he", "עברית"),
    ("hi", "हिन्दी"),
    ("hr", "Hrvatski"),
    ("hu", "Magyar"),
    ("hy", "Հայերեն"),
    ("id", "Bahasa Indonesia"),
    ("is", "Íslenska"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ka", "ქართული"),
    ("kk", "Қазақша"),
    ("km", "ខ្មែរ"),
    ("kn", "ಕನ್ನಡ"),
    ("ko", "한국어"),
    ("ku", "Kurdî"),
    ("ky", "Кыргызча"),
    ("lo", "ລາວ"),
    ("lt", "Lietuvių"),
    ("lv", "Latviešu"),
    ("mk", "Македонски"),
    ("ml", "മലയാളം"),
    ("mn", "Монгол"),
    ("mr", "मराठी"),
    ("ms", "Bahasa Melayu"),
    ("my", "မြန်မာ"),
    ("nl", "Nederlands"),
    ("no", "Norsk"),
    ("or", "ଓଡ଼ିଆ"),
    ("pa", "ਪੰਜਾਬੀ"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("ro", "Română"),
    ("ru", "Русский"),
    ("si", "සිංහල"),
    ("sk", "Slovenčina"),
    ("sl", "Slovenščina"),
    ("sq", "Shqip"),
    ("sr", "Српски"),
    ("sv", "Svenska"),
    ("ta", "தமிழ்"),
    ("te", "తెలుగు"),
    ("tg", "Тоҷикӣ"),
    ("th", "ไทย"),
    ("tk", "Türkmençe"),
    ("tr", "Türkçe"),
    ("tt", "Татарча"),
    ("uk", "Українська"),
    ("ur", "اردو"),
    ("uz", "Oʻzbekcha"),
    ("vi", "Tiếng Việt"),
    ("yue", "廣東話"),
    ("zh", "中文"),
];

pub fn base_of(code: &str) -> String {
    code.split(['-', '_']).next().unwrap_or(code).to_lowercase()
}

pub fn base_name(base: &str) -> String {
    NAMES
        .iter()
        .find(|(k, _)| *k == base)
        .map(|(_, v)| v.to_string())
        .unwrap_or_else(|| base.to_string())
}

pub fn variant_label(code: &str) -> String {
    let base = base_of(code);
    let name = base_name(&base);
    if code.len() == base.len() {
        return name;
    }
    let suffix = &code[base.len() + 1..];
    let label = match suffix {
        "Latn" => "Latino",
        "Cyrl" => "Cirillico",
        "Hans" => "Semplificato",
        "Hant" => "Tradizionale",
        "Hira" => "Hiragana",
        "Kana" => "Katakana",
        "Deva" => "Devanagari",
        other => other,
    };
    format!("{name} ({label})")
}

/// The model's canonical code and pack id for a configured language code.
pub fn find_code(input: &str) -> Option<(String, String)> {
    let norm = input.trim().replace('_', "-").to_lowercase();
    let mut exact = None;
    for (code, pack) in &ASSETS.code_pack {
        if code.replace('_', "-").to_lowercase() == norm {
            exact = Some((code.clone(), pack.clone()));
            break;
        }
    }
    if exact.is_some() {
        return exact;
    }
    for row in &ASSETS.languages {
        if row.base == norm {
            let code = row.codes[0].clone();
            let pack = ASSETS.code_pack.get(&code)?.clone();
            return Some((code, pack));
        }
    }
    None
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn file_ok(path: &Path, size: u64, sha: &str) -> bool {
    path.metadata().map(|m| m.is_file() && m.len() == size).unwrap_or(false)
        && sha256_file(path).map(|s| s.eq_ignore_ascii_case(sha)).unwrap_or(false)
}

fn ensure_file(
    dir: &Path,
    file: &str,
    size: u64,
    sha: &str,
    progress: &dyn Fn(u32),
) -> Result<PathBuf, String> {
    let path = dir.join(file);
    if file_ok(&path, size, sha) {
        return Ok(path);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("cartella modelli: {e}"))?;
    let part = dir.join(format!("{file}.part"));
    let res = (|| -> Result<(), String> {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .build()
            .new_agent();
        let mut resp = agent
            .get(format!("{BASE_URL}{file}"))
            .call()
            .map_err(|e| format!("download {file}: {e}"))?;
        let mut reader = resp.body_mut().as_reader();
        let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 128 * 1024];
        let mut total = 0u64;
        let mut last_pct = u32::MAX;
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("lettura {file}: {e}"))?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > size {
                return Err(format!("{file}: file più grande del previsto"));
            }
            h.update(&buf[..n]);
            f.write_all(&buf[..n]).map_err(|e| format!("scrittura {file}: {e}"))?;
            let pct = (total * 100 / size) as u32;
            if pct != last_pct {
                last_pct = pct;
                progress(pct);
            }
        }
        drop(f);
        if total != size {
            return Err(format!("{file}: dimensione errata ({total} invece di {size})"));
        }
        if !hex(&h.finalize()).eq_ignore_ascii_case(sha) {
            return Err(format!("{file}: checksum diverso"));
        }
        std::fs::rename(&part, &path).map_err(|e| format!("salvataggio {file}: {e}"))?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    res.map(|_| path)
}

fn read_gz(path: &Path) -> Result<Vec<u8>, String> {
    let mut d = GzDecoder::new(std::fs::File::open(path).map_err(|e| e.to_string())?);
    let mut out = Vec::new();
    d.read_to_end(&mut out).map_err(|e| format!("decompressione {}: {e}", path.display()))?;
    Ok(out)
}

/// Make sure the pack for `input` and the VAD model exist, then load them.
/// Returns the canonical language code and the loaded models.
pub fn load(
    dir: &Path,
    input: &str,
    threads: usize,
    progress: &dyn Fn(&str, u32),
) -> Result<(String, tinyasr::Models), String> {
    let (code, pack_id) =
        find_code(input).ok_or_else(|| format!("lingua non supportata: {input}"))?;
    let pack = &ASSETS.packs[&pack_id];
    let label = base_name(&base_of(&code));

    let pack_path = ensure_file(dir, &pack.file, pack.size, &pack.sha256, &|p| progress(&label, p))?;
    let vad = &ASSETS.vad;
    let vad_path = ensure_file(dir, &vad.file, vad.size, &vad.sha256, &|p| progress(&label, p))?;

    let asr = read_gz(&pack_path)?;
    let vad_bytes = read_gz(&vad_path)?;
    let mut models = tinyasr::Models::load(tinyasr::Files {
        asr: &asr,
        vad: &vad_bytes,
    })
    .map_err(|e| format!("modello non valido: {e}"))?;
    if threads > 1 {
        models.set_threads(threads);
    }
    Ok((code, models))
}

pub fn transcribe(models: &tinyasr::Models, lang: &str, audio: &[f32]) -> Result<String, String> {
    let mut tr = tinyasr::Transcription::new(models, lang, tinyasr::DEFAULT_BEAM)?;
    tr.push(audio);
    tr.finish();
    let mut text = String::new();
    let mut first = true;
    for piece in &mut tr {
        for w in piece {
            if !first && !w.join {
                text.push(' ');
            }
            first = false;
            text.push_str(&w.text);
        }
    }
    Ok(text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_italian_and_variants() {
        let (code, pack) = find_code("it").unwrap();
        assert_eq!(code, "it");
        assert_eq!(pack, "en-es-it-pt");
        let (code, pack) = find_code("sr_latn").unwrap();
        assert_eq!(code, "sr-Latn");
        assert_eq!(pack, "bg-sr-hr-bs-sl-mk");
        let (code, pack) = find_code("AR").unwrap();
        assert_eq!(code, "ar");
        assert_eq!(pack, "ar");
        assert_eq!(find_code("xx"), None);
    }

    #[test]
    fn every_language_row_maps_to_a_pack() {
        let mut count = 0;
        for row in &ASSETS.languages {
            count += 1;
            for code in &row.codes {
                let pack = ASSETS.code_pack.get(code).expect("pack mancante");
                assert!(ASSETS.packs.contains_key(pack), "{code} -> {pack}");
                assert_eq!(base_of(code), row.base);
            }
        }
        assert_eq!(count, 73);
    }

    #[test]
    fn names_and_variant_labels() {
        assert_eq!(base_name("it"), "Italiano");
        assert_eq!(variant_label("sr-Latn"), "Српски (Latino)");
        assert_eq!(variant_label("ar"), "العربية");
        assert_eq!(variant_label("no-Bokmål"), "Norsk (Bokmål)");
    }
}
