#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod config;
mod hotkey;
mod live;
mod models;
mod paster;
mod recorder;
mod tray;

use config::{Config, HotkeyConfig};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tray_icon::menu::MenuEvent;
use tray_icon::TrayIcon;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

struct Loaded {
    models: Arc<tinyasr::Models>,
    lang: String,
}

struct Shared {
    ui: Sender<tray::UiMsg>,
    config: Mutex<Config>,
    model: Mutex<Option<Loaded>>,
    recording: AtomicBool,
    stop: AtomicBool,
    busy: AtomicBool,
    load_gen: AtomicU64,
    base_dir: PathBuf,
    config_path: PathBuf,
}

impl Shared {
    fn rebuild_menu(&self, tray: &TrayIcon) {
        let cfg = self.config.lock().unwrap().clone();
        tray.set_menu(Some(Box::new(tray::build_menu(&cfg, &self.base_dir))));
    }
}

fn message_box(text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from("STT - Errore"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn spawn_load(shared: &Arc<Shared>, input: String) {
    let gen = shared.load_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let s = shared.clone();
    thread::spawn(move || {
        let (dir, threads) = {
            let cfg = s.config.lock().unwrap();
            let dir = config::models_dir(&s.base_dir, &cfg);
            let threads = if cfg.tinyasr.threads == 0 {
                thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
            } else {
                cfg.tinyasr.threads
            };
            (dir, threads)
        };
        let ui = s.ui.clone();
        let res = models::load(&dir, &input, threads, &|label, pct| {
            let _ = ui.send(tray::UiMsg::Progress { label: label.to_string(), pct });
        });
        if s.load_gen.load(Ordering::SeqCst) != gen {
            return; // richiesta più recente nel frattempo
        }
        match res {
            Ok((code, m)) => {
                *s.model.lock().unwrap() = Some(Loaded { models: Arc::new(m), lang: code });
                let _ = s.ui.send(tray::UiMsg::Status(tray::Status::Idle));
            }
            Err(e) => {
                eprintln!("Errore modello: {e}");
                let msg: String = e.chars().take(60).collect();
                let _ = s.ui.send(tray::UiMsg::Status(tray::Status::Error(msg)));
            }
        }
    });
}

fn on_hotkey(shared: &Arc<Shared>) {
    if shared.recording.load(Ordering::SeqCst) {
        shared.stop.store(true, Ordering::SeqCst);
        return;
    }
    if shared.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let s = shared.clone();
    thread::spawn(move || {
        work(&s);
        s.busy.store(false, Ordering::SeqCst);
    });
}

/// Incolla le parole nuove rispetto a `emitted` (modalità Continuo → incolla a ogni frase).
fn emit_new(words: &[tinyasr::Word], emitted: &mut usize) {
    if words.len() <= *emitted {
        return;
    }
    let delta = live::join_words(words[*emitted..].iter(), *emitted > 0);
    *emitted = words.len();
    if delta.is_empty() {
        return;
    }
    if let Err(e) = paster::paste_text(&delta) {
        eprintln!("Errore incolla: {e}");
    }
}

/// Gestisce un evento dello streaming: in Live aggiorna la casella con il provvisorio corretto,
/// in Continuo → Clipboard incolla le frasi definitivate.
fn handle_stream_event(
    ev: &tinyasr::Event,
    mode: config::Mode,
    typer: &mut Option<live::LiveTyper>,
    committed: &mut Vec<tinyasr::Word>,
    emitted: &mut usize,
) {
    if mode.live() {
        if let Some(t) = typer.as_mut() {
            if let Some(edit) = t.on_event(ev) {
                if !edit.is_empty() {
                    if let Err(e) = paster::apply_edit(edit.backspaces, &edit.text) {
                        eprintln!("Errore scrittura live: {e}");
                    }
                }
            }
        }
    } else if let tinyasr::Event::Commit(w) = ev {
        committed.extend(w.iter().cloned());
        emit_new(committed, emitted);
    }
}

fn work(shared: &Arc<Shared>) {
    let res = (|| -> Result<(), String> {
        let (audio_cfg, mode) = {
            let cfg = shared.config.lock().unwrap();
            (cfg.audio.clone(), cfg.effective_mode())
        };
        let loaded = {
            let guard = shared.model.lock().unwrap();
            guard.as_ref().map(|l| (l.models.clone(), l.lang.clone()))
        };
        let Some((models, lang)) = loaded else {
            return Err("Modello non caricato".to_string());
        };

        let _ = shared.ui.send(tray::UiMsg::Status(tray::Status::Recording));
        shared.stop.store(false, Ordering::SeqCst);
        shared.recording.store(true, Ordering::SeqCst);

        // Tutte le modalità tranne Push→Clipboard usano lo streaming per scrivere/incollare durante la dettatura.
        let mut session = if mode.streaming() {
            Some(
                tinyasr::Session::new(&models, &lang, Default::default())
                    .map_err(|e| format!("Sessione live: {e}"))?,
            )
        } else {
            None
        };
        let mut typer = if mode.live() {
            Some(live::LiveTyper::new())
        } else {
            None
        };
        let mut committed: Vec<tinyasr::Word> = Vec::new();
        let mut emitted = 0usize;
        let mut on_chunk = |pcm: &[f32]| {
            let Some(s) = session.as_mut() else { return };
            for ev in s.push(pcm) {
                handle_stream_event(&ev, mode, &mut typer, &mut committed, &mut emitted);
            }
        };

        let recorded = recorder::record(
            &audio_cfg,
            &shared.stop,
            mode.continuous(),
            !mode.streaming(),
            &mut on_chunk,
        );
        shared.recording.store(false, Ordering::SeqCst);

        // flush dello streaming: chiude le ultime parole
        if let Some(s) = session.as_mut() {
            for ev in s.finish() {
                handle_stream_event(&ev, mode, &mut typer, &mut committed, &mut emitted);
            }
        }

        let audio = recorded?;
        if mode != config::Mode::PushClipboard {
            let _ = shared.ui.send(tray::UiMsg::Status(tray::Status::Idle));
            return Ok(());
        }
        let Some(audio) = audio else {
            let _ = shared.ui.send(tray::UiMsg::Status(tray::Status::Idle));
            return Ok(());
        };
        let _ = shared.ui.send(tray::UiMsg::Status(tray::Status::Processing));
        let text = models::transcribe(&models, &lang, &audio)?;
        if !text.is_empty() {
            paster::paste_text(&text)?;
        }
        let _ = shared.ui.send(tray::UiMsg::Status(tray::Status::Idle));
        Ok(())
    })();
    if let Err(e) = res {
        eprintln!("Errore: {e}");
        let msg: String = e.chars().take(60).collect();
        let _ = shared.ui.send(tray::UiMsg::Status(tray::Status::Error(msg)));
    }
}

fn start_hotkey_for(shared: &Arc<Shared>, cfg: &HotkeyConfig) -> Result<hotkey::HotkeyHandle, String> {
    let s = shared.clone();
    let trigger = move || on_hotkey(&s);
    let sc = shared.clone();
    let on_capture = move |ev: hotkey::CaptureEvent| {
        let msg = match ev {
            hotkey::CaptureEvent::Preview(text) => tray::UiMsg::CapturePreview(text),
            hotkey::CaptureEvent::Done { key, modifiers } => {
                tray::UiMsg::CaptureDone { key, modifiers }
            }
            hotkey::CaptureEvent::Cancel => tray::UiMsg::CaptureCancel,
        };
        let _ = sc.ui.send(msg);
    };
    hotkey::start(cfg, trigger, on_capture)
}

fn apply_ui(tray: &TrayIcon, msg: tray::UiMsg) {
    let (color, tooltip) = match msg {
        tray::UiMsg::Status(tray::Status::Idle) => {
            (tray::COLOR_IDLE, "Dictate-Win - In ascolto".to_string())
        }
        tray::UiMsg::Status(tray::Status::Recording) => {
            (tray::COLOR_RECORDING, "Dictate-Win - Registrazione...".to_string())
        }
        tray::UiMsg::Status(tray::Status::Processing) => (
            tray::COLOR_PROCESSING,
            "Dictate-Win - Trascrizione in corso...".to_string(),
        ),
        tray::UiMsg::Status(tray::Status::Error(m)) => (
            tray::COLOR_ERROR,
            if m.is_empty() {
                "Dictate-Win - Errore".to_string()
            } else {
                format!("Dictate-Win - Errore: {m}")
            },
        ),
        tray::UiMsg::Progress { label, pct } => (
            tray::COLOR_PROCESSING,
            format!("Dictate-Win - Scarico {label} {pct}%"),
        ),
        _ => return,
    };
    let _ = tray.set_icon(Some(tray::make_icon(color)));
    let _ = tray.set_tooltip(Some(tooltip.as_str()));
}

fn restore_hotkey(shared: &Arc<Shared>, hk: &mut Option<hotkey::HotkeyHandle>) {
    if let Some(h) = hk.take() {
        h.stop();
    }
    let cfg = shared.config.lock().unwrap().hotkey.clone();
    match start_hotkey_for(shared, &cfg) {
        Ok(h) => *hk = Some(h),
        Err(e) => eprintln!("Errore registrazione hotkey: {e}"),
    }
}

fn main() {
    let base_dir = config::base_dir();
    let config_path = config::config_path(&base_dir);
    let cfg = match config::load(&config_path) {
        Ok(c) => c,
        Err(e) => {
            message_box(&format!("Errore caricamento config.json:\n{e}"));
            return;
        }
    };

    if let Err(e) = autostart::set_enabled(cfg.autostart) {
        eprintln!("Errore avvio automatico: {e}");
    }

    let (ui_tx, ui_rx) = mpsc::channel();
    let shared = Arc::new(Shared {
        ui: ui_tx,
        config: Mutex::new(cfg.clone()),
        model: Mutex::new(None),
        recording: AtomicBool::new(false),
        stop: AtomicBool::new(false),
        busy: AtomicBool::new(false),
        load_gen: AtomicU64::new(0),
        base_dir: base_dir.clone(),
        config_path,
    });

    let tray = match tray_icon::TrayIconBuilder::new()
        .with_menu(Box::new(tray::build_menu(&cfg, &base_dir)))
        .with_icon(tray::make_icon(tray::COLOR_IDLE))
        .with_tooltip("Dictate-Win - In ascolto")
        .build()
    {
        Ok(t) => t,
        Err(e) => {
            message_box(&format!("Errore icona tray:\n{e}"));
            return;
        }
    };

    let mut hk = match start_hotkey_for(&shared, &cfg.hotkey) {
        Ok(h) => Some(h),
        Err(e) => {
            eprintln!("Errore registrazione hotkey: {e}");
            None
        }
    };

    spawn_load(&shared, cfg.tinyasr.language.clone());

    let mut exit = false;
    let mut capture: Option<tray::CapturePopup> = None;
    let mut capture_close_at: Option<std::time::Instant> = None;
    let mut msg = MSG::default();
    loop {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            let id = ev.id.0.as_str();
            let was_capturing = hotkey::is_capturing();
            if was_capturing {
                hotkey::cancel_capture();
                if let Some(p) = capture.take() {
                    p.close();
                }
                capture_close_at = None;
                apply_ui(&tray, tray::UiMsg::Status(tray::Status::Idle));
            }
            if id == "exit" {
                exit = true;
                break;
            } else if id == "key:capture" {
                if was_capturing {
                    continue;
                }
                hotkey::start_capture();
                capture = None;
                if let Some(p) = tray::CapturePopup::show("Premi un tasto...") {
                    p.set_text("Premi un tasto...");
                    capture = Some(p);
                }
                capture_close_at = None;
                let _ = tray.set_tooltip(Some("Dictate-Win - Premi un tasto..."));
            } else if let Some(m) = id.strip_prefix("mod:") {
                {
                    let mut c = shared.config.lock().unwrap();
                    if let Some(i) = c
                        .hotkey
                        .modifiers
                        .iter()
                        .position(|x| x.eq_ignore_ascii_case(m))
                    {
                        c.hotkey.modifiers.remove(i);
                    } else {
                        c.hotkey.modifiers.push(m.to_string());
                    }
                    let _ = config::save(&shared.config_path, &c);
                }
                shared.rebuild_menu(&tray);
                restore_hotkey(&shared, &mut hk);
            } else if let Some(k) = id.strip_prefix("key:") {
                {
                    let mut c = shared.config.lock().unwrap();
                    c.hotkey.key = k.to_string();
                    let _ = config::save(&shared.config_path, &c);
                }
                shared.rebuild_menu(&tray);
                restore_hotkey(&shared, &mut hk);
            } else if let Some(code) = id.strip_prefix("lang:") {
                {
                    let mut c = shared.config.lock().unwrap();
                    c.tinyasr.language = code.to_string();
                    let _ = config::save(&shared.config_path, &c);
                }
                shared.rebuild_menu(&tray);
                spawn_load(&shared, code.to_string());
            } else if let Some(m) = id.strip_prefix("mode:") {
                {
                    let mut c = shared.config.lock().unwrap();
                    c.mode = m.to_string();
                    let _ = config::save(&shared.config_path, &c);
                }
                shared.rebuild_menu(&tray);
            } else if id == "autostart" {
                let mut c = shared.config.lock().unwrap();
                let next = !c.autostart;
                match autostart::set_enabled(next) {
                    Ok(()) => {
                        c.autostart = next;
                        let _ = config::save(&shared.config_path, &c);
                    }
                    Err(e) => {
                        eprintln!("Errore avvio automatico: {e}");
                        let msg: String = format!("Avvio automatico: {e}").chars().take(60).collect();
                        apply_ui(&tray, tray::UiMsg::Status(tray::Status::Error(msg)));
                    }
                }
                drop(c);
                shared.rebuild_menu(&tray);
            }
        }
        while let Ok(m) = ui_rx.try_recv() {
            match m {
                tray::UiMsg::CapturePreview(text) => {
                    if let Some(p) = &capture {
                        p.set_text(&text);
                    }
                    let _ = tray.set_tooltip(Some(format!("Dictate-Win - {text}").as_str()));
                }
                tray::UiMsg::CaptureDone { key, modifiers } => {
                    {
                        let mut c = shared.config.lock().unwrap();
                        c.hotkey.key = key.clone();
                        c.hotkey.modifiers = modifiers.clone();
                        let _ = config::save(&shared.config_path, &c);
                    }
                    shared.rebuild_menu(&tray);
                    restore_hotkey(&shared, &mut hk);
                    let combo = tray::combo_display(&modifiers, &key);
                    if let Some(p) = &capture {
                        p.set_text(&combo);
                    }
                    capture_close_at = Some(std::time::Instant::now() + Duration::from_millis(800));
                    apply_ui(&tray, tray::UiMsg::Status(tray::Status::Idle));
                }
                tray::UiMsg::CaptureCancel => {
                    if let Some(p) = capture.take() {
                        p.close();
                    }
                    capture_close_at = None;
                    apply_ui(&tray, tray::UiMsg::Status(tray::Status::Idle));
                }
                other => apply_ui(&tray, other),
            }
        }
        if let Some(t) = capture_close_at {
            if std::time::Instant::now() >= t {
                if let Some(p) = capture.take() {
                    p.close();
                }
                capture_close_at = None;
            }
        }
        if exit {
            break;
        }
        // shortcut: sveglia a polling ogni 15 ms invece di un event loop con notifica; sufficiente per la UI tray
        thread::sleep(Duration::from_millis(15));
    }
    if let Some(h) = hk.take() {
        h.stop();
    }
}
