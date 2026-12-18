//! Diagnóstico de captura: niveles, ruido, canales, clipping y huecos entre bloques.

use std::time::{Duration, Instant};

use crate::audio::{Block, dbfs};

pub struct Diag {
    start: Instant,
    first: Option<Instant>,
    last: Option<Instant>,
    max_gap: Duration,
    blocks: usize,
    frames: u64,
    min_block: usize,
    max_block: usize,
    clipped: u64,
    peak: f32,
    sum: f64,
    energy: f64,
    ch_peak: Vec<f32>,
    ch_energy: Vec<f64>,
    block_rms: Vec<f32>,
}

impl Diag {
    pub fn new(channels: usize) -> Self {
        Self {
            start: Instant::now(),
            first: None,
            last: None,
            max_gap: Duration::ZERO,
            blocks: 0,
            frames: 0,
            min_block: usize::MAX,
            max_block: 0,
            clipped: 0,
            peak: 0.0,
            sum: 0.0,
            energy: 0.0,
            ch_peak: vec![0.0; channels],
            ch_energy: vec![0.0; channels],
            block_rms: Vec::new(),
        }
    }

    pub fn update(&mut self, b: &Block) {
        if self.first.is_none() {
            self.first = Some(b.at);
        }
        if let Some(prev) = self.last {
            self.max_gap = self.max_gap.max(b.at.duration_since(prev));
        }
        self.last = Some(b.at);

        let n = b.mono.len();
        self.blocks += 1;
        self.frames += n as u64;
        self.min_block = self.min_block.min(n);
        self.max_block = self.max_block.max(n);
        self.clipped += b.clipped as u64;

        let mut e = 0f64;
        for &s in &b.mono {
            self.peak = self.peak.max(s.abs());
            self.sum += s as f64;
            e += (s * s) as f64;
        }
        self.energy += e;
        if n > 0 {
            self.block_rms.push((e / n as f64).sqrt() as f32);
        }
        for (i, (&p, &en)) in b.ch_peak.iter().zip(&b.ch_energy).enumerate() {
            self.ch_peak[i] = self.ch_peak[i].max(p);
            self.ch_energy[i] += en;
        }
    }

    pub fn report(&self, sample_rate: u32) {
        if self.frames == 0 {
            return;
        }
        let frames = self.frames as f64;
        let secs = frames / sample_rate as f64;
        let rms = (self.energy / frames).sqrt() as f32;
        let dc = (self.sum / frames) as f32;

        let mut sorted = self.block_rms.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let pct = |p: f32| sorted[((sorted.len() - 1) as f32 * p) as usize];
        let noise = pct(0.10);
        let speech = pct(0.90);
        let snr = dbfs(speech) - dbfs(noise);

        let avg_block_ms = secs * 1000.0 / self.blocks as f64;
        let wall = self.start.elapsed().as_secs_f64();
        let first_ms = self.first.map(|t| t.duration_since(self.start).as_millis()).unwrap_or(0);

        println!("\n── Diagnóstico de captura ──");
        println!("Duración audio: {secs:.1} s (reloj: {wall:.1} s) | primer bloque tras {first_ms} ms");
        println!(
            "Bloques: {} | tamaño {}..{} muestras (~{avg_block_ms:.1} ms) | mayor hueco entre callbacks: {} ms",
            self.blocks,
            self.min_block,
            self.max_block,
            self.max_gap.as_millis()
        );
        println!(
            "Nivel mono: pico {:.1} dBFS | RMS {:.1} dBFS | DC {dc:+.4}",
            dbfs(self.peak),
            dbfs(rms)
        );
        println!(
            "Piso de ruido (p10): {:.1} dBFS | voz (p90): {:.1} dBFS | SNR aprox: {snr:.1} dB",
            dbfs(noise),
            dbfs(speech)
        );
        let per_ch = self.frames as f64;
        let mut ch_rms_db = Vec::new();
        for (i, (&p, &e)) in self.ch_peak.iter().zip(&self.ch_energy).enumerate() {
            let r = (e / per_ch).sqrt() as f32;
            ch_rms_db.push(dbfs(r));
            println!("  canal {i}: pico {:.1} dBFS | RMS {:.1} dBFS", dbfs(p), dbfs(r));
        }
        println!("Clipping: {} muestras", self.clipped);

        // Avisos
        let mut warns: Vec<String> = Vec::new();
        if dbfs(self.peak) < -20.0 {
            warns.push("nivel bajo (pico < -20 dBFS): sube la ganancia del micrófono en el SO".into());
        }
        if dbfs(noise) > -50.0 {
            warns.push("piso de ruido alto (> -50 dBFS): revisa ambiente/cable/ganancia excesiva".into());
        }
        if snr < 20.0 {
            warns.push("SNR bajo (< 20 dB): la voz apenas supera al ruido".into());
        }
        if self.clipped > 0 {
            warns.push("hay clipping: baja la ganancia del micrófono".into());
        }
        if dc.abs() > 0.01 {
            warns.push("offset DC notable".into());
        }
        if ch_rms_db.len() > 1 {
            let max = ch_rms_db.iter().cloned().fold(f32::MIN, f32::max);
            let min = ch_rms_db.iter().cloned().fold(f32::MAX, f32::min);
            if max - min > 12.0 {
                warns.push(format!(
                    "canales desbalanceados ({:.0} dB): al promediar a mono pierdes nivel; usa solo el canal activo",
                    max - min
                ));
            }
        }
        if self.max_gap.as_secs_f64() * 1000.0 > avg_block_ms * 5.0 {
            warns.push("huecos entre callbacks (posible xrun/CPU saturada)".into());
        }
        for w in warns {
            println!("⚠ {w}");
        }
    }
}
