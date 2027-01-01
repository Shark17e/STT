# STT - Dettatura Vocale Offline

Trascrivi la voce in testo con TinyASR (modello di Telegram, 100% locale) e incolla il risultato nella finestra attiva. Funziona interamente in system tray, senza finestre visibili. Scritto in Rust: un solo `STT.exe` da ~2 MB.

## Funzionamento

1. Premi l'hotkey (default: **Ctrl+Shift+Spazio**, oppure il tasto Copilot se configurato)
2. Parla al microfono (nessuna finestrella: il testo va direttamente nella finestra attiva)
3. Il comportamento dipende dalla **Modalità** scelta dal menu tray:

| Modalità | Avvio / arresto | Dove va il testo |
|----------|-----------------|------------------|
| `Push → incolla alla fine` | premi; si ferma col silenzio (1.5s), col secondo tasto o a 30s | alla fine trascrive tutto e incolla con Ctrl+V (massima precisione) |
| `Push → scrive live` | come sopra | scrive subito le parole nella finestra attiva e le corregge sul posto (Backspace + riscrittura) finché non sono definitive, come la dettatura live di Telegram |
| `Continuo → incolla a ogni frase` | premi per avviare, ripremi per fermare; resta in ascolto anche nei silenzi | ogni frase riconosciuta viene incollata subito con Ctrl+V |
| `Continuo → scrive live` | come sopra | come `Push → scrive live`, ma l'ascolto continua finché non ripremi l'hotkey |

## Lingue e modelli

TinyASR copre **73 lingue** (94 codici con varianti di scrittura/dialetto, es. arabo con 12 varianti, cinese semplificato/tradizionale) in **37 pacchetti** da ~30–38 MB.

- Al primo avvio scarica il pacchetto della lingua attiva (`it` di default: `en-es-it-pt.tzf.gz`, 30,7 MB) e il rilevatore di voce (`silero_vad.onnx.gz`, 1,8 MB), verificati con SHA-256.
- Dal menu tray **Lingua** scegli un'altra lingua: il pacchetto viene scaricato al momento (progresso nel tooltip dell'icona) e riusato agli avvii successivi. Un pacchetto può coprire più lingue (es. `es`/`it`/`pt` insieme).
- I modelli stanno in `tinyasr-models/` accanto all'exe. Tutti i pacchetti insieme ~1,3 GB; non serve scaricarli tutti.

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

Tutte le impostazioni si cambiano dal **menu contestuale** della system tray:

| Voce menu | Cosa fa |
|-----------|---------|
| _Lingua_ | Sceglie la lingua di trascrizione (sottomenu per le varianti) |
| _Modalità_ | Una delle 4 modalità della tabella sopra |
| _Modificatori_ | CTRL / SHIFT / ALT / WIN per l'hotkey |
| _Tasto_ | Tasto dell'hotkey (es. Space, F1-F12, Copilot) |
| _Tasto → Rileva tasto..._ | Cattura la combinazione premuta: una finestrella mostra in diretta i tasti (es. `Win+Shift+F23` o `Menu (tasto destro)`) e la salva come hotkey. `Esc` annulla |
| _Esci_ | Termina il programma |

Oppure modifica manualmente `config.json` accanto all'exe:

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
  "mode": "push_clipboard"
}
```

Valori di `mode`: `push_clipboard`, `push_live`, `continuous_clipboard`, `continuous_live`. I vecchi campi `output`/`listening` vengono convertiti automaticamente.

`threads: 0` = usa tutti i core disponibili. I campi della vecchia sezione `whisper` vengono ignorati: un `config.json` esistente continua a funzionare.

### Tasto Copilot

Se la tastiera ha il tasto Copilot:

- Se il tasto invia `Win+Shift+F23` (Windows 11): click destro sull'icona → _Tasto_ → `copilot`; il programma lo intercetta e lo sopprime.
- Se il tasto invia un altro codice (su alcune tastiere diventa il tasto Menu, cioè il "tasto destro" che apre il menu contestuale): click destro sull'icona → _Tasto_ → **Rileva tasto...**, premi il tasto Copilot e vedrai comparire il nome riconosciuto (es. `Menu (tasto destro)`); rilasciato, diventa l'hotkey e il tasto viene soppresso.
- Non serve software aggiuntivo (PowerToys/AutoHotkey).

## Struttura cartelle

```
STT/
├── Cargo.toml             # Dipendenze Rust
├── build.rs               # Icona dell'exe (ThaSkull.ico)
├── src/
│   ├── main.rs            # Avvio, loop tray, flusso registra → trascrivi/scrivi
│   ├── config.rs          # Caricamento/salvataggio config.json
│   ├── hotkey.rs          # Hook globale tastiera (Copilot e hotkey generiche)
│   ├── live.rs            # Dettatura live stile Telegram (provvisorio corretto sul posto)
│   ├── recorder.rs        # Cattura microfono (cpal) con silence detection
│   ├── models.rs          # Elenco lingue, download/verifica modelli, trascrizione TinyASR
│   ├── paster.rs          # Appunti + Ctrl+V, scrittura Unicode e Backspace simulati
│   └── tray.rs            # Icona system tray, menu, icone di stato
├── assets/
│   └── models.json        # Elenco pacchetti lingua (URL, dimensione, SHA-256)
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

**STT** is an offline speech-to-text dictation app for Windows written in Rust, powered by [TinyASR](https://github.com/dkaraush/tinyasr) (by Telegram, Apache-2.0). It covers 73 languages (94 codes including script/dialect variants); each ~30–38 MB language pack is downloaded automatically into `tinyasr-models/` next to the exe on first use.

- Single ~2.4 MB `STT.exe`, no installer; lives in the system tray.
- Global hotkey: `Ctrl+Shift+Space` by default, the Copilot key, or any key captured with _Tasto → Rileva tasto…_.
- Four modes (tray menu → _Modalità_):
  - **Push → paste at the end**: press, speak; stops after 1.5 s of silence, on second press or at 30 s, then transcribes the full recording and pastes it with Ctrl+V.
  - **Push → live typing**: same stop rules, but words are typed into the active window and corrected in place as the model revises them (Telegram-style).
  - **Continuous → paste every sentence**: press once to listen, press again to stop; each finalized sentence is pasted immediately with Ctrl+V.
  - **Continuous → live typing**: press once to start/stop; live typing with in-place corrections.
- Config: `config.json` next to the exe (hotkey, language, audio thresholds, `mode`); see the Italian sections above for details.
- Build: `cargo build --release` (Rust + MSVC toolchain). Tests: `cargo test`.

License: MIT. TinyASR engine and models are Apache-2.0; Silero VAD is MIT.
