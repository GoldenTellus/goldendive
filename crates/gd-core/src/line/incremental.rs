use crate::line::parse::parse_line;
use crate::line::types::{ElementTable, ParsedLine};

/// Incremental line parser: chunks are appended and complete lines returned as they arrive.
#[derive(Debug, Default, Clone)]
pub struct LineParser {
    buffer: String,
    count: usize,
    prose: Vec<String>,
    width: Option<u32>,
    height: Option<u32>,
}

impl LineParser {
    pub fn new(width: Option<u32>, height: Option<u32>) -> Self {
        Self {
            buffer: String::new(),
            count: 0,
            prose: Vec::new(),
            width,
            height,
        }
    }
    pub fn prose(&self) -> &[String] {
        &self.prose
    }
    pub fn buffer(&self) -> &str {
        &self.buffer
    }
    pub fn feed(&mut self, chunk: &str, elements: Option<&ElementTable>) -> Vec<ParsedLine> {
        self.buffer.push_str(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.buffer.find('\n') {
            let line = self.buffer[..pos].trim_end_matches('\r').to_string();
            self.buffer.drain(..=pos);
            if let Some(parsed) = parse_line(&line, self.width, self.height, self.count, elements) {
                self.count += 1;
                out.push(parsed);
            } else if !line.trim().is_empty() {
                self.prose.push(line);
            }
        }
        out
    }
    /// Parse any trailing unterminated line (end of turn).
    pub fn flush(&mut self, elements: Option<&ElementTable>) -> Vec<ParsedLine> {
        let line = std::mem::take(&mut self.buffer);
        let mut out = Vec::new();
        if let Some(parsed) = parse_line(&line, self.width, self.height, self.count, elements) {
            self.count += 1;
            out.push(parsed);
        } else if !line.trim().is_empty() {
            self.prose.push(line);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_lines_across_chunks() {
        let mut p = LineParser::new(Some(1280), Some(800));
        assert!(p.feed("click 1 2\nclick ", None).len() == 1);
        let out = p.feed("3 4\nhello world\nclick 5 6", None);
        assert_eq!(out.len(), 1);
        assert_eq!(p.prose(), &["hello world".to_string()]);
        assert_eq!(p.buffer(), "click 5 6");
        let out = p.flush(None);
        assert_eq!(out.len(), 1);
        assert!(p.buffer().is_empty());
    }
}
