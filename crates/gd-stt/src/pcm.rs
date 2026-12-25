//! PCM16 helpers for the 24 kHz mono audio path (little-endian samples, WAV framing).

pub const TARGET_RATE_HZ: u32 = 24_000;
pub const TARGET_CHANNELS: u16 = 1;
pub const TARGET_BITS: u16 = 16;

/// Decode little-endian PCM16 bytes; a trailing odd byte is ignored.
pub fn bytes_to_samples(bytes: &[u8]) -> Vec<i16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect()
}

/// Encode samples as little-endian PCM16 bytes.
pub fn samples_to_bytes(samples: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

/// Duration in milliseconds (0 when rate is 0).
pub fn duration_ms(samples: &[i16], rate_hz: u32) -> u64 {
    if rate_hz == 0 {
        return 0;
    }
    (samples.len() as u64 * 1000) / u64::from(rate_hz)
}

/// Split samples into fixed-size frames; the final frame may be shorter.
pub fn frames(samples: &[i16], frame_samples: usize) -> Vec<&[i16]> {
    if frame_samples == 0 {
        return Vec::new();
    }
    samples.chunks(frame_samples).collect()
}

/// Root-mean-square amplitude in sample units (0.0 for empty input).
pub fn rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
    ((sum / samples.len() as f64).sqrt()) as f32
}

/// Normalize samples by peak absolute value to [-0.9, 0.9] range; silent input stays silent.
pub fn normalize_peak(samples: &mut [i16], target: f32) {
    let peak = samples
        .iter()
        .map(|s| (i32::from(*s)).unsigned_abs())
        .max()
        .unwrap_or(0);
    if peak == 0 {
        return;
    }
    let scale = target.clamp(0.0, 1.0) * 32767.0 / peak as f32;
    for sample in samples {
        *sample = (*sample as f32 * scale).round().clamp(-32768.0, 32767.0) as i16;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WavInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub data_len: u32,
}

/// Build a canonical 44-byte PCM16 WAV header for `data_len` bytes of sample data.
pub fn wav_header(data_len: u32, sample_rate: u32, channels: u16) -> [u8; 44] {
    let bits = TARGET_BITS;
    let block_align = channels.saturating_mul(bits / 8);
    let byte_rate = sample_rate.saturating_mul(u32::from(block_align));
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36u32.saturating_add(data_len)).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    h[32..34].copy_from_slice(&block_align.to_le_bytes());
    h[34..36].copy_from_slice(&bits.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_len.to_le_bytes());
    h
}

/// Parse a canonical PCM16 WAV header (fmt chunk first, 16-byte PCM format).
pub fn parse_wav_header(bytes: &[u8]) -> Option<WavInfo> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    if &bytes[12..16] != b"fmt " || &bytes[36..40] != b"data" {
        return None;
    }
    let fmt_len = u32::from_le_bytes(bytes[16..20].try_into().ok()?);
    if fmt_len != 16 {
        return None;
    }
    let format = u16::from_le_bytes(bytes[20..22].try_into().ok()?);
    if format != 1 {
        return None;
    }
    Some(WavInfo {
        channels: u16::from_le_bytes(bytes[22..24].try_into().ok()?),
        sample_rate: u32::from_le_bytes(bytes[24..28].try_into().ok()?),
        bits_per_sample: u16::from_le_bytes(bytes[34..36].try_into().ok()?),
        data_len: u32::from_le_bytes(bytes[40..44].try_into().ok()?),
    })
}

/// Wrap PCM16 samples in a complete WAV byte stream (24 kHz mono).
pub fn encode_wav(samples: &[i16], sample_rate: u32, channels: u16) -> Vec<u8> {
    let data = samples_to_bytes(samples);
    let mut out = wav_header(data.len() as u32, sample_rate, channels).to_vec();
    out.extend_from_slice(&data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_roundtrip_and_duration_frames_rms() {
        let samples = [0i16, 1000, -1000, 32767, -32768];
        let bytes = samples_to_bytes(&samples);
        assert_eq!(bytes_to_samples(&bytes), samples);
        assert_eq!(duration_ms(&samples, 24_000), 0);
        let half_sec = vec![0i16; 12_000];
        assert_eq!(duration_ms(&half_sec, TARGET_RATE_HZ), 500);
        let f = frames(&samples, 2);
        assert_eq!(f.len(), 3);
        assert_eq!(f[2], &[-32768]);
        assert!(frames(&samples, 0).is_empty());
        assert_eq!(rms(&[]), 0.0);
        assert!(rms(&[1000, -1000]) > 900.0);
        assert_eq!(
            bytes_to_samples(&[1, 2, 3]),
            vec![i16::from_le_bytes([1, 2])]
        );
    }

    #[test]
    fn normalization_scales_peak_and_keeps_silence() {
        let mut s = [1000i16, -2000, 0];
        normalize_peak(&mut s, 0.5);
        let peak = s.iter().map(|v| i32::from(*v).abs()).max().unwrap();
        assert!((peak as f32 - 0.5 * 32767.0).abs() < 2.0);
        let mut silence = [0i16; 8];
        normalize_peak(&mut silence, 0.9);
        assert_eq!(silence, [0i16; 8]);
    }

    #[test]
    fn wav_header_roundtrips_and_rejects_bad_input() {
        let samples = [10i16, -20, 30, -40];
        let wav = encode_wav(&samples, TARGET_RATE_HZ, TARGET_CHANNELS);
        let info = parse_wav_header(&wav).unwrap();
        assert_eq!(info.sample_rate, 24_000);
        assert_eq!(info.channels, 1);
        assert_eq!(info.bits_per_sample, 16);
        assert_eq!(info.data_len, 8);
        assert_eq!(bytes_to_samples(&wav[44..]), samples);
        assert!(parse_wav_header(&wav[..20]).is_none());
        let mut bad = wav.clone();
        bad[0] = b'X';
        assert!(parse_wav_header(&bad).is_none());
        let mut bad_fmt = wav.clone();
        bad_fmt[20] = 3; // float PCM rejected
        assert!(parse_wav_header(&bad_fmt).is_none());
    }
}
