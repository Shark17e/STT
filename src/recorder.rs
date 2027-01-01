use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    buffer: Arc<Mutex<Vec<f32>>>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + Sample,
    f32: FromSample<T>,
{
    device.build_input_stream(
        config.clone(),
        move |data: &[T], _| {
            let mut b = buffer.lock().unwrap();
            for frame in data.chunks(channels) {
                let mut sum = 0f32;
                for &s in frame {
                    sum += f32::from_sample(s);
                }
                b.push(sum / channels as f32);
            }
        },
        |err| eprintln!("Errore audio: {err}"),
        None,
    )
}

/// Linear interpolation resample; enough for speech at dictation lengths.
pub fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if x.is_empty() || from == to || from == 0 || to == 0 {
        return x.to_vec();
    }
    let n = (x.len() as u64 * to as u64 / from as u64) as usize;
    let step = from as f64 / to as f64;
    (0..n)
        .map(|i| {
            let pos = i as f64 * step;
            let i0 = pos as usize;
            let frac = (pos - i0 as f64) as f32;
            let a = x[i0.min(x.len() - 1)];
            let b = x[(i0 + 1).min(x.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

/// Streaming resampler (same linear interpolation as `resample`) used to feed the live preview chunk by chunk.
pub struct StreamResampler {
    from: u32,
    to: u32,
    pos: f64,
    buf: Vec<f32>,
}

impl StreamResampler {
    pub fn new(from: u32, to: u32) -> Self {
        StreamResampler { from, to, pos: 0.0, buf: Vec::new() }
    }

    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        if self.from == self.to || self.from == 0 || self.to == 0 {
            return input.to_vec();
        }
        self.buf.extend_from_slice(input);
        let step = self.from as f64 / self.to as f64;
        let mut out = Vec::new();
        loop {
            let i0 = self.pos as usize;
            if i0 + 1 >= self.buf.len() {
                break;
            }
            let frac = (self.pos - i0 as f64) as f32;
            let a = self.buf[i0];
            let b = self.buf[i0 + 1];
            out.push(a + (b - a) * frac);
            self.pos += step;
        }
        let drop_n = (self.pos as usize).min(self.buf.len().saturating_sub(1));
        if drop_n > 0 {
            self.buf.drain(..drop_n);
            self.pos -= drop_n as f64;
        }
        out
    }

    pub fn finish(&mut self) -> Vec<f32> {
        if self.from == self.to || self.from == 0 || self.to == 0 {
            return Vec::new();
        }
        let step = self.from as f64 / self.to as f64;
        let mut out = Vec::new();
        loop {
            let i0 = self.pos as usize;
            if i0 >= self.buf.len() {
                break;
            }
            let frac = (self.pos - i0 as f64) as f32;
            let a = self.buf[i0];
            let b = *self.buf.get(i0 + 1).unwrap_or(&a);
            out.push(a + (b - a) * frac);
            self.pos += step;
        }
        out
    }
}

/// Record the microphone until silence, stop request or max duration.
/// `continuous`: ignore silence and max duration, record until `stop` is set.
/// `keep_audio`: accumulate the full recording (needed for the final transcription); when false
/// only `on_chunk` receives the audio.
/// `on_chunk` receives 16 kHz mono chunks during recording (for live output).
/// Returns 16 kHz mono float samples, or None if nothing was recorded / not kept.
pub fn record(
    cfg: &crate::config::AudioConfig,
    stop: &AtomicBool,
    continuous: bool,
    keep_audio: bool,
    on_chunk: &mut dyn FnMut(&[f32]),
) -> Result<Option<Vec<f32>>, String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "Microfono non disponibile".to_string())?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("Microfono non disponibile: {e}"))?;
    let native_rate = supported.sample_rate();
    let channels = supported.channels() as usize;
    let format = supported.sample_format();
    let stream_config = supported.config();

    let buffer: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let stream = match format {
        cpal::SampleFormat::F32 => build_stream::<f32>(&device, &stream_config, channels, buffer.clone()),
        cpal::SampleFormat::I16 => build_stream::<i16>(&device, &stream_config, channels, buffer.clone()),
        cpal::SampleFormat::U16 => build_stream::<u16>(&device, &stream_config, channels, buffer.clone()),
        other => return Err(format!("Formato microfono non supportato: {other}")),
    }
    .map_err(|e| format!("Impossibile aprire il microfono: {e}"))?;

    stream.play().map_err(|e| format!("Impossibile avviare il microfono: {e}"))?;

    let chunk_size = (native_rate / 10).max(1) as usize; // 100 ms
    let max_silent = (cfg.silence_duration_sec * 10.0).round().max(0.0) as usize;
    let min_chunks = (cfg.min_duration_sec * 10.0).round().max(0.0) as usize;
    let max_chunks = (cfg.max_duration_sec * 10.0).round().max(1.0) as usize;

    let mut pending: Vec<f32> = Vec::new();
    let mut all: Vec<f32> = Vec::new();
    let mut chunks = 0usize;
    let mut silent_chunks = 0usize;
    let mut resampler = StreamResampler::new(native_rate, tinyasr::SAMPLE_RATE);
    let mut done = false;

    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        {
            let mut b = buffer.lock().unwrap();
            pending.extend(b.drain(..));
        }
        while pending.len() >= chunk_size {
            let chunk: Vec<f32> = pending.drain(..chunk_size).collect();
            let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk_size as f32).sqrt();
            if keep_audio {
                all.extend_from_slice(&chunk);
            }
            chunks += 1;
            if rms < cfg.silence_threshold {
                silent_chunks += 1;
            } else {
                silent_chunks = 0;
            }
            let out = resampler.push(&chunk);
            if !out.is_empty() {
                on_chunk(&out);
            }
            if !continuous
                && ((chunks > min_chunks && silent_chunks >= max_silent) || chunks >= max_chunks)
            {
                done = true;
                break;
            }
        }
        if done {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    drop(stream);
    let tail = resampler.finish();
    if !tail.is_empty() {
        on_chunk(&tail);
    }
    if !keep_audio || (all.is_empty() && pending.is_empty()) {
        return Ok(None);
    }
    // trailing samples below one chunk
    all.extend_from_slice(&pending);
    Ok(Some(resample(&all, native_rate, tinyasr::SAMPLE_RATE)))
}

#[cfg(test)]
mod tests {
    use super::{resample, StreamResampler};

    #[test]
    fn resample_scales_length_and_keeps_identity() {
        let x: Vec<f32> = (0..4800).map(|i| i as f32 * 0.0001).collect();
        let y = resample(&x, 48000, 16000);
        assert_eq!(y.len(), 1600);
        assert!((y[0] - x[0]).abs() < 1e-6);
        assert_eq!(resample(&x, 16000, 16000), x);
        assert!(resample(&[], 48000, 16000).is_empty());
    }

    #[test]
    fn stream_resampler_matches_whole_resample() {
        let x: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.01).sin()).collect();
        let whole = resample(&x, 48000, 16000);
        let mut r = StreamResampler::new(48000, 16000);
        let mut out = Vec::new();
        for c in x.chunks(137) {
            out.extend(r.push(c));
        }
        out.extend(r.finish());
        assert!((out.len() as i32 - whole.len() as i32).abs() <= 1, "{} vs {}", out.len(), whole.len());
        for i in 0..100 {
            assert!((out[i] - whole[i]).abs() < 1e-5, "campione {i}");
        }
    }
}
