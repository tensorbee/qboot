//! Reasoning split (spec/02 §3): text between `<think>` and `</think>` is
//! reasoning, never output. Tags may be split across any chunk boundary.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub reasoning: bool,
}

const OPEN: &str = "<think>";
const CLOSE: &str = "</think>";

#[derive(Debug, Default)]
pub struct ThinkSplitter {
    in_think: bool,
    pending: String,
}

impl ThinkSplitter {
    pub fn push(&mut self, chunk: &str) -> Vec<Segment> {
        self.pending.push_str(chunk);
        let mut out = Vec::new();
        loop {
            let tag = if self.in_think { CLOSE } else { OPEN };
            if let Some(i) = self.pending.find(tag) {
                self.emit(&mut out, i);
                self.pending.drain(..tag.len());
                self.in_think = !self.in_think;
                continue;
            }
            // Hold back a suffix that could be the start of the tag.
            let keep = (1..tag.len())
                .rev()
                .find(|&k| self.pending.ends_with(&tag[..k]))
                .unwrap_or(0);
            let upto = self.pending.len() - keep;
            self.emit(&mut out, upto);
            return out;
        }
    }

    pub fn finish(&mut self) -> Vec<Segment> {
        let mut out = Vec::new();
        let len = self.pending.len();
        self.emit(&mut out, len);
        out
    }

    fn emit(&mut self, out: &mut Vec<Segment>, upto: usize) {
        if upto == 0 {
            return;
        }
        let text: String = self.pending.drain(..upto).collect();
        match out.last_mut() {
            Some(last) if last.reasoning == self.in_think => last.text.push_str(&text),
            _ => out.push(Segment {
                text,
                reasoning: self.in_think,
            }),
        }
    }
}

/// Qwen chat templates often open the think block in the prompt, so the output
/// starts inside it and only `</think>` appears. If the content has a closing tag
/// and no opening one, everything up to the last `</think>` is reasoning.
pub fn fix_orphan_close(content: &mut String, reasoning: &mut String) {
    if content.contains(OPEN) {
        return;
    }
    if let Some(i) = content.rfind(CLOSE) {
        let head: String = content.drain(..i + CLOSE.len()).collect();
        reasoning.push_str(&head[..i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn split_all(chunks: &[&str]) -> (String, String) {
        let mut s = ThinkSplitter::default();
        let mut segs = Vec::new();
        for c in chunks {
            segs.extend(s.push(c));
        }
        segs.extend(s.finish());
        let content = segs
            .iter()
            .filter(|g| !g.reasoning)
            .map(|g| g.text.as_str())
            .collect();
        let reasoning = segs
            .iter()
            .filter(|g| g.reasoning)
            .map(|g| g.text.as_str())
            .collect();
        (content, reasoning)
    }

    #[test]
    fn strips_think_block() {
        let (c, r) = split_all(&["<think>plan</think>{\"a\":1}"]);
        assert_eq!(c, "{\"a\":1}");
        assert_eq!(r, "plan");
    }

    #[test]
    fn keeps_partial_tags_that_never_complete() {
        let (c, r) = split_all(&["value <thi", "s is not a tag"]);
        assert_eq!(c, "value <this is not a tag");
        assert_eq!(r, "");
    }

    #[test]
    fn orphan_close_moves_head_to_reasoning() {
        let mut c = "plan step\n</think>\n{\"a\":1}".to_string();
        let mut r = String::new();
        fix_orphan_close(&mut c, &mut r);
        assert_eq!(c, "\n{\"a\":1}");
        assert_eq!(r, "plan step\n");
    }

    proptest! {
        /// M1 acceptance: a think block split across chunks at every offset is
        /// stripped correctly.
        #[test]
        fn any_two_way_split(reason in "[a-z <>/{}\"]{0,40}", body in "[a-z0-9{}\":, ]{0,40}") {
            prop_assume!(!reason.contains("</think>") && !body.contains("<think>"));
            let full = format!("<think>{reason}</think>{body}");
            for split in 0..=full.len() {
                let (c, r) = split_all(&[&full[..split], &full[split..]]);
                prop_assert_eq!(&c, &body, "split {}", split);
                prop_assert_eq!(&r, &reason, "split {}", split);
            }
        }

        #[test]
        fn any_chunking(body in "[a-z0-9{}\": ]{0,30}", sizes in proptest::collection::vec(1usize..6, 1..40)) {
            let full = format!("pre<think>why</think>{body}");
            let mut chunks = Vec::new();
            let mut i = 0;
            for n in sizes.iter().cycle() {
                if i >= full.len() { break; }
                let j = (i + n).min(full.len());
                chunks.push(&full[i..j]);
                i = j;
            }
            let (c, r) = split_all(&chunks);
            prop_assert_eq!(c, format!("pre{body}"));
            prop_assert_eq!(r, "why");
        }
    }
}
