//! Captura del micrófono por defecto y conversión a PCM f32 mono 16 kHz
//! (formato que espera Whisper).

use std::error::Error;
use std::sync::mpsc::{self, Receiver};

use audioadapter_buffers::direct::InterleavedSlice;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, Stream};
use rubato::{Fft, FixedSync, Resampler};

pub const WHISPER_SAMPLE_RATE: u32 = 16_000;

pub type DynError = Box<dyn Error + Send + Sync>;

/// Captura activa. Mientras viva, `rx` recibe bloques mono f32 a `sample_rate`.
pub struct Capture {
    pub rx: Receiver<Vec<f32>>,
    pub sample_rate: u32,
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

        let (tx, rx) = mpsc::channel::<Vec<f32>>();
        let err_fn = |err| eprintln!("error en stream de audio: {err}");

        macro_rules! build {
            ($t:ty) => {
                device.build_input_stream(
                    config.clone().into(),
                    move |data: &[$t], _: &_| {
                        let _ = tx.send(to_mono(data, channels));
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

        Ok(Self { rx, sample_rate, device_name, _stream: stream })
    }
}

/// Convierte muestras interleaved de cualquier formato a mono f32 (promedio de canales).
fn to_mono<T: Sample>(data: &[T], channels: usize) -> Vec<f32>
where
    f32: FromSample<T>,
{
    data.chunks(channels)
        .map(|frame| frame.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / channels as f32)
        .collect()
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
