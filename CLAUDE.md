# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this
repository.

## Arquitectura

Demo en Rust (edition 2024) para alimentar Whisper. Estado actual: solo captura de audio;
`whisper-rs` está en `Cargo.toml` pero aún no se usa (no hay transcripción ni modelo).

- `src/main.rs`: bucle principal. Ctrl+C (`ctrlc`) baja un `AtomicBool`; el loop consume bloques de
  `Capture.rx` con `recv_timeout`, dibuja un medidor RMS, acumula todo en memoria, y al terminar
  remuestrea y guarda WAV 16-bit mono.
- `src/audio.rs`: `Capture::start_default()` abre el input por defecto con `cpal`, soporta
  F32/I16/I32/U16 (macro `build!`), mezcla a mono promediando canales (`to_mono`) y envía `Vec<f32>`
  por `mpsc` desde el callback de audio. `resample_to_16k` usa `rubato` (`Fft`) con
  `audioadapter-buffers`.
- Formato objetivo de Whisper: PCM f32 mono 16 kHz (`WHISPER_SAMPLE_RATE`). La captura va a la tasa
  nativa del dispositivo y se remuestrea una sola vez al final.
- `audio/` (salida) y `target/` están en `.gitignore`.

## Notas

- Strings de UI y comentarios están en español; mantener ese estilo.
- Error común: `DynError = Box<dyn Error + Send + Sync>` (definido en `audio.rs`).
- Las APIs de `cpal` 0.18 y `rubato` 5 difieren de versiones previas (p. ej. `device.id()`,
  `Fft::new(..., FixedSync::Input)`, `process_all`); verificar contra la versión en `Cargo.lock`
  antes de copiar ejemplos antiguos.
