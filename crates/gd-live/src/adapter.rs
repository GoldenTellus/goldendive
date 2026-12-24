#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterSpec {
    pub name: &'static str,
    pub audio_rate_hz: u32,
    pub max_fps: u8,
    pub prefers_crops: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveFrame {
    pub seq: u32,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
}

#[derive(Debug, Clone)]
pub struct FakeLiveAdapter {
    pub spec: AdapterSpec,
    pub sent_audio: usize,
    pub sent_frames: Vec<LiveFrame>,
    pub tool_results: Vec<String>,
}

impl FakeLiveAdapter {
    pub fn new(spec: AdapterSpec) -> Self {
        Self {
            spec,
            sent_audio: 0,
            sent_frames: Vec::new(),
            tool_results: Vec::new(),
        }
    }
    pub fn send_audio(&mut self, pcm: &[u8]) -> Result<(), &'static str> {
        if pcm.len() % 2 != 0 {
            return Err("pcm16 must be even bytes");
        }
        self.sent_audio += pcm.len();
        Ok(())
    }
    pub fn send_frame(&mut self, frame: LiveFrame) -> Result<(), &'static str> {
        if frame.width == 0 || frame.height == 0 {
            return Err("invalid frame size");
        }
        self.sent_frames.push(frame);
        Ok(())
    }
    pub fn send_tool_result(&mut self, call_id: &str, ok: bool) {
        self.tool_results.push(format!("{call_id}:{ok}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spec_and_adapter_validation() {
        let spec = AdapterSpec {
            name: "qwen-direct",
            audio_rate_hz: 24_000,
            max_fps: 2,
            prefers_crops: true,
        };
        let mut a = FakeLiveAdapter::new(spec);
        assert!(a.send_audio(&[0, 1, 2]).is_err());
        assert!(a.send_audio(&[0, 1]).is_ok());
        assert_eq!(a.sent_audio, 2);
        assert!(a
            .send_frame(LiveFrame {
                seq: 1,
                width: 0,
                height: 10,
                bytes: 0
            })
            .is_err());
        assert!(a
            .send_frame(LiveFrame {
                seq: 1,
                width: 100,
                height: 100,
                bytes: 10
            })
            .is_ok());
        a.send_tool_result("call1", true);
        assert_eq!(a.tool_results, vec!["call1:true"]);
    }
}
