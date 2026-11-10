//! Assets shipped inside qboot: the default prompt pack (copied into
//! `.qboot/prompts/` at init) and the project templates (spec/11 §4).

/// `assets/prompts/` (synced from spec/08-prompts by `cargo xtask schemas`).
pub const PROMPTS: &[(&str, &str)] = &[
    (
        "answer-analyst.md",
        include_str!("../../../assets/prompts/answer-analyst.md"),
    ),
    (
        "assurance-classification-question-reviewer.md",
        include_str!("../../../assets/prompts/assurance-classification-question-reviewer.md"),
    ),
    (
        "assurance-classification-repairer.md",
        include_str!("../../../assets/prompts/assurance-classification-repairer.md"),
    ),
    (
        "assurance-classification-reviewer.md",
        include_str!("../../../assets/prompts/assurance-classification-reviewer.md"),
    ),
    (
        "assurance-classifier.md",
        include_str!("../../../assets/prompts/assurance-classifier.md"),
    ),
    (
        "assurance-critic-corrector.md",
        include_str!("../../../assets/prompts/assurance-critic-corrector.md"),
    ),
    (
        "assurance-guard-evidence-reviewer.md",
        include_str!("../../../assets/prompts/assurance-guard-evidence-reviewer.md"),
    ),
    (
        "assurance-guard-meaning-reviewer.md",
        include_str!("../../../assets/prompts/assurance-guard-meaning-reviewer.md"),
    ),
    (
        "assurance-guard-planner.md",
        include_str!("../../../assets/prompts/assurance-guard-planner.md"),
    ),
    (
        "assurance-guard-question-reviewer.md",
        include_str!("../../../assets/prompts/assurance-guard-question-reviewer.md"),
    ),
    (
        "assurance-guard-repairer.md",
        include_str!("../../../assets/prompts/assurance-guard-repairer.md"),
    ),
    (
        "assurance-guard-reviewer.md",
        include_str!("../../../assets/prompts/assurance-guard-reviewer.md"),
    ),
    (
        "assurance-guard-scope-reviewer.md",
        include_str!("../../../assets/prompts/assurance-guard-scope-reviewer.md"),
    ),
    (
        "assurance-planner.md",
        include_str!("../../../assets/prompts/assurance-planner.md"),
    ),
    (
        "assurance-question-projector.md",
        include_str!("../../../assets/prompts/assurance-question-projector.md"),
    ),
    (
        "assurance-question-reviewer.md",
        include_str!("../../../assets/prompts/assurance-question-reviewer.md"),
    ),
    (
        "assurance-repairer.md",
        include_str!("../../../assets/prompts/assurance-repairer.md"),
    ),
    (
        "assurance-reviewer.md",
        include_str!("../../../assets/prompts/assurance-reviewer.md"),
    ),
    (
        "assurance-skill-meaning-reviewer.md",
        include_str!("../../../assets/prompts/assurance-skill-meaning-reviewer.md"),
    ),
    (
        "assurance-skill-planner.md",
        include_str!("../../../assets/prompts/assurance-skill-planner.md"),
    ),
    (
        "assurance-skill-question-reviewer.md",
        include_str!("../../../assets/prompts/assurance-skill-question-reviewer.md"),
    ),
    (
        "assurance-skill-repairer.md",
        include_str!("../../../assets/prompts/assurance-skill-repairer.md"),
    ),
    (
        "assurance-skill-reviewer.md",
        include_str!("../../../assets/prompts/assurance-skill-reviewer.md"),
    ),
    (
        "feature-designer.md",
        include_str!("../../../assets/prompts/feature-designer.md"),
    ),
    (
        "feature-task-planner.md",
        include_str!("../../../assets/prompts/feature-task-planner.md"),
    ),
    (
        "feature-task-repairer.md",
        include_str!("../../../assets/prompts/feature-task-repairer.md"),
    ),
    (
        "feature-task-reviewer.md",
        include_str!("../../../assets/prompts/feature-task-reviewer.md"),
    ),
    (
        "implementer.md",
        include_str!("../../../assets/prompts/implementer.md"),
    ),
    (
        "interviewer.md",
        include_str!("../../../assets/prompts/interviewer.md"),
    ),
    (
        "playback.md",
        include_str!("../../../assets/prompts/playback.md"),
    ),
    (
        "question-framer.md",
        include_str!("../../../assets/prompts/question-framer.md"),
    ),
    (
        "repairer.md",
        include_str!("../../../assets/prompts/repairer.md"),
    ),
    (
        "reviewer.md",
        include_str!("../../../assets/prompts/reviewer.md"),
    ),
    (
        "spec-writer.md",
        include_str!("../../../assets/prompts/spec-writer.md"),
    ),
    (
        "story-splitter.md",
        include_str!("../../../assets/prompts/story-splitter.md"),
    ),
    (
        "task-carder.md",
        include_str!("../../../assets/prompts/task-carder.md"),
    ),
    (
        "test-auditor.md",
        include_str!("../../../assets/prompts/test-auditor.md"),
    ),
    (
        "test-lister.md",
        include_str!("../../../assets/prompts/test-lister.md"),
    ),
    (
        "test-writer.md",
        include_str!("../../../assets/prompts/test-writer.md"),
    ),
    (
        "wireframer.md",
        include_str!("../../../assets/prompts/wireframer.md"),
    ),
];

/// `assets/templates/<folder>/…`: `(folder, path within the folder, text)`.
pub const TEMPLATES: &[(&str, &str, &str)] = &[
    (
        "common",
        "docs/diagrams/conventions.md",
        include_str!("../../../assets/templates/common/docs/diagrams/conventions.md"),
    ),
    (
        "common",
        "gitignore",
        include_str!("../../../assets/templates/common/gitignore"),
    ),
    (
        "common",
        "lessons.md",
        include_str!("../../../assets/templates/common/lessons.md"),
    ),
    (
        "common",
        "scripts/check.sh",
        include_str!("../../../assets/templates/common/scripts/check.sh"),
    ),
    (
        "generic",
        "CONVENTIONS.md",
        include_str!("../../../assets/templates/generic/CONVENTIONS.md"),
    ),
    (
        "generic",
        "README.md",
        include_str!("../../../assets/templates/generic/README.md"),
    ),
    (
        "python",
        "CONVENTIONS.md",
        include_str!("../../../assets/templates/python/CONVENTIONS.md"),
    ),
    (
        "python",
        "pyproject.toml",
        include_str!("../../../assets/templates/python/pyproject.toml"),
    ),
    (
        "python",
        "src/{{crate}}/__init__.py",
        include_str!("../../../assets/templates/python/src/{{crate}}/__init__.py"),
    ),
    (
        "python",
        "tests/test_smoke.py",
        include_str!("../../../assets/templates/python/tests/test_smoke.py"),
    ),
    (
        "rust",
        "CONVENTIONS.md",
        include_str!("../../../assets/templates/rust/CONVENTIONS.md"),
    ),
    (
        "rust",
        "Cargo.toml",
        include_str!("../../../assets/templates/rust/Cargo.toml"),
    ),
    (
        "rust",
        "crates/{{name}}-core/Cargo.toml",
        include_str!("../../../assets/templates/rust/crates/{{name}}-core/Cargo.toml"),
    ),
    (
        "rust",
        "crates/{{name}}-core/src/lib.rs",
        include_str!("../../../assets/templates/rust/crates/{{name}}-core/src/lib.rs"),
    ),
    (
        "rust",
        "crates/{{name}}/Cargo.toml",
        include_str!("../../../assets/templates/rust/crates/{{name}}/Cargo.toml"),
    ),
    (
        "rust",
        "crates/{{name}}/src/main.rs",
        include_str!("../../../assets/templates/rust/crates/{{name}}/src/main.rs"),
    ),
    (
        "typescript",
        "CONVENTIONS.md",
        include_str!("../../../assets/templates/typescript/CONVENTIONS.md"),
    ),
    (
        "typescript",
        "package.json",
        include_str!("../../../assets/templates/typescript/package.json"),
    ),
    (
        "typescript",
        "src/index.test.ts",
        include_str!("../../../assets/templates/typescript/src/index.test.ts"),
    ),
    (
        "typescript",
        "src/index.ts",
        include_str!("../../../assets/templates/typescript/src/index.ts"),
    ),
    (
        "typescript",
        "tsconfig.json",
        include_str!("../../../assets/templates/typescript/tsconfig.json"),
    ),
];

/// The files of one template folder (`common`, `rust`, `typescript`, …).
pub fn template(folder: &str) -> Vec<(&'static str, &'static str)> {
    TEMPLATES
        .iter()
        .filter(|(f, _, _)| *f == folder)
        .map(|(_, p, t)| (*p, *t))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn listed(dir: &str, keep: impl Fn(&str) -> bool) -> Vec<String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
        let mut out: Vec<String> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .filter(|n| keep(n))
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out
    }

    #[test]
    fn template_list_matches_assets() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/templates");
        let mut on_disk = Vec::new();
        let mut stack = vec![dir.clone()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).expect("templates").flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.parent() != Some(dir.as_path()) && !p.ends_with(".DS_Store") {
                    on_disk.push(p.strip_prefix(&dir).expect("rel").display().to_string());
                }
            }
        }
        on_disk.sort();
        let mut embedded: Vec<String> = TEMPLATES
            .iter()
            .map(|(f, p, _)| format!("{f}/{p}"))
            .collect();
        embedded.sort();
        assert_eq!(
            embedded, on_disk,
            "regenerate TEMPLATES when templates change"
        );
        for folder in ["common", "rust", "typescript", "python", "generic"] {
            assert!(!template(folder).is_empty(), "{folder}");
        }
    }

    #[test]
    fn prompt_list_matches_assets() {
        let embedded: Vec<String> = PROMPTS.iter().map(|(n, _)| n.to_string()).collect();
        assert_eq!(
            embedded,
            listed("../../assets/prompts", |n| n.ends_with(".md"))
        );
        assert!(PROMPTS.iter().all(|(_, text)| text.starts_with("+++")));
    }
}
