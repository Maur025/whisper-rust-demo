# Whisper with rust demo

## Comandos

- Compilar: `cargo build`
- Ejecutar: `cargo run` (graba del micrófono por defecto; Ctrl+C termina y guarda
  `audio/captura.wav`)
- Lint/format: `cargo clippy`, `cargo fmt`
- No hay tests aún (`cargo test` correría tests unitarios si se añaden; uno solo:
  `cargo test <nombre>`)
## Notas para la app oficial

- **Ganancia de audio configurable:** la calidad de la captura depende mucho del nivel de entrada
  del micrófono. Con ganancia baja la voz queda cerca del piso de ruido y la normalización posterior
  amplifica ese ruido; con ganancia alta hay clipping (no recuperable). La app oficial necesita un
  mecanismo para configurar/ajustar la ganancia (y avisar al usuario), no depender del SO.
- Rango sano observado: pico de voz entre -12 y -6 dBFS, 0 muestras con clipping, piso de ruido
  < -50 dBFS. Con picos de -15 dBFS la normalización (+15 dB) todavía rinde bien para Whisper.
- Al terminar cada captura se imprime un diagnóstico (niveles, ruido, SNR, clipping, canales,
  huecos entre callbacks) con avisos; sirve como base para esa calibración.
- Pendiente: el piso de ruido (p10) solo es fiable si hay silencio en la grabación; considerar una
  calibración de ~2 s en silencio al inicio.
