# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this
repository.

## Arquitectura

Demo en Rust (edition 2024) para alimentar Whisper. Estado actual: captura de audio con diagnóstico y
normalización; `whisper-rs` está en `Cargo.toml` pero aún no se usa (no hay transcripción ni modelo).

- `src/main.rs`: bucle principal. Ctrl+C (`ctrlc`) baja un `AtomicBool`; el loop consume bloques de
  `Capture.rx` con `recv_timeout`, dibuja un medidor RMS, acumula todo en memoria, y al terminar
  remuestrea y guarda WAV 16-bit mono.
- `src/audio.rs`: `Capture::start_default()` abre el input por defecto con `cpal`, soporta
  F32/I16/I32/U16 (macro `build!`), mezcla a mono promediando canales (`to_block`) y envía `Block`
  (mono + pico/energía por canal + clipping + instante del callback) por `mpsc` desde el callback
  de audio. `resample_to_16k` usa `rubato` (`Fft`) con
  `audioadapter-buffers`.
- `src/diag.rs`: `Diag` acumula estadísticas de cada `Block` (pico/RMS por canal, piso de ruido p10,
  SNR, clipping, DC, huecos entre callbacks) e imprime reporte con avisos al terminar.
  `audio::normalize_peak` normaliza el pico a 0.9 (ganancia máx ~30 dB) antes de guardar el WAV.
- Formato objetivo de Whisper: PCM f32 mono 16 kHz (`WHISPER_SAMPLE_RATE`). La captura va a la tasa
  nativa del dispositivo y se remuestrea una sola vez al final.
- `audio/` (salida) y `target/` están en `.gitignore`.

## Notas

- La ganancia de entrada del micrófono (SO) es crítica: pico ideal -12..-6 dBFS, sin clipping. Para la
  app oficial hará falta un mecanismo de configuración de ganancia (ver README). El piso de ruido
  (p10) del diagnóstico solo es fiable con silencio en la grabación.
- Strings de UI y comentarios están en español; mantener ese estilo.
- Error común: `DynError = Box<dyn Error + Send + Sync>` (definido en `audio.rs`).
- Las APIs de `cpal` 0.18 y `rubato` 5 difieren de versiones previas (p. ej. `device.id()`,
  `Fft::new(..., FixedSync::Input)`, `process_all`); verificar contra la versión en `Cargo.lock`
  antes de copiar ejemplos antiguos.
