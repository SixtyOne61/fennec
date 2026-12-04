//! The last lines of a console pane (build or run), kept for `build_output`
//! while the MCP setting is on.

use std::collections::VecDeque;

/// Lines kept per pane.
pub const OUTPUT_LINES: usize = 5_000;

/// A bounded buffer of lines: the oldest go first.
#[derive(Debug, Clone)]
pub struct OutputRing {
    lines: VecDeque<String>,
    capacity: usize,
}

impl Default for OutputRing {
    fn default() -> Self {
        Self::new(OUTPUT_LINES)
    }
}

impl OutputRing {
    pub fn new(capacity: usize) -> Self {
        Self {
            lines: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    pub fn push(&mut self, line: String) {
        if self.lines.len() == self.capacity {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The last `n` lines, oldest first.
    pub fn tail(&self, n: usize) -> Vec<String> {
        let skip = self.lines.len().saturating_sub(n);
        self.lines.iter().skip(skip).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_lines() {
        let mut r = OutputRing::new(3);
        for i in 0..5 {
            r.push(i.to_string());
        }
        assert_eq!(r.len(), 3);
        assert_eq!(r.tail(10), ["2", "3", "4"]);
        assert_eq!(r.tail(2), ["3", "4"]);
        r.clear();
        assert!(r.is_empty());
    }
}
