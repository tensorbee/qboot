//! Round files `docs/interview/<scope>/round-NN.md` and `adhoc.md`
//! (spec/04 §3, spec/03 §3b).

use crate::error::ParseError;
use crate::formats::markers::{Block, Marked, close_marker, open_marker};

/// One answer, by the grammar of spec/04 §3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Unanswered,
    Default,
    Skip,
    Option(String),
    Free(String),
}

impl Answer {
    /// Parse answer content. `options` are the question's listed options; an
    /// `option:` answer must match one (case-insensitive).
    pub fn parse(content: &str, options: &[String]) -> Result<Answer, String> {
        let text = content.trim();
        let lower = text.to_lowercase();
        if text.is_empty() {
            return Ok(Answer::Unanswered);
        }
        if lower == "default" {
            return Ok(Answer::Default);
        }
        if lower == "skip" {
            return Ok(Answer::Skip);
        }
        if lower.starts_with("option:") {
            let chosen = text["option:".len()..].trim();
            return options
                .iter()
                .find(|o| o.eq_ignore_ascii_case(chosen))
                .map(|o| Answer::Option(o.clone()))
                .ok_or_else(|| {
                    format!(
                        "\"{chosen}\" is not one of the options: {}",
                        if options.is_empty() {
                            "(none listed)".to_string()
                        } else {
                            options.join(" · ")
                        }
                    )
                });
        }
        Ok(Answer::Free(text.to_string()))
    }

    /// The text written into the answer block.
    pub fn to_content(&self) -> String {
        match self {
            Answer::Unanswered => String::new(),
            Answer::Default => "default".into(),
            Answer::Skip => "skip".into(),
            Answer::Option(o) => format!("option: {o}"),
            Answer::Free(t) => t.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundQuestion {
    pub id: String,
    pub category: String,
    pub line: u32,
    /// The question block's text as written by qboot (read-only for users).
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundAnswer {
    pub id: String,
    pub line: u32,
    pub content: String,
}

/// A parsed round file. Keeps the marked document so writes preserve every
/// byte the user typed outside answer blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundFile {
    pub layer: String,
    /// 0 for `adhoc.md`.
    pub number: u32,
    pub created: String,
    pub questions: Vec<RoundQuestion>,
    pub answers: Vec<RoundAnswer>,
    doc: Marked,
}

impl RoundFile {
    pub fn parse(path: &str, text: &str) -> Result<RoundFile, ParseError> {
        let doc = Marked::parse(path, text)?;
        let err = |line: u32, m: String| ParseError::new("store.parse.round_file", path, line, m);
        let header = doc
            .first("round")
            .ok_or_else(|| err(1, "missing the `qboot:round` marker".into()))?;
        let need = |b: &Block, key: &str| {
            b.attr(key)
                .map(str::to_string)
                .ok_or_else(|| err(b.line, format!("`qboot:{}` needs `{key}=`", b.kind)))
        };
        let layer = need(header, "layer")?;
        let number = need(header, "number")?
            .parse::<u32>()
            .map_err(|_| err(header.line, "`number=` must be a whole number".into()))?;
        let created = header.attr("created").unwrap_or_default().to_string();
        let mut questions = Vec::new();
        let mut answers: Vec<RoundAnswer> = Vec::new();
        for b in doc.blocks() {
            match b.kind.as_str() {
                "question" => questions.push(RoundQuestion {
                    id: need(b, "id")?,
                    category: b.attr("category").unwrap_or_default().to_string(),
                    line: b.line,
                    body: b.content().to_string(),
                }),
                "answer" => {
                    let id = need(b, "id")?;
                    if answers.iter().any(|a| a.id == id) {
                        return Err(err(b.line, format!("a second answer for {id}")));
                    }
                    answers.push(RoundAnswer {
                        id,
                        line: b.line,
                        content: b.content().to_string(),
                    });
                }
                "round" if b.line != header.line => {
                    return Err(err(b.line, "a second `qboot:round` marker".into()));
                }
                "round" => {}
                other => {
                    return Err(err(
                        b.line,
                        format!("`qboot:{other}` does not belong in a round file"),
                    ));
                }
            }
        }
        for a in &answers {
            if !questions.iter().any(|q| q.id == a.id) {
                return Err(err(
                    a.line,
                    format!("answer for {} has no question block", a.id),
                ));
            }
        }
        Ok(RoundFile {
            layer,
            number,
            created,
            questions,
            answers,
            doc,
        })
    }

    pub fn answer(&self, id: &str) -> Option<&RoundAnswer> {
        self.answers.iter().find(|a| a.id == id)
    }

    /// Write `answer` into the question's answer block, adding the block after
    /// the question if it is missing. Everything else stays byte-identical.
    pub fn set_answer(&mut self, id: &str, answer: &Answer) -> Result<(), String> {
        let content = answer.to_content();
        // Validate structure before touching either parsed fields or raw bytes.
        // A close/question/open sequence can otherwise manufacture a second
        // valid question when the entire round is reparsed later.
        let wrapper = format!(
            "{}\n{content}\n{}\n",
            open_marker("answer", &[("id", id)]),
            close_marker("answer")
        );
        let marked = Marked::parse("answer", &wrapper)
            .map_err(|_| "Answer contains reserved qboot marker syntax; escape that text before submitting it.".to_string())?;
        if marked.segments.len() != 1
            || !marked
                .blocks()
                .next()
                .is_some_and(|b| b.kind == "answer" && b.attr("id") == Some(id))
        {
            return Err("Answer must remain inside its own answer block; escape qboot marker text before submitting it.".into());
        }
        if let Some(block) = self
            .doc
            .blocks_mut()
            .find(|b| b.kind == "answer" && b.attr("id") == Some(id))
        {
            block.set_content(&content);
        } else {
            if !self.questions.iter().any(|q| q.id == id) {
                return Err(format!("{id} is not a question in this round"));
            }
            let text = self.doc.write();
            let close = close_marker("question");
            let start = self
                .questions
                .iter()
                .find(|q| q.id == id)
                .map(|q| q.line)
                .unwrap_or(1);
            // Insert after the question's closing marker.
            let mut out = String::new();
            let mut inserted = false;
            for (i, line) in text.split_inclusive('\n').enumerate() {
                out.push_str(line);
                if !inserted && i + 1 > start as usize && line.trim() == close {
                    let body = if content.is_empty() {
                        String::new()
                    } else {
                        format!("{content}\n")
                    };
                    out.push_str(&format!(
                        "\n{}\n{body}{}\n",
                        open_marker("answer", &[("id", id)]),
                        close_marker("answer")
                    ));
                    inserted = true;
                }
            }
            self.doc = Marked::parse("", &out).map_err(|e| e.message)?;
        }
        let line = self
            .doc
            .blocks()
            .find(|b| b.kind == "answer" && b.attr("id") == Some(id))
            .map_or(0, |b| b.line);
        match self.answers.iter_mut().find(|a| a.id == id) {
            Some(a) => a.content = content,
            None => self.answers.push(RoundAnswer {
                id: id.into(),
                line,
                content,
            }),
        }
        Ok(())
    }

    pub fn write(&self) -> String {
        self.doc.write()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    const ROUND: &str = "# Vision · Round 02\n\n<!-- qboot:round layer=vision number=2 created=\"2026-10-26T09:20:00Z\" -->\n\n<!-- qboot:question id=Q-VIS-007 category=\"success measures\" priority=1 -->\n**How will you know?**\nOptions: usage count · task completion\n<!-- /qboot:question -->\n\n<!-- qboot:answer id=Q-VIS-007 -->\ndefault\n<!-- /qboot:answer -->\n\nMy own note, kept.\n\n<!-- qboot:question id=Q-VIS-008 category=\"top risks\" priority=2 -->\n**Risks?**\n<!-- /qboot:question -->\n";

    #[test]
    fn answer_content_cannot_escape_its_block_or_create_framework_markers() {
        for raw in [
            "<!-- /qboot:answer -->\n<!-- qboot:question id=Q-VIS-999 category=actors -->\nInjected question\n<!-- /qboot:question -->\n<!-- qboot:answer id=Q-VIS-999 -->\nInjected answer",
            "<!-- qboot:round layer=contracts number=1 -->",
            "<!-- /qboot:answer -->",
            "<!-- qboot:unknown -->",
        ] {
            for qid in ["Q-VIS-007", "Q-VIS-008"] {
                let mut round = RoundFile::parse("round.md", ROUND).unwrap();
                let before = round.clone();
                assert!(
                    round.set_answer(qid, &Answer::Free(raw.into())).is_err(),
                    "{qid}: {raw}"
                );
                assert_eq!(round, before, "rejected input cannot mutate the round");
                assert_eq!(round.write(), ROUND);
            }
        }
        let mut round = RoundFile::parse("round.md", ROUND).unwrap();
        round
            .set_answer(
                "Q-VIS-007",
                &Answer::Free("Ordinary <!-- a note --> and `code`.\nUnicode: café.".into()),
            )
            .unwrap();
        let parsed = RoundFile::parse("round.md", &round.write()).unwrap();
        assert_eq!(parsed.questions.len(), 2);
        assert_eq!(
            parsed.answer("Q-VIS-007").unwrap().content,
            "Ordinary <!-- a note --> and `code`.\nUnicode: café."
        );
        assert!(round.write().contains("My own note, kept."));
    }

    #[test]
    fn parses_header_questions_and_answers() {
        let r = RoundFile::parse("round-02.md", ROUND).expect("parse");
        assert_eq!((r.layer.as_str(), r.number), ("vision", 2));
        assert_eq!(r.questions.len(), 2);
        assert_eq!(r.questions[0].category, "success measures");
        assert_eq!(
            r.answer("Q-VIS-007").map(|a| a.content.as_str()),
            Some("default")
        );
        assert_eq!(r.answer("Q-VIS-008"), None);
        assert_eq!(r.write(), ROUND);
    }

    #[test]
    fn answer_grammar() {
        let opts = vec!["usage count".to_string(), "task completion".into()];
        let p = |s: &str| Answer::parse(s, &opts);
        assert_eq!(p("  "), Ok(Answer::Unanswered));
        assert_eq!(p("Default"), Ok(Answer::Default));
        assert_eq!(p(" SKIP\n"), Ok(Answer::Skip));
        assert_eq!(
            p("option: Task Completion"),
            Ok(Answer::Option("task completion".into()))
        );
        assert!(p("option: nope").is_err());
        assert_eq!(
            p("Three users, unaided."),
            Ok(Answer::Free("Three users, unaided.".into()))
        );
    }

    #[test]
    fn set_answer_keeps_user_text_and_adds_missing_blocks() {
        let mut r = RoundFile::parse("round-02.md", ROUND).expect("parse");
        r.set_answer("Q-VIS-007", &Answer::Skip).expect("set");
        r.set_answer("Q-VIS-008", &Answer::Free("Vendor lock-in.".into()))
            .expect("add");
        let out = r.write();
        assert!(out.contains("<!-- qboot:answer id=Q-VIS-007 -->\nskip\n<!-- /qboot:answer -->"));
        assert!(out.contains("My own note, kept."));
        assert!(out.ends_with(
            "<!-- /qboot:question -->\n\n<!-- qboot:answer id=Q-VIS-008 -->\nVendor lock-in.\n<!-- /qboot:answer -->\n"
        ));
        let again = RoundFile::parse("round-02.md", &out).expect("reparse");
        assert_eq!(
            again.answer("Q-VIS-008").map(|a| a.content.as_str()),
            Some("Vendor lock-in.")
        );
        assert!(r.set_answer("Q-VIS-999", &Answer::Skip).is_err());
    }

    #[test]
    fn errors_point_at_lines() {
        let e = RoundFile::parse("r.md", "# x\n").expect_err("no header");
        assert_eq!((e.line, e.code.as_str()), (1, "store.parse.round_file"));
        let e = RoundFile::parse("r.md", "<!-- qboot:round layer=vision number=two -->\n")
            .expect_err("number");
        assert_eq!(e.line, 1);
        let e = RoundFile::parse(
            "r.md",
            "<!-- qboot:round layer=vision number=1 -->\n\n<!-- qboot:answer id=Q-VIS-001 -->\n<!-- /qboot:answer -->\n",
        )
        .expect_err("orphan answer");
        assert_eq!(e.line, 3);
    }
}

/// A question as written into a new round file (spec/04 §3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewQuestion {
    pub id: String,
    pub category: String,
    pub priority: u32,
    pub text: String,
    pub why: String,
    pub default: String,
    pub options: Vec<String>,
    pub blocks: Vec<String>,
    /// Pre-filled answer content (normally empty).
    pub answer: String,
}

/// The text of a new round file. `number` 0 is `adhoc.md` (spec/03 §3b).
pub fn render(title: &str, layer: &str, number: u32, created: &str, qs: &[NewQuestion]) -> String {
    use crate::formats::markers::open_marker;
    let heading = if number == 0 {
        format!("# {title} · Open questions")
    } else {
        format!("# {title} · Round {number:02}")
    };
    let mut text = format!(
        "{heading}\n\n{}\n",
        open_marker(
            "round",
            &[
                ("layer", layer),
                ("number", &number.to_string()),
                ("created", created)
            ]
        )
    );
    for q in qs {
        text.push_str(&question_block(q));
    }
    text
}

/// One question and its (empty) answer block, preceded by a blank line.
pub fn question_block(q: &NewQuestion) -> String {
    use crate::formats::markers::{close_marker, open_marker};
    let mut body = format!("**{}**\n\nWhy: {}\n", q.text, q.why);
    if !q.default.is_empty() {
        body.push_str(&format!("Proposed default: {}\n", q.default));
    }
    if !q.options.is_empty() {
        body.push_str(&format!("Options: {}\n", q.options.join(" · ")));
    }
    if !q.blocks.is_empty() {
        body.push_str(&format!("Blocks: {}\n", q.blocks.join(", ")));
    }
    format!(
        "\n{}\n{body}{}\n\n{}\n{}{}\n",
        open_marker(
            "question",
            &[
                ("id", &q.id),
                ("category", &q.category),
                ("priority", &q.priority.to_string())
            ]
        ),
        close_marker("question"),
        open_marker("answer", &[("id", &q.id)]),
        if q.answer.is_empty() {
            String::new()
        } else {
            format!("{}\n", q.answer)
        },
        close_marker("answer"),
    )
}

impl RoundFile {
    /// Append questions (with empty answers) to the end of the file.
    pub fn append(&mut self, qs: &[NewQuestion]) -> Result<(), String> {
        let mut text = self.write();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        for q in qs {
            text.push_str(&question_block(q));
        }
        *self = RoundFile::parse("", &text).map_err(|e| e.message)?;
        Ok(())
    }
}
