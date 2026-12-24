#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlaybookSource {
    Builtin,
    Synced,
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playbook {
    pub name: String,
    pub triggers: Vec<String>,
    pub content: String,
    pub source: PlaybookSource,
}

pub const MAX_PLAYBOOK_CHARS: usize = 8000;

impl Playbook {
    pub fn matches(&self, instruction: &str) -> bool {
        let text = instruction.to_ascii_lowercase();
        self.triggers
            .iter()
            .any(|t| !t.trim().is_empty() && text.contains(&t.to_ascii_lowercase()))
    }
    pub fn capped_content(&self) -> &str {
        match self.content.char_indices().nth(MAX_PLAYBOOK_CHARS) {
            Some((idx, _)) => &self.content[..idx],
            None => &self.content,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct PlaybookSet {
    books: Vec<Playbook>,
}

impl PlaybookSet {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn add(&mut self, book: Playbook) {
        self.books.push(book);
    }
    /// Priority: local > synced > builtin; first matching playbook wins.
    pub fn find(&self, instruction: &str) -> Option<&Playbook> {
        self.books
            .iter()
            .filter(|b| b.matches(instruction))
            .max_by_key(|b| b.source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn book(name: &str, trigger: &str, source: PlaybookSource) -> Playbook {
        Playbook {
            name: name.into(),
            triggers: vec![trigger.into()],
            content: "guide".into(),
            source,
        }
    }
    #[test]
    fn priority_and_trigger_matching() {
        let mut set = PlaybookSet::new();
        set.add(book("builtin", "export pdf", PlaybookSource::Builtin));
        set.add(book("local", "export pdf", PlaybookSource::Local));
        set.add(book("synced", "export pdf", PlaybookSource::Synced));
        assert_eq!(set.find("Please Export PDF now").unwrap().name, "local");
        assert!(set.find("something else").is_none());
    }
    #[test]
    fn content_is_capped_at_8000_chars() {
        let b = Playbook {
            name: "x".into(),
            triggers: vec![],
            content: "a".repeat(9000),
            source: PlaybookSource::Builtin,
        };
        assert_eq!(b.capped_content().chars().count(), 8000);
    }
}
