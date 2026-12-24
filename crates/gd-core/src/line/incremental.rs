use crate::line::parse::{grid_to_frame, is_verb, parse_line, strip, GRID};
use crate::line::types::{ElementTable, ParsedLine};

/// Coordinate space a `LineParser` reads model numbers in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineSpace {
    #[default]
    Pixels,
    Norm1000,
}

/// Incremental line parser: chunks are appended and complete lines returned as they arrive.
#[derive(Debug, Default, Clone)]
pub struct LineParser {
    buffer: String,
    count: usize,
    prose: Vec<String>,
    width: Option<u32>,
    height: Option<u32>,
    in_fence: bool,
    space: LineSpace,
}

impl LineParser {
    /// Pixels space (`width`/`height` optional bounds), as StarDive's default.
    pub fn new(width: Option<u32>, height: Option<u32>) -> Self {
        Self {
            width,
            height,
            ..Self::default()
        }
    }

    /// Additive convenience constructor: requires positive frame dimensions.
    pub fn new_norm1000(width: u32, height: u32) -> Self {
        Self {
            width: Some(width),
            height: Some(height),
            space: LineSpace::Norm1000,
            ..Self::default()
        }
    }

    /// Build with an explicit coordinate space; norm1000 needs the frame size.
    pub fn with_space(
        width: Option<u32>,
        height: Option<u32>,
        space: LineSpace,
    ) -> Result<Self, &'static str> {
        if space == LineSpace::Norm1000
            && !matches!((width, height), (Some(w), Some(h)) if w > 0 && h > 0)
        {
            return Err("norm1000 needs the frame width and height");
        }
        Ok(Self {
            width,
            height,
            space,
            ..Self::default()
        })
    }

    pub fn prose(&self) -> &[String] {
        &self.prose
    }

    pub fn buffer(&self) -> &str {
        &self.buffer
    }

    pub fn in_fence(&self) -> bool {
        self.in_fence
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn space(&self) -> LineSpace {
        self.space
    }

    pub fn feed(&mut self, chunk: &str, elements: Option<&ElementTable>) -> Vec<ParsedLine> {
        self.buffer.push_str(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.buffer.find('\n') {
            let line: String = self.buffer[..pos].to_string();
            self.buffer.drain(..=pos);
            out.extend(self.line(&line, elements));
        }
        out
    }

    /// Parse any trailing unterminated line (end of turn).
    pub fn flush(&mut self, elements: Option<&ElementTable>) -> Vec<ParsedLine> {
        let line = std::mem::take(&mut self.buffer);
        if strip(&line).is_empty() {
            Vec::new()
        } else {
            self.line(&line, elements)
        }
    }

    fn line(&mut self, line: &str, elements: Option<&ElementTable>) -> Vec<ParsedLine> {
        let stripped = strip(line).to_string();
        let mut text_line = line.to_string();
        if stripped.starts_with("```") {
            self.in_fence = !self.in_fence;
            let rest = strip(stripped.trim_start_matches('`')).to_string();
            if rest.is_empty()
                || (rest
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    && !is_verb(&rest.to_lowercase()))
            {
                return Vec::new();
            }
            text_line = rest;
        }
        let parsed = if self.space == LineSpace::Norm1000 {
            match parse_line(
                &text_line,
                Some(GRID as u32 + 1),
                Some(GRID as u32 + 1),
                self.count,
                elements,
            ) {
                Some(ParsedLine::Command(c)) => Some(grid_to_frame(
                    c,
                    i64::from(self.width.unwrap_or(0)),
                    i64::from(self.height.unwrap_or(0)),
                )),
                other => other,
            }
        } else {
            parse_line(&text_line, self.width, self.height, self.count, elements)
        };
        match parsed {
            None => {
                if !stripped.is_empty() {
                    self.prose.push(stripped);
                }
                Vec::new()
            }
            Some(p) => {
                self.count += 1;
                vec![p]
            }
        }
    }
}
