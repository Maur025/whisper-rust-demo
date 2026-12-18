//! Captura del micrófono por defecto y conversión a PCM f32 mono 16 kHz
//! (formato que espera Whisper).

use std::error::Error;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use audioadapter_buffers::direct::InterleavedSlice;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, Stream};
use rubato::{Fft, FixedSync, Resampler};

pub const WHISPER_SAMPLE_RATE: u32 = 16_000;

pub type DynError = Box<dyn Error + Send + Sync>;

/// Bloque capturado en un callback: mono mezclado más estadísticas por canal original.
pub struct Block {
    /// Instante en que corrió el callback (para medir huecos/jitter).
    pub at: Instant,
    pub mono: Vec<f32>,
    /// Pico absoluto por canal.
    pub ch_peak: Vec<f32>,
    /// Suma de cuadrados por canal.
    pub ch_energy: Vec<f64>,
    /// Muestras crudas con |x| >= 0.999 (clipping).
    pub clipped: u32,
}

/// Captura activa. Mientras viva, `rx` recibe bloques mono f32 a `sample_rate`.
pub struct Capture {
    pub rx: Receiver<Block>,
    pub sample_rate: u32,
    pub channels: usize,
    pub sample_format: String,
    pub buffer_size: String,
    pub device_name: String,
    _stream: Stream,
}

impl Capture {
    pub fn start_default() -> Result<Self, DynError> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or("no se encontró micrófono por defecto")?;
        let device_name = device.id().map(|id| id.to_string()).unwrap_or_default();
        let config = device.default_input_config()?;
        let sample_rate: u32 = config.sample_rate() as u32;
        let channels = config.channels() as usize;
        let sample_format = format!("{}", config.sample_format());
        let buffer_size = format!("{:?}", config.buffer_size());

        let (tx, rx) = mpsc::channel::<Block>();
        let err_fn = |err| eprintln!("error en stream de audio: {err}");

        macro_rules! build {
            ($t:ty) => {
                device.build_input_stream(
                    config.clone().into(),
                    move |data: &[$t], _: &_| {
                        let _ = tx.send(to_block(data, channels));
                    },
                    err_fn,
                    None,
                )?
            };
        }

        let stream = match config.sample_format() {
            SampleFormat::F32 => build!(f32),
            SampleFormat::I16 => build!(i16),
            SampleFormat::I32 => build!(i32),
            SampleFormat::U16 => build!(u16),
            other => return Err(format!("formato de muestra no soportado: {other}").into()),
        };
        stream.play()?;

        Ok(Self { rx, sample_rate, channels, sample_format, buffer_size, device_name, _stream: stream })
    }
}

/// Convierte muestras interleaved de cualquier formato a un `Block`
/// (mono = promedio de canales, más pico/energía por canal).
fn to_block<T: Sample>(data: &[T], channels: usize) -> Block
where
    f32: FromSample<T>,
{
    let mut mono = Vec::with_capacity(data.len() / channels);
    let mut ch_peak = vec![0f32; channels];
    let mut ch_energy = vec![0f64; channels];
    let mut clipped = 0u32;
    for frame in data.chunks_exact(channels) {
        let mut sum = 0f32;
        for (i, &s) in frame.iter().enumerate() {
            let v = f32::from_sample(s);
            sum += v;
            ch_peak[i] = ch_peak[i].max(v.abs());
            ch_energy[i] += (v * v) as f64;
            if v.abs() >= 0.999 {
                clipped += 1;
            }
        }
        mono.push(sum / channels as f32);
    }
    Block { at: Instant::now(), mono, ch_peak, ch_energy, clipped }
}

/// Normaliza el pico a `target` (0..1). La ganancia se limita a `max_gain`
/// para no amplificar solo ruido. Devuelve la ganancia aplicada (lineal).
pub fn normalize_peak(samples: &mut [f32], target: f32, max_gain: f32) -> f32 {
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    if peak < 1e-6 {
        return 1.0;
    }
    let gain = (target / peak).min(max_gain);
    for s in samples.iter_mut() {
        *s *= gain;
    }
    gain
}

/// Nivel en dBFS (relativo a escala completa 1.0).
pub fn dbfs(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// Remuestrea audio mono f32 de `from_rate` a 16 kHz.
pub fn resample_to_16k(mono: &[f32], from_rate: u32) -> Result<Vec<f32>, DynError> {
    if from_rate == WHISPER_SAMPLE_RATE {
        return Ok(mono.to_vec());
    }
    let mut resampler = Fft::<f32>::new(
        from_rate as usize,
        WHISPER_SAMPLE_RATE as usize,
        1024,
        1,
        FixedSync::Input,
    )?;
    let input = InterleavedSlice::new(mono, 1, mono.len())?;
    let out = resampler.process_all(&input, mono.len(), None)?;
    Ok(out.take_data())
}

/// Valor RMS de un bloque de muestras.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}
