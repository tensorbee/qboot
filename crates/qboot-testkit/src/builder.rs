//! Temp-project builders (spec/13): write real project files with qboot's own
//! writers, so tests and the demo exercise the same formats as users' projects.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use qboot_core::formats::markers::{close_marker, open_marker};
use qboot_core::formats::stores::{
    self, Assumption, Assumptions, Category, Coverage, Question, Questions, Requirement,
    Requirements,
};
use qboot_core::formats::views;
use qboot_core::hash;
use qboot_core::ids::Ids;
use qboot_core::project::{CONFIG, IDS, QUESTIONS, STATE};
use qboot_core::state::{StateFile, layer_key};
use qboot_core::{Layer, LayerState};

/// One question of a round file.
#[derive(Debug, Clone)]
pub struct RoundQ {
    pub id: String,
    pub category: String,
    pub text: String,
    pub why: String,
    pub default: String,
    pub answer: String,
}

#[derive(Debug, Default)]
pub struct ProjectBuilder {
    root: PathBuf,
    intake: toml::Table,
    files: BTreeMap<String, String>,
    requirements: Requirements,
    assumptions: Assumptions,
    questions: Questions,
    coverage: BTreeMap<Layer, Coverage>,
    state: StateFile,
    approvals: Vec<(Layer, String)>,
}

fn code(layer: Layer) -> &'static str {
    layer.code()
}

impl ProjectBuilder {
    pub fn new(root: &Path, name: &str) -> ProjectBuilder {
        let mut b = ProjectBuilder {
            root: root.to_path_buf(),
            ..ProjectBuilder::default()
        };
        b.intake.insert("name".into(), name.into());
        b
    }

    pub fn intake(mut self, key: &str, value: impl Into<toml::Value>) -> Self {
        self.intake.insert(key.into(), value.into());
        self
    }

    pub fn file(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.into(), text.into());
        self
    }

    pub fn requirement(mut self, id: &str, layer: Layer, text: &str, sources: &[&str]) -> Self {
        self.requirements.items.push(Requirement {
            id: id.into(),
            layer: layer_key(layer).into(),
            story: String::new(),
            text: text.into(),
            sources: sources.iter().map(|s| s.to_string()).collect(),
            status: "active".into(),
            superseded_by: String::new(),
            created: "2026-10-24T09:00:00Z".into(),
            extra: toml::Table::new(),
        });
        self
    }

    pub fn assumption(mut self, id: &str, layer: Layer, text: &str, source: &str) -> Self {
        self.assumptions.items.push(Assumption {
            id: id.into(),
            layer: layer_key(layer).into(),
            story: String::new(),
            text: text.into(),
            source: source.into(),
            kind: "default".into(),
            status: "active".into(),
            extra: toml::Table::new(),
        });
        self
    }

    pub fn question(
        mut self,
        id: &str,
        layer: Layer,
        round: u32,
        category: &str,
        text: &str,
        status: &str,
    ) -> Self {
        self.questions.items.push(Question {
            id: id.into(),
            layer: layer_key(layer).into(),
            story: String::new(),
            round,
            category: category.into(),
            priority: 1,
            text: text.into(),
            why: String::new(),
            proposed_default: String::new(),
            options: Vec::new(),
            blocks: Vec::new(),
            mandatory: false,
            origin: "interview".into(),
            status: status.into(),
            answer_ref: format!(
                "docs/interview/{}/round-{round:02}.md#{id}",
                layer_key(layer)
            ),
            extra: toml::Table::new(),
        });
        self
    }

    /// `coverage.toml` for a layer: `(category, status)`.
    pub fn coverage(mut self, layer: Layer, round: u32, categories: &[(&str, &str)]) -> Self {
        self.coverage.insert(
            layer,
            Coverage {
                layer: layer_key(layer).into(),
                round,
                stop_rule_met: categories.iter().all(|(_, s)| *s != "unknown"),
                categories: categories
                    .iter()
                    .map(|(name, status)| Category {
                        name: (*name).into(),
                        status: (*status).into(),
                        evidence: Vec::new(),
                        asked: Vec::new(),
                        open_questions: Vec::new(),
                        extra: toml::Table::new(),
                    })
                    .collect(),
                extra: toml::Table::new(),
            },
        );
        self
    }

    /// Evidence IDs for a category added with `coverage`.
    pub fn evidence(mut self, layer: Layer, category: &str, ids: &[&str]) -> Self {
        if let Some(k) = self
            .coverage
            .get_mut(&layer)
            .and_then(|c| c.categories.iter_mut().find(|k| k.name == category))
        {
            k.evidence = ids.iter().map(|s| (*s).to_string()).collect();
        }
        self
    }

    /// New requirements from the layer's last analysed round (G3 condition 4).
    pub fn last_round_new(mut self, layer: Layer, n: i64) -> Self {
        if let Some(c) = self.coverage.get_mut(&layer) {
            c.extra.insert(
                qboot_core::interview::LAST_NEW.into(),
                toml::Value::Integer(n),
            );
            c.stop_rule_met = c.stop_rule_met && n == 0;
        }
        self
    }

    /// A round file with question and answer blocks (spec/04 §3).
    pub fn round(self, layer: Layer, number: u32, created: &str, qs: &[RoundQ]) -> Self {
        let mut text = format!(
            "# {} · Round {number:02}\n\n{}\n",
            layer.name(),
            open_marker(
                "round",
                &[
                    ("layer", layer_key(layer)),
                    ("number", &number.to_string()),
                    ("created", created),
                ]
            )
        );
        for q in qs {
            text.push_str(&format!(
                "\n{}\n**{}**\n\nWhy: {}\nProposed default: {}\n{}\n\n{}\n{}{}\n",
                open_marker(
                    "question",
                    &[("id", &q.id), ("category", &q.category), ("priority", "1")]
                ),
                q.text,
                q.why,
                q.default,
                close_marker("question"),
                open_marker("answer", &[("id", &q.id)]),
                if q.answer.is_empty() {
                    String::new()
                } else {
                    format!("{}\n", q.answer)
                },
                close_marker("answer"),
            ));
        }
        let path = format!("docs/interview/{}/round-{number:02}.md", layer_key(layer));
        self.file(&path, &text)
    }

    pub fn layer(mut self, layer: Layer, state: LayerState, rounds: u32) -> Self {
        let r = self.state.get_mut(layer);
        r.state = state;
        r.rounds = rounds;
        self
    }

    /// Approve a layer at `at`: its hash is computed from the written files.
    pub fn approved(mut self, layer: Layer, rounds: u32, at: &str) -> Self {
        self = self.layer(layer, LayerState::Approved, rounds);
        self.approvals.push((layer, at.into()));
        self
    }

    fn write(&self, rel: &str, text: &str) -> Result<()> {
        let path = self.root.join(rel);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
    }

    pub fn build(mut self) -> Result<PathBuf> {
        fs::create_dir_all(&self.root)?;
        let mut config = toml::Table::new();
        config.insert("schema_version".into(), 1.into());
        config.insert("intake".into(), toml::Value::Table(self.intake.clone()));
        self.write(CONFIG, &toml::to_string(&config)?)?;
        self.write("docs/intake.md", &views::intake(&self.intake))?;
        self.write(hash::REQUIREMENTS, &stores::write(&self.requirements))?;
        self.write(
            "docs/requirements.md",
            &views::requirements(&self.requirements),
        )?;
        self.write(hash::ASSUMPTIONS, &stores::write(&self.assumptions))?;
        self.write(
            "docs/assumptions.md",
            &views::assumptions(&self.assumptions),
        )?;
        self.write(QUESTIONS, &stores::write(&self.questions))?;
        self.write("docs/questions.md", &views::questions(&self.questions))?;
        for (layer, c) in &self.coverage {
            let dir = format!("docs/interview/{}", layer_key(*layer));
            self.write(&format!("{dir}/coverage.toml"), &stores::write(c))?;
            self.write(&format!("{dir}/coverage.md"), &views::coverage(c))?;
        }
        for (path, text) in &self.files {
            self.write(path, text)?;
        }
        let mut ids = Ids::default();
        let all: Vec<String> = self
            .requirements
            .items
            .iter()
            .map(|r| r.id.clone())
            .chain(self.assumptions.items.iter().map(|a| a.id.clone()))
            .chain(self.questions.items.iter().map(|q| q.id.clone()))
            .collect();
        ids.observe(all.iter().map(String::as_str));
        self.write(IDS, &ids.write())?;
        for layer in Layer::ALL {
            let open = self
                .questions
                .items
                .iter()
                .filter(|q| q.layer == layer_key(layer) && q.status == "open")
                .count();
            self.state.get_mut(layer).open_questions = u32::try_from(open).unwrap_or(0);
        }
        for (layer, at) in std::mem::take(&mut self.approvals) {
            let artifacts = hash::layer_artifacts(&self.root, layer);
            let (h, per) = hash::approval_hash(&self.root, &artifacts)?;
            let r = self.state.get_mut(layer);
            r.approved_at = Some(at);
            r.approved_hash = Some(h);
            r.artifacts = artifacts;
            r.artifact_hashes = per;
        }
        self.state.refresh_phase();
        self.write(STATE, &self.state.write())?;
        Ok(self.root)
    }
}

/// `R-VIS-001`-style helper for tests building many IDs.
pub fn id(prefix: &str, layer: Layer, n: u32) -> String {
    format!("{prefix}-{}-{n:03}", code(layer))
}
