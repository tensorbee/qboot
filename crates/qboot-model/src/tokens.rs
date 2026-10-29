//! Token estimation (spec/02 §7).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCount {
    pub tokens: u32,
    /// Counted by the server's tokenizer; false = estimate (shown with `~`).
    pub exact: bool,
}

/// `ceil(chars / 3.2)` for prose, `ceil(chars / 2.6)` for JSON and code blocks.
pub fn estimate(text: &str) -> TokenCount {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return TokenCount {
            tokens: ceil_div(text.chars().count(), 2.6),
            exact: false,
        };
    }
    let (mut prose, mut code) = (0usize, 0usize);
    let mut in_code = false;
    for line in text.split_inclusive('\n') {
        let fence = line.trim_start().starts_with("```");
        let n = line.chars().count();
        if in_code || fence {
            code += n;
        } else {
            prose += n;
        }
        if fence {
            in_code = !in_code;
        }
    }
    TokenCount {
        tokens: ceil_div(prose, 3.2) + ceil_div(code, 2.6),
        exact: false,
    }
}

fn ceil_div(chars: usize, per_token: f32) -> u32 {
    (chars as f32 / per_token).ceil() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_and_code_rates() {
        assert_eq!(estimate(&"a".repeat(32)).tokens, 10);
        assert_eq!(estimate(&format!("{{{}}}", "a".repeat(24))).tokens, 10);
        let mixed = format!("{}\n```\n{}\n```\n", "a".repeat(31), "b".repeat(18));
        // prose: 31 chars + newline = 32 → 10; code: "```\n" + 18 + "\n" + "```\n" = 27 → 11
        assert_eq!(estimate(&mixed).tokens, 21);
        assert!(!estimate("x").exact);
    }
}
