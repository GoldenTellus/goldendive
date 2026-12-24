#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasoningLevel {
    Off,
    Low,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Fast,
    Balanced,
    Thorough,
}

impl Speed {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fast" => Some(Self::Fast),
            "balanced" => Some(Self::Balanced),
            "thorough" => Some(Self::Thorough),
            _ => None,
        }
    }
    pub fn max_turns(self) -> u8 {
        match self {
            Self::Fast => 40,
            Self::Balanced => 60,
            Self::Thorough => 100,
        }
    }
    pub fn reasoning(self) -> ReasoningLevel {
        match self {
            Self::Fast => ReasoningLevel::Off,
            Self::Balanced => ReasoningLevel::Low,
            Self::Thorough => ReasoningLevel::High,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderEvent {
    Delta(String),
    Done,
    Error(String),
}

/// Scripted fake provider for engine/agent tests.
#[derive(Debug, Default, Clone)]
pub struct FakeProvider {
    chunks: Vec<String>,
    fail: Option<String>,
}

impl FakeProvider {
    pub fn new(chunks: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            chunks: chunks.into_iter().map(Into::into).collect(),
            fail: None,
        }
    }
    pub fn failing(message: impl Into<String>) -> Self {
        Self {
            chunks: Vec::new(),
            fail: Some(message.into()),
        }
    }
    pub fn stream(&self, _prompt: &str) -> Vec<ProviderEvent> {
        if let Some(err) = &self.fail {
            return vec![ProviderEvent::Error(err.clone())];
        }
        let mut out: Vec<ProviderEvent> = self
            .chunks
            .iter()
            .cloned()
            .map(ProviderEvent::Delta)
            .collect();
        out.push(ProviderEvent::Done);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speed_and_reasoning_mapping() {
        assert_eq!(Speed::parse("fast"), Some(Speed::Fast));
        assert_eq!(Speed::Fast.max_turns(), 40);
        assert_eq!(Speed::Balanced.max_turns(), 60);
        assert_eq!(Speed::Thorough.max_turns(), 100);
        assert_eq!(Speed::Balanced.reasoning(), ReasoningLevel::Low);
        assert_eq!(Speed::Thorough.reasoning(), ReasoningLevel::High);
        assert_eq!(Speed::parse("bogus"), None);
    }
    #[test]
    fn fake_provider_streams_or_errors() {
        let p = FakeProvider::new(["hel", "lo"]);
        assert_eq!(
            p.stream("hi"),
            vec![
                ProviderEvent::Delta("hel".into()),
                ProviderEvent::Delta("lo".into()),
                ProviderEvent::Done
            ]
        );
        assert_eq!(
            FakeProvider::failing("busy").stream("hi"),
            vec![ProviderEvent::Error("busy".into())]
        );
    }
}
