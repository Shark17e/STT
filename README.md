# STT - Dettatura Vocale Offline

**Italiano** | [English](#english)

Trascrivi la voce in testo con TinyASR (modello di Telegram, 100% locale) e incolla il risultato nella finestra attiva. Funziona interamente in system tray, senza finestre visibili. Scritto in Rust: un solo `STT.exe` da ~2 MB.

![Come si usa STT](docs/guida.png)

## Come si usa in 3 passi

1. Avvia `STT.exe`: appare l'icona nella system tray; al primo utilizzo scarica il modello della lingua attiva (serve internet una volta).
2. Premi l'hotkey (default: **Ctrl+Shift+Spazio**, oppure il tasto Copilot se configurato) e parla al microfono: nessuna finestrella, il testo va direttamente nella finestra attiva.
3. Si ferma da solo o ripremi l'hotkey: dipende dalla **Modalità** scelta dal menu tray.

## Modalità

Le 4 modalità si scelgono da **click destro sull'icona nella tray -> Modalità** (oppure in `config.json`, campo `mode`); la scelta viene salvata subito.

![Le 4 modalità di dettatura](docs/modalita.png)

| Modalità | Avvio / arresto | Dove va il testo |
|----------|-----------------|------------------|
| `Push → incolla alla fine` (`push_clipboard`) | premi; si ferma col silenzio (1,5 s), col secondo tasto o a 30 s | alla fine trascrive tutto e incolla con Ctrl+V (massima precisione) |
| `Push → scrive live` (`push_live`) | come sopra | scrive subito le parole nella finestra attiva e le corregge sul posto (Backspace + riscrittura) finché non sono definitive, come la dettatura live di Telegram |
| `Continuo → incolla a ogni frase` (`continuous_clipboard`) | premi per avviare, ripremi per fermare; resta in ascolto anche nei silenzi | ogni frase riconosciuta viene incollata subito con Ctrl+V |
| `Continuo → scrive live` (`continuous_live`) | come sopra | come `Push → scrive live`, ma l'ascolto continua finché non ripremi l'hotkey |

## Opzioni del menu tray

Click destro sull'icona di STT nella system tray. Le prime tre righe mostrano solo informazioni: nome (`Dictate-Win`), hotkey attuale (`Hotkey: ...`) e cartella base (`Base: ...`).

| Voce menu | Cosa fa |
|-----------|---------|
| **Lingua** | Sceglie la lingua di trascrizione (73 lingue, sottomenu per le varianti). Se il pacchetto manca viene scaricato al momento, con avanzamento nell'icona; i modelli restano in `tinyasr-models/` |
| **Modalità** | Sceglie una delle 4 modalità della tabella sopra |
| **Modificatori** | Spunta i modificatori dell'hotkey: CTRL, SHIFT, ALT, WIN |
| **Tasto** | Sceglie il tasto dell'hotkey (es. Space, F1-F12, Copilot) |
| **Tasto → Rileva tasto...** | Cattura la combinazione premuta: una finestrella mostra in diretta i tasti (es. `Win+Shift+F23` o `Menu (tasto destro)`) e la salva come hotkey. `Esc` annulla |
| **Avvia all'avvio di Windows** | Voce con spunta: se attiva, avvia STT automaticamente all'accesso dell'utente aggiungendo `STT` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; se disattivata rimuove la voce |
| **Esci** | Termina il programma |

## Lingue e modelli

TinyASR copre **73 lingue** (94 codici con varianti di scrittura/dialetto, es. arabo con 12 varianti, cinese semplificato/tradizionale) in **37 pacchetti** da ~30–38 MB.

- Al primo avvio scarica il pacchetto della lingua attiva (`it` di default: `en-es-it-pt.tzf.gz`, 30,7 MB) e il rilevatore di voce (`silero_vad.onnx.gz`, 1,8 MB), verificati con SHA-256.
- Dal menu tray **Lingua** scegli un'altra lingua: il pacchetto viene scaricato al momento (progresso nel tooltip dell'icona) e riusato agli avvii successivi. Un pacchetto può coprire più lingue (es. `es`/`it`/`pt` insieme).
- I modelli stanno in `tinyasr-models/` accanto all'exe. Tutti i pacchetti insieme ~1,3 GB; non serve scaricarli tutti.
- Privacy: audio e testo restano sul PC, non vengono salvati né inviati. Internet serve solo a scaricare i modelli.

## Installazione

### Da release

1. Scarica `STT.exe` da [GitHub Releases](https://github.com/Shark17e/STT/releases/latest)
2. Mettilo in una cartella (es. `C:\Programmi\STT\`) e avvialo: appare l'icona nella system tray
3. Se il modello non è presente, viene scaricato automaticamente (serve internet una volta)
4. Premi l'hotkey per dettare

### Build da sorgente

Requisiti: Windows 11 x64, [Rust](https://rustup.rs) (toolchain MSVC) e Visual Studio Build Tools (linker C++).

```powershell
cargo build --release
# l'exe singolo è in target\release\STT.exe
```

I test si eseguono con `cargo test`.

## Configurazione

Tutte le impostazioni si cambiano dal **menu contestuale** della system tray (vedi *Opzioni del menu tray*), oppure modificando `config.json` accanto all'exe:

```json
{
  "hotkey": {
    "modifiers": ["ctrl", "shift"],
    "key": "space"
  },
  "tinyasr": {
    "language": "it",
    "model_dir": "tinyasr-models",
    "threads": 0
  },
  "audio": {
    "sample_rate": 16000,
    "silence_threshold": 0.03,
    "silence_duration_sec": 1.5,
    "min_duration_sec": 0.5,
    "max_duration_sec": 30
  },
  "mode": "push_clipboard",
  "autostart": false
}
```

Valori di `mode`: `push_clipboard`, `push_live`, `continuous_clipboard`, `continuous_live`. I vecchi campi `output`/`listening` vengono convertiti automaticamente.

`autostart: true` avvia STT all'accesso di Windows (stessa voce di menu **Avvia all'avvio di Windows**); all'avvio dell'app la voce di registro viene riallineata al valore di `autostart` (anche se sposti l'exe in un'altra cartella).

`threads: 0` = usa tutti i core disponibili. I campi della vecchia sezione `whisper` vengono ignorati: un `config.json` esistente continua a funzionare.

### Tasto Copilot

Se la tastiera ha il tasto Copilot:

- Se il tasto invia `Win+Shift+F23` (Windows 11): click destro sull'icona -> _Tasto_ -> `copilot`; il programma lo intercetta e lo sopprime.
- Se il tasto invia un altro codice (su alcune tastiere diventa il tasto Menu, cioè il "tasto destro" che apre il menu contestuale): click destro sull'icona -> _Tasto_ -> **Rileva tasto...**, premi il tasto Copilot e vedrai comparire il nome riconosciuto (es. `Menu (tasto destro)`); rilasciato, diventa l'hotkey e il tasto viene soppresso.
- Non serve software aggiuntivo (PowerToys/AutoHotkey).

## Struttura cartelle

```
STT/
├── Cargo.toml             # Dipendenze Rust
├── build.rs               # Icona dell'exe (ThaSkull.ico)
├── src/
│   ├── main.rs            # Avvio, loop tray, flusso registra → trascrivi/scrivi
│   ├── autostart.rs       # Avvio automatico all'accesso (registro HKCU Run)
│   ├── config.rs          # Caricamento/salvataggio config.json
│   ├── hotkey.rs          # Hook globale tastiera (Copilot e hotkey generiche)
│   ├── live.rs            # Dettatura live stile Telegram (provvisorio corretto sul posto)
│   ├── recorder.rs        # Cattura microfono (cpal) con silence detection
│   ├── models.rs          # Elenco lingue, download/verifica modelli, trascrizione TinyASR
│   ├── paster.rs          # Appunti + Ctrl+V, scrittura Unicode e Backspace simulati
│   └── tray.rs            # Icona system tray, menu, icone di stato
├── assets/
│   └── models.json        # Elenco pacchetti lingua (URL, dimensione, SHA-256)
├── docs/
│   ├── guida.png          # Guida visiva: tray, menu e 3 passi (italiano/inglese)
│   └── modalita.png       # Le 4 modalità a confronto (italiano/inglese)
├── config.json            # Impostazioni utente
├── tinyasr-models/        # Modelli TinyASR (scaricati)
└── LICENSE
```

## Risoluzione problemi

| Problema | Soluzione |
|----------|-----------|
| **Nessun audio registrato** | Controlla che il microfono sia abilitato in Windows → Impostazioni → Sistema → Suono |
| **Trascrizione vuota** | Abbassa `silence_threshold` in config.json (es. 0.01). Parla più vicino al microfono |
| **Il tasto Copilot non funziona** | Verifica che la tastiera abbia un tasto Copilot fisico. Prova `Win+Shift+F23` o configura un altro hotkey |
| **Modello non caricato** | Controlla la connessione (il download avviene al primo avvio) e che `tinyasr-models/` sia scrivibile accanto all'exe |
| **Antivirus blocca l'exe** | Aggiungi un'eccezione o builda da sorgente |

## Licenza

MIT. TinyASR (motore e modelli) è Apache 2.0; Silero VAD è MIT.

---

## English

**STT** is an offline speech-to-text dictation app for Windows written in Rust, powered by [TinyASR](https://github.com/dkaraush/tinyasr) (by Telegram, Apache-2.0). It covers 73 languages (94 codes including script/dialect variants); each ~30–38 MB language pack is downloaded automatically into `tinyasr-models/` next to the exe on first use. It runs entirely in the system tray with no visible windows: a single ~2.4 MB `STT.exe`.

![How to use STT](docs/guida.png)

### Quick start

1. Run `STT.exe`: the tray icon appears and the active language model is downloaded on first use (internet needed once).
2. Press the hotkey (default: **Ctrl+Shift+Space**, or the Copilot key if configured) and speak: no popup, text goes straight into the active window.
3. It stops by itself or when you press the hotkey again, depending on the selected **Mode**.

### Modes

Pick a mode from **right-click on the tray icon -> Modalità** (or in `config.json`, `mode` field); the choice is saved immediately.

![The 4 dictation modes](docs/modalita.png)

| Mode (`mode` value) | Start / stop | Output |
|---------------------|--------------|--------|
| **Push → paste at the end** (`push_clipboard`) | Press; stops after 1.5 s of silence, on second press or at 30 s | Transcribes the whole recording at the end and pastes it with Ctrl+V (best accuracy) |
| **Push → live typing** (`push_live`) | Same stop rules as above | Types words into the active window and corrects them in place (Backspace + rewrite) until final, Telegram-style |
| **Continuous → paste every sentence** (`continuous_clipboard`) | Press once to start, press again to stop; keeps listening through pauses | Each recognized sentence is pasted immediately with Ctrl+V |
| **Continuous → live typing** (`continuous_live`) | Same as above | Like Push → live typing, but listening continues until you press the hotkey again |

### Tray menu options

Right-click the STT tray icon. The first three rows are read-only info: name (`Dictate-Win`), current hotkey (`Hotkey: ...`) and base folder (`Base: ...`).

| Menu item | What it does |
|-----------|--------------|
| **Lingua** | Chooses the transcription language (73 languages, submenu for variants). A missing pack is downloaded on the spot with progress on the tray icon; models are kept in `tinyasr-models/` |
| **Modalità** | Chooses one of the 4 modes in the table above |
| **Modificatori** | Checks the hotkey modifiers: CTRL, SHIFT, ALT, WIN |
| **Tasto** | Chooses the hotkey key (e.g. Space, F1-F12, Copilot) |
| **Tasto → Rileva tasto...** | Captures the pressed combination: a small window shows keys live (e.g. `Win+Shift+F23` or `Menu (tasto destro)`) and saves it as the hotkey. `Esc` cancels |
| **Avvia all'avvio di Windows** | Checkable item: when checked, starts STT automatically at user login by adding `STT` to `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; when unchecked, removes it |
| **Esci** | Quits the app |

### Configuration, Copilot key, build

- Config: `config.json` next to the exe (hotkey, language, audio thresholds, `mode`, `autostart`). `mode` values: `push_clipboard`, `push_live`, `continuous_clipboard`, `continuous_live`; old `output`/`listening` fields are converted automatically. `autostart: true` starts STT at Windows login (same as **Avvia all'avvio di Windows** in the tray menu). `threads: 0` uses all available cores.
- Copilot key: set _Tasto_ to `copilot` if it sends `Win+Shift+F23`; otherwise use _Tasto → Rileva tasto..._ and press it (it may appear as `Menu (tasto destro)`). No extra software (PowerToys/AutoHotkey) needed.
- Privacy: audio and text stay on your PC, never saved or uploaded. Internet is used only to download models.
- Build: `cargo build --release` (Rust + MSVC toolchain). Tests: `cargo test`.
- Docs images: `docs/guida.png` (usage, tray menu) and `docs/modalita.png` (modes), bilingual Italian/English.

License: MIT. TinyASR engine and models are Apache-2.0; Silero VAD is MIT.
