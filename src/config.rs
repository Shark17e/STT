use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct HotkeyConfig {
    pub modifiers: Vec<String>,
    pub key: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        HotkeyConfig {
            modifiers: vec!["ctrl".into(), "shift".into()],
            key: "space".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct TinyasrConfig {
    pub language: String,
    pub model_dir: String,
    pub threads: usize,
}

impl Default for TinyasrConfig {
    fn default() -> Self {
        TinyasrConfig {
            language: "it".into(),
            model_dir: "tinyasr-models".into(),
            threads: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct AudioConfig {
    pub sample_rate: u32,
    pub silence_threshold: f32,
    pub silence_duration_sec: f32,
    pub min_duration_sec: f32,
    pub max_duration_sec: f32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        AudioConfig {
            sample_rate: 16000,
            silence_threshold: 0.03,
            silence_duration_sec: 1.5,
            min_duration_sec: 0.5,
            max_duration_sec: 30.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    PushClipboard,
    PushLive,
    ContinuousClipboard,
    ContinuousLive,
}

impl Mode {
    pub const ALL: [Mode; 4] = [
        Mode::PushClipboard,
        Mode::PushLive,
        Mode::ContinuousClipboard,
        Mode::ContinuousLive,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Mode::PushClipboard => "push_clipboard",
            Mode::PushLive => "push_live",
            Mode::ContinuousClipboard => "continuous_clipboard",
            Mode::ContinuousLive => "continuous_live",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::PushClipboard => "Push → incolla alla fine",
            Mode::PushLive => "Push → scrive live",
            Mode::ContinuousClipboard => "Continuo → incolla a ogni frase",
            Mode::ContinuousLive => "Continuo → scrive live",
        }
    }

    /// L'ascolto continua finché non ripremi l'hotkey (niente stop automatico).
    pub fn continuous(self) -> bool {
        matches!(self, Mode::ContinuousClipboard | Mode::ContinuousLive)
    }

    /// Le parole vengono scritte direttamente nella finestra attiva.
    pub fn live(self) -> bool {
        matches!(self, Mode::PushLive | Mode::ContinuousLive)
    }

    /// Serve lo streaming (Session) per scrivere/incollare durante la dettatura.
    pub fn streaming(self) -> bool {
        self != Mode::PushClipboard
    }
}

/// Vecchie sezioni di config.json (output/listening), migrate in `mode`.
#[derive(Deserialize, Clone)]
struct LegacyOutput {
    #[serde(default)]
    mode: String,
}

#[derive(Deserialize, Clone)]
struct LegacyListening {
    #[serde(default)]
    mode: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub hotkey: HotkeyConfig,
    pub tinyasr: TinyasrConfig,
    pub audio: AudioConfig,
    pub mode: String,
    pub autostart: bool,
    #[serde(rename = "output", skip_serializing)]
    legacy_output: Option<LegacyOutput>,
    #[serde(rename = "listening", skip_serializing)]
    legacy_listening: Option<LegacyListening>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey: HotkeyConfig::default(),
            tinyasr: TinyasrConfig::default(),
            audio: AudioConfig::default(),
            mode: "push_clipboard".into(),
            autostart: false,
            legacy_output: None,
            legacy_listening: None,
        }
    }
}

impl Config {
    pub fn effective_mode(&self) -> Mode {
        match self.mode.as_str() {
            "push_live" => Mode::PushLive,
            "continuous_clipboard" => Mode::ContinuousClipboard,
            "continuous_live" => Mode::ContinuousLive,
            _ => Mode::PushClipboard,
        }
    }

    fn migrate_legacy(&mut self) {
        let out = self.legacy_output.take();
        let listen = self.legacy_listening.take();
        if out.is_none() && listen.is_none() {
            return;
        }
        let live = out.map(|o| o.mode.eq_ignore_ascii_case("live")).unwrap_or(false);
        let continuous = listen
            .map(|l| l.mode.eq_ignore_ascii_case("continuous"))
            .unwrap_or(false);
        self.mode = match (continuous, live) {
            (false, false) => "push_clipboard",
            (false, true) => "push_live",
            (true, false) => "continuous_clipboard",
            (true, true) => "continuous_live",
        }
        .to_string();
    }
}

pub fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_path(base_dir: &Path) -> PathBuf {
    base_dir.join("config.json")
}

pub fn load(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        return Ok(Config::default());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut cfg: Config = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    cfg.migrate_legacy();
    Ok(cfg)
}

pub fn save(path: &Path, cfg: &Config) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

pub fn models_dir(base_dir: &Path, cfg: &Config) -> PathBuf {
    let d = &cfg.tinyasr.model_dir;
    let p = Path::new(d);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base_dir.join(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_whisper_config_keeps_audio_and_hotkey() {
        let legacy = r#"{
            "hotkey": {"modifiers": [], "key": "copilot"},
            "whisper": {"model_size": "medium", "model_dir": "whisper-models"},
            "audio": {"silence_threshold": 0.01}
        }"#;
        let mut cfg: Config = serde_json::from_str(legacy).unwrap();
        cfg.migrate_legacy();
        assert_eq!(cfg.hotkey.key, "copilot");
        assert!(cfg.hotkey.modifiers.is_empty());
        assert_eq!(cfg.audio.silence_threshold, 0.01);
        assert_eq!(cfg.audio.max_duration_sec, 30.0);
        assert_eq!(cfg.tinyasr.language, "it");
        assert_eq!(cfg.tinyasr.model_dir, "tinyasr-models");
        assert_eq!(cfg.effective_mode(), Mode::PushClipboard);
        assert!(!cfg.autostart);
    }

    #[test]
    fn legacy_output_listening_maps_to_single_mode() {
        let cases = [
            ("clipboard", "push", Mode::PushClipboard),
            ("live", "push", Mode::PushLive),
            ("clipboard", "continuous", Mode::ContinuousClipboard),
            ("live", "continuous", Mode::ContinuousLive),
        ];
        for (out, listen, expected) in cases {
            let json = format!(
                r#"{{"output": {{"mode": "{out}"}}, "listening": {{"mode": "{listen}"}}}}"#
            );
            let mut cfg: Config = serde_json::from_str(&json).unwrap();
            cfg.migrate_legacy();
            assert_eq!(cfg.effective_mode(), expected);
        }
        let mut cfg: Config = serde_json::from_str(r#"{"mode": "continuous_live"}"#).unwrap();
        cfg.migrate_legacy();
        assert_eq!(cfg.effective_mode(), Mode::ContinuousLive);
        assert!(!Mode::PushClipboard.continuous() && !Mode::PushClipboard.streaming());
        assert!(Mode::ContinuousClipboard.continuous() && !Mode::ContinuousClipboard.live());
        assert!(Mode::PushLive.live() && !Mode::PushLive.continuous());
    }
}
