#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VadConfig {
    pub threshold: f32,
    pub speech_frames_to_start: u32,
    pub silence_frames_to_end: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            threshold: 0.02,
            speech_frames_to_start: 1,
            silence_frames_to_end: 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadEvent {
    SpeechStart,
    SpeechEnd,
}

/// Simple energy VAD with frame-level state (16k/24k PCM16 compatible).
#[derive(Debug, Clone)]
pub struct EnergyVad {
    cfg: VadConfig,
    speaking: bool,
    voiced: u32,
    silent: u32,
}

impl EnergyVad {
    pub fn new(cfg: VadConfig) -> Self {
        Self {
            cfg,
            speaking: false,
            voiced: 0,
            silent: 0,
        }
    }
    pub fn is_speaking(&self) -> bool {
        self.speaking
    }
    fn level(samples: &[i16]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum: f64 = samples
            .iter()
            .map(|s| f64::from(*s) / 32768.0)
            .map(|v| v * v)
            .sum();
        (sum / samples.len() as f64).sqrt() as f32
    }
    pub fn feed(&mut self, samples: &[i16]) -> Vec<VadEvent> {
        let mut events = Vec::new();
        let voiced = Self::level(samples) >= self.cfg.threshold;
        if voiced {
            self.silent = 0;
            self.voiced = self.voiced.saturating_add(1);
            if !self.speaking && self.voiced >= self.cfg.speech_frames_to_start {
                self.speaking = true;
                events.push(VadEvent::SpeechStart);
            }
        } else {
            self.voiced = 0;
            if self.speaking {
                self.silent = self.silent.saturating_add(1);
                if self.silent >= self.cfg.silence_frames_to_end {
                    self.speaking = false;
                    self.silent = 0;
                    events.push(VadEvent::SpeechEnd);
                }
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_speech_start_and_end_with_hangover() {
        let mut v = EnergyVad::new(VadConfig::default());
        let loud = [10_000i16; 160];
        let quiet = [0i16; 160];
        assert_eq!(v.feed(&quiet), vec![]);
        assert_eq!(v.feed(&loud), vec![VadEvent::SpeechStart]);
        assert!(v.is_speaking());
        assert_eq!(v.feed(&quiet), vec![]);
        assert_eq!(v.feed(&quiet), vec![]);
        assert_eq!(v.feed(&quiet), vec![VadEvent::SpeechEnd]);
        assert!(!v.is_speaking());
    }
}
