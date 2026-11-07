//! UI fixtures from real initialized projects, retained histories and bundled
//! worker results. Observation heads are normalized only after guarded reads.
use qboot_core::{
    ProjectView,
    engine::{
        Engine,
        source_views::{DocumentSource, DocumentSources, SourceSelection, SourceViewState},
    },
    init::{self, InitOptions},
    intake::{self, IntakeAnswers, IntakeDefaults},
    knowledge::extractor::PinnedWorker,
};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    time::{Duration, Instant},
};

type FileViews = BTreeMap<String, qboot_core::project::FileView>;
type DetailViews = BTreeMap<String, DocumentSource>;
pub struct SourceFixtures {
    pub project: ProjectView,
    pub projects: BTreeMap<String, ProjectView>,
    pub files: BTreeMap<String, FileViews>,
    pub observations: BTreeMap<String, DocumentSources>,
    pub details: BTreeMap<String, BTreeMap<String, DocumentSource>>,
}

fn project_views(engine: &Engine) -> anyhow::Result<(ProjectView, FileViews)> {
    let mut snapshot = engine.snapshot();
    snapshot.root = "~/work/source-intake".into();
    snapshot.version = 1;
    // Native event coalescing is not a fixture authority or an activity test.
    snapshot.activity.clear();
    let files = snapshot
        .files
        .iter()
        .filter(|entry| entry.path != "docs/reference/invalid.txt")
        .map(|entry| Ok((entry.path.clone(), engine.view(&entry.path)?)))
        .collect::<anyhow::Result<_>>()?;
    Ok((ProjectView::from(snapshot), files))
}

async fn capture(engine: &Engine, label: &str) -> anyhow::Result<(DocumentSources, DetailViews)> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let result = (|| -> anyhow::Result<_> {
            let mut list = engine.document_sources(None)?;
            anyhow::ensure!(
                list.state == SourceViewState::Ready || list.state == SourceViewState::Retained,
                "source observation is not ready"
            );
            let mut details = BTreeMap::new();
            for row in &list.rows {
                let current = engine.document_source(
                    SourceSelection {
                        path: row.path.clone(),
                        receipt: row.receipt.clone(),
                        inventory_head: list.inventory_head.clone(),
                    },
                    None,
                )?;
                for version in &current.history {
                    let detail = engine.document_source(
                        SourceSelection {
                            receipt: version.receipt.clone(),
                            ..current.selection.clone()
                        },
                        None,
                    )?;
                    details.insert(version.receipt.clone(), detail);
                }
            }
            anyhow::ensure!(
                engine.document_sources(None)?.inventory_head == list.inventory_head,
                "observation changed during fixture capture"
            );
            // Random native watcher session IDs are deliberately not fixture
            // authority. The real receipts/source hashes remain unmodified.
            let head = Some(qboot_core::hash::sha256_hex(
                format!("source-ui-fixture-{label}").as_bytes(),
            ));
            list.inventory_head = head.clone();
            if let Some(next) = &mut list.next {
                next.inventory_head = head.clone();
            }
            for detail in details.values_mut() {
                detail.selection.inventory_head = head.clone();
            }
            Ok((list, details))
        })();
        match result {
            Ok(value) => return Ok(value),
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => {
                if !engine.read_only() {
                    let _ = engine.refresh_document_inventory();
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        }
    }
}

pub async fn ui_views(root: &Path, worker: &PinnedWorker) -> anyhow::Result<SourceFixtures> {
    fs::create_dir_all(root)?;
    let intake = intake::resolve(
        &IntakeAnswers {
            name: Some("source-intake".into()),
            purpose: Some("Refine application design from retained documents.".into()),
            users: vec!["Developer".into()],
            project_type: Some("cli".into()),
            ..Default::default()
        },
        &IntakeDefaults::for_folder("source-intake"),
    )
    .map_err(|errors| anyhow::anyhow!("invalid source fixture intake: {errors:?}"))?;
    init::init(root, &intake, &InitOptions::default())?;
    fs::create_dir_all(root.join("docs/reference"))?;
    fs::create_dir_all(root.join("backlog/screens"))?;
    fs::write(root.join("backlog/screens/design.png"), b"\x89PNG\r\n\xff")?;
    fs::write(
        root.join("docs/reference/notes.md"),
        "# Source notes\nKeep café names exactly.\n<script>window.sourceExecuted = true</script>\n",
    )?;
    fs::write(
        root.join("docs/reference/call.vtt"),
        "WEBVTT\n\n00:01.000 --> 00:02.500\nKeep the original transcript timing.\n",
    )?;
    fs::write(
        root.join("docs/reference/reference.pdf"),
        include_bytes!("../../qboot-extract-worker/tests/fixtures/two-page-unicode.pdf"),
    )?;
    fs::write(
        root.join("docs/reference/partial.pdf"),
        include_bytes!("../../qboot-extract-worker/tests/fixtures/text-inline-image.pdf"),
    )?;
    fs::write(
        root.join("docs/reference/scan.pdf"),
        include_bytes!("../../qboot-extract-worker/tests/fixtures/image-only.pdf"),
    )?;
    fs::write(
        root.join("docs/reference/word.docx"),
        include_bytes!("../../qboot-extract-worker/tests/fixtures/simple.docx"),
    )?;
    fs::write(root.join("docs/reference/call.wav"), b"RIFF\x00recording")?;
    fs::write(root.join("docs/reference/invalid.txt"), b"\xffinvalid UTF8")?;
    let engine = Engine::open(root, false)?;
    let mut observations = BTreeMap::new();
    let mut details = BTreeMap::new();
    let mut projects = BTreeMap::new();
    let mut files = BTreeMap::new();
    let (project, file_views) = project_views(&engine)?;
    projects.insert("paused".into(), project);
    files.insert("paused".into(), file_views);
    observations.insert("paused".into(), engine.document_sources(None)?);
    details.insert("paused".into(), BTreeMap::new());
    engine.watch()?;
    let (list, versions) = capture(&engine, "before").await?;
    observations.insert("before".into(), list);
    details.insert("before".into(), versions);
    let (project, file_views) = project_views(&engine)?;
    projects.insert("before".into(), project);
    files.insert("before".into(), file_views);
    for (label, path) in [
        ("pdf", "reference.pdf"),
        ("docx", "word.docx"),
        ("partial", "partial.pdf"),
        ("scan", "scan.pdf"),
    ] {
        engine
            .extract_document(
                &format!("docs/reference/{path}"),
                worker,
                &Default::default(),
                Default::default(),
            )
            .await?;
        let (list, versions) = capture(&engine, label).await?;
        observations.insert(label.into(), list);
        details.insert(label.into(), versions);
        let (project, file_views) = project_views(&engine)?;
        projects.insert(label.into(), project);
        files.insert(label.into(), file_views);
    }
    let path = root.join("docs/reference/notes.md");
    fs::write(
        &path,
        "# Corrected source notes\nKeep café names exactly; preserve the original version.\n",
    )?;
    engine.on_changes(&std::collections::BTreeSet::from([path.clone()]));
    let _ = engine.refresh_document_inventory();
    let (list, versions) = capture(&engine, "corrected").await?;
    observations.insert("corrected".into(), list);
    details.insert("corrected".into(), versions);
    let (project, file_views) = project_views(&engine)?;
    projects.insert("corrected".into(), project);
    files.insert("corrected".into(), file_views);
    fs::remove_file(&path)?;
    engine.on_changes(&std::collections::BTreeSet::from([path]));
    let _ = engine.refresh_document_inventory();
    let (list, versions) = capture(&engine, "removed").await?;
    observations.insert("removed".into(), list);
    details.insert("removed".into(), versions);
    let (project, file_views) = project_views(&engine)?;
    projects.insert("removed".into(), project.clone());
    projects.insert("retained".into(), project);
    files.insert("removed".into(), file_views.clone());
    files.insert("retained".into(), file_views);
    let registered = root.join("docs/intake.md");
    let original = fs::read(&registered)?;
    fs::write(&registered, "Outside edit of registered intake.\n")?;
    engine.on_changes(&std::collections::BTreeSet::from([registered.clone()]));
    let _ = engine.refresh_document_inventory();
    let (list, versions) = capture(&engine, "managed-edit").await?;
    observations.insert("managed-edit".into(), list);
    details.insert("managed-edit".into(), versions);
    let (project, file_views) = project_views(&engine)?;
    projects.insert("managed-edit".into(), project);
    files.insert("managed-edit".into(), file_views);
    fs::write(&registered, original)?;
    engine.on_changes(&std::collections::BTreeSet::from([registered]));
    let _ = engine.refresh_document_inventory();
    let (list, versions) = capture(&engine, "managed-restored").await?;
    observations.insert("managed-restored".into(), list);
    details.insert("managed-restored".into(), versions);
    let (project, file_views) = project_views(&engine)?;
    projects.insert("managed-restored".into(), project.clone());
    projects.insert("retained".into(), project);
    files.insert("managed-restored".into(), file_views.clone());
    files.insert("retained".into(), file_views);
    let readonly = Engine::open(root, true)?;
    let (list, versions) = capture(&readonly, "retained").await?;
    observations.insert("retained".into(), list);
    details.insert("retained".into(), versions);
    Ok(SourceFixtures {
        project: projects
            .get("before")
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("missing initial source project"))?,
        projects,
        files,
        observations,
        details,
    })
}
