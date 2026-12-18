mod audio;
mod diag;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::time::{Duration, Instant};

use audio::{Capture, DynError, WHISPER_SAMPLE_RATE, dbfs};
use diag::Diag;

const OUT_DIR: &str = "audio";
const OUT_FILE: &str = "audio/captura.wav";
/// Pico objetivo tras normalizar y ganancia máxima (~30 dB) para no inflar solo ruido.
const NORM_TARGET: f32 = 0.9;
const NORM_MAX_GAIN: f32 = 31.6;

fn main() -> Result<(), DynError> {
    let running = Arc::new(AtomicBool::new(true));
    {
        let running = running.clone();
        ctrlc::set_handler(move || running.store(false, Ordering::SeqCst))?;
    }

    let capture = Capture::start_default()?;
    println!(
        "Micrófono: {} | {} Hz | {} canal(es) | formato {} | buffer {}",
        capture.device_name,
        capture.sample_rate,
        capture.channels,
        capture.sample_format,
        capture.buffer_size
    );
    println!("Habla ahora. Ctrl+C para terminar y guardar.\n");

    let mut recorded: Vec<f32> = Vec::new();
    let mut diag = Diag::new(capture.channels);
    while running.load(Ordering::SeqCst) {
        match capture.rx.recv_timeout(Duration::from_millis(100)) {
            Ok(block) => {
                diag.update(&block);
                print_meter(audio::rms(&block.mono));
                recorded.extend_from_slice(&block.mono);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    println!("\n\nCaptura detenida.");

    if recorded.is_empty() {
        println!("No se capturó audio.");
        return Ok(());
    }

    diag.report(capture.sample_rate);

    let t = Instant::now();
    let mut samples = audio::resample_to_16k(&recorded, capture.sample_rate)?;
    println!(
        "\nResampleo {} Hz -> {} Hz: {} -> {} muestras en {} ms",
        capture.sample_rate,
        WHISPER_SAMPLE_RATE,
        recorded.len(),
        samples.len(),
        t.elapsed().as_millis()
    );

    let peak_before = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    let gain = audio::normalize_peak(&mut samples, NORM_TARGET, NORM_MAX_GAIN);
    println!(
        "Normalización: pico {:.1} dBFS -> {:.1} dBFS (ganancia {:+.1} dB{})",
        dbfs(peak_before),
        dbfs(peak_before * gain),
        dbfs(gain),
        if gain >= NORM_MAX_GAIN { ", LIMITADA: señal demasiado baja" } else { "" }
    );
    save_wav(&samples)?;
    println!(
        "Guardado {OUT_FILE}: {:.1} s, {} Hz mono",
        samples.len() as f32 / WHISPER_SAMPLE_RATE as f32,
        WHISPER_SAMPLE_RATE
    );
    Ok(())
}

/// Medidor de nivel en una sola línea.
fn print_meter(rms: f32) {
    let level = ((rms * 8.0).min(1.0) * 40.0) as usize;
    print!("\r[{:<40}] {:.3} ({:6.1} dBFS)", "#".repeat(level), rms, dbfs(rms));
    let _ = std::io::stdout().flush();
}

fn save_wav(samples: &[f32]) -> Result<(), DynError> {
    fs::create_dir_all(Path::new(OUT_DIR))?;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: WHISPER_SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(OUT_FILE, spec)?;
    for &s in samples {
        writer.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
    }
    writer.finalize()?;
    Ok(())
}
