//! Actual worker + initialized project's durable watcher/inventory integration.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    engine::Engine,
    error::CoreError,
    hash::sha256_hex,
    init::{self, InitOptions},
    intake::{self, IntakeAnswers, IntakeDefaults},
    knowledge::{
        extractor::{PinnedWorker, Policy},
        store::{Inventory, PresenceStatus, Store},
    },
};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
fn project() -> (tempfile::TempDir, Engine) {
    let root = tempfile::tempdir().unwrap();
    let intake = intake::resolve(
        &IntakeAnswers {
            purpose: Some("Extract source documentation".into()),
            users: vec!["Developer".into()],
            project_type: Some("cli".into()),
            ..Default::default()
        },
        &IntakeDefaults::for_folder("extraction"),
    )
    .unwrap();
    init::init(root.path(), &intake, &InitOptions::default()).unwrap();
    fs::create_dir_all(root.path().join("docs/uploads")).unwrap();
    fs::write(
        root.path().join("docs/uploads/source.pdf"),
        include_bytes!("fixtures/two-page-unicode.pdf"),
    )
    .unwrap();
    let engine = Engine::open(root.path(), false).unwrap();
    engine.watch().unwrap();
    (root, engine)
}
const SOURCE: &str = "docs/uploads/source.pdf";

// This is an explicit fresh-selection attempt after a guarded refusal, never
// permission to attach the old worker result or retry extraction faults.
fn watch_observation_changed(error: &CoreError) -> bool {
    matches!(error, CoreError::Parse(e)
        if e.code == "knowledge.store.integrity"
            && e.path == ".qboot/knowledge"
            && e.line == 1
            && e.message == "watch observation changed; revalidate sources before acceptance")
}

fn revalidation_refusal(error: &CoreError) -> bool {
    watch_observation_changed(error)
        || matches!(error, CoreError::Refused(message)
            if message == "documents changed before extraction"
                || message == "selected document version changed; refresh before extracting")
}

fn assert_original(engine: &Engine, inventory: &Inventory, expected_sha: &str) {
    assert_eq!(
        sha256_hex(&fs::read(engine.root().join(SOURCE)).unwrap()),
        expected_sha,
        "the original source changed; revalidation must not conceal an edit"
    );
    if let Some(document) = inventory.documents.get(SOURCE) {
        assert_eq!(document.sha256, expected_sha, "the observed source changed");
    }
}

async fn ready(engine: &Engine, expected_sha: &str, deadline: Instant) -> Inventory {
    // Subscribe before checking so an event between observation and recv is kept.
    let mut events = engine.subscribe();
    loop {
        assert!(Instant::now() < deadline, "document revalidation timed out");
        match engine.observed_documents() {
            Ok(inventory) => {
                assert_original(engine, &inventory, expected_sha);
                if inventory.documents.contains_key(SOURCE) {
                    return inventory;
                }
            }
            Err(error) if revalidation_refusal(&error) => {}
            Err(CoreError::Refused(message))
                if message == "documents have not been reconciled"
                    || message
                        == "document watching is not ready; the last inventory was preserved" => {}
            Err(error) => panic!("unexpected document observation error: {error:?}"),
        }
        match tokio::time::timeout_at(deadline.into(), events.recv()).await {
            Ok(Ok(_)) | Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => {}
            other => panic!("document observation did not recover before the deadline: {other:?}"),
        }
    }
}

async fn extract_revalidated(engine: &Engine, expected_sha: &str, deadline: Instant) -> Inventory {
    extract_revalidated_with(engine, expected_sha, deadline, &worker()).await
}

async fn extract_revalidated_with(
    engine: &Engine,
    expected_sha: &str,
    deadline: Instant,
    pinned: &PinnedWorker,
) -> Inventory {
    let policy = Policy::default();
    loop {
        let inventory = ready(engine, expected_sha, deadline).await;
        let selection = qboot_core::engine::source_views::SourceSelection {
            path: SOURCE.into(),
            receipt: inventory.documents[SOURCE].receipt.clone(),
            inventory_head: inventory.head.clone(),
        };
        let attempt =
            engine.extract_selected_document(&selection, pinned, &policy, CancellationToken::new());
        match tokio::time::timeout_at(deadline.into(), attempt).await {
            Ok(Ok(next)) => {
                assert!(
                    Instant::now() < deadline,
                    "extraction exceeded the shared deadline"
                );
                assert_original(engine, &next, expected_sha);
                return next;
            }
            Ok(Err(error)) if revalidation_refusal(&error) => {
                eprintln!("Explicit source revalidation after guarded refusal: {error}");
                // The next iteration awaits the watcher's fresh reconciliation,
                // rechecks the exact raw SHA and selects its new receipt/head.
            }
            other => panic!("extraction failed without a revalidation opportunity: {other:?}"),
        }
    }
}

#[test]
fn retries_only_typed_observation_or_exact_selection_admission_refusals() {
    use qboot_core::error::ParseError;
    let stale = || {
        ParseError::new(
            "knowledge.store.integrity",
            ".qboot/knowledge",
            1,
            "watch observation changed; revalidate sources before acceptance",
        )
    };
    assert!(revalidation_refusal(&CoreError::Parse(stale())));
    for message in [
        "documents changed before extraction",
        "selected document version changed; refresh before extracting",
    ] {
        assert!(revalidation_refusal(&CoreError::Refused(message.into())));
    }
    let mut wrong_code = stale();
    wrong_code.code = "knowledge.extractor.failure".into();
    let mut wrong_path = stale();
    wrong_path.path = "docs/uploads/source.pdf".into();
    for error in [
        CoreError::Parse(wrong_code),
        CoreError::Parse(wrong_path),
        CoreError::Refused(stale().message),
        CoreError::Refused("another document extraction is running".into()),
        CoreError::Refused("document extraction was cancelled".into()),
        CoreError::Refused("worker executable does not match the trusted bundle".into()),
    ] {
        assert!(!revalidation_refusal(&error), "unexpected retry: {error:?}");
    }
}

fn worker() -> PinnedWorker {
    let path = Path::new(env!("CARGO_BIN_EXE_qboot-extract-worker"));
    PinnedWorker::pin(path, &sha256_hex(&fs::read(path).unwrap())).unwrap()
}

#[tokio::test]
async fn stale_selected_receipt_or_inventory_head_refuses_before_the_worker_is_launched() {
    use std::os::unix::fs::PermissionsExt;
    for change_head in [true, false] {
        let (root, engine) = project();
        let deadline = Instant::now() + Duration::from_secs(10);
        let expected_sha = sha256_hex(include_bytes!("fixtures/two-page-unicode.pdf"));
        let prior = ready(&engine, &expected_sha, deadline).await;
        // Test orchestration must not invalidate the project observation itself.
        let harness = tempfile::tempdir().unwrap();
        let marker = harness.path().join("selected-worker-started");
        let wrapper = harness.path().join("selected-worker");
        let quote = |s: &str| format!("'{}'", s.replace('\'', "'\"'\"'"));
        fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\necho started > {}\nexec {}\n",
                quote(marker.to_str().unwrap()),
                quote(env!("CARGO_BIN_EXE_qboot-extract-worker"))
            ),
        )
        .unwrap();
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
        let worker =
            PinnedWorker::pin(&wrapper, &sha256_hex(&fs::read(&wrapper).unwrap())).unwrap();
        let policy = Policy::default();
        loop {
            let fresh = ready(&engine, &expected_sha, deadline).await;
            let mut selected = qboot_core::engine::source_views::SourceSelection {
                path: SOURCE.into(),
                receipt: fresh.documents[SOURCE].receipt.clone(),
                inventory_head: fresh.head.clone(),
            };
            // Reapply the deliberately invalid field to this exact observation.
            if change_head {
                selected.inventory_head = Some("f".repeat(64));
            } else {
                selected.receipt = "f".repeat(64);
            }
            let attempt = engine.extract_selected_document(
                &selected,
                &worker,
                &policy,
                CancellationToken::new(),
            );
            let result = tokio::time::timeout_at(deadline.into(), attempt).await;
            assert!(
                !marker.exists(),
                "stale selection launched the child worker"
            );
            match result.expect("selection admission exceeded the shared deadline") {
                Err(CoreError::Refused(message))
                    if message
                        == "selected document version changed; refresh before extracting" =>
                {
                    break;
                }
                Err(error) if watch_observation_changed(&error) => {
                    // Only a preceding typed epoch refusal may revalidate. The
                    // intentionally wrong head/receipt must never reach a child.
                }
                other => {
                    panic!("the exact selection guard did not reject the invalid field: {other:?}")
                }
            }
        }
        let after = ready(&engine, &expected_sha, deadline).await;
        assert_eq!(after.documents, prior.documents);
        assert_eq!(after.managed, prior.managed);
        assert_eq!(after.ownership_sha256, prior.ownership_sha256);
        assert_eq!(after.capture_head, prior.capture_head);
        let store = Store::open_read(root.path()).unwrap();
        assert_eq!(store.head(), prior.capture_head.as_deref());
        assert_eq!(
            store.current().len(),
            1,
            "no extraction receipt may be published"
        );
        assert_original(&engine, &after, &expected_sha);
    }
}
#[tokio::test]
async fn extracted_document_is_published_with_a_durable_inventory_checkpoint() {
    let (root, engine) = project();
    let deadline = Instant::now() + Duration::from_secs(10);
    let expected_sha = sha256_hex(include_bytes!("fixtures/two-page-unicode.pdf"));
    let prior = ready(&engine, &expected_sha, deadline).await;
    assert_eq!(
        prior.documents["docs/uploads/source.pdf"].status,
        PresenceStatus::ExtractionNeeded
    );
    let next = extract_revalidated(&engine, &expected_sha, deadline).await;
    let entry = &next.documents["docs/uploads/source.pdf"];
    assert_eq!(entry.status, PresenceStatus::Ready);
    assert_ne!(
        entry.receipt,
        prior.documents["docs/uploads/source.pdf"].receipt
    );
    let store = Store::open_read(root.path()).unwrap();
    assert_eq!(store.tracked_inventory().unwrap(), next);
    let receipt = store
        .current()
        .into_iter()
        .find(|r| r.id == entry.receipt)
        .unwrap();
    let extracted = store
        .load_extracted(&receipt.id, &receipt.body.text.as_ref().unwrap().version)
        .unwrap();
    assert!(extracted.units[0].text.contains("Café"));
    assert_eq!(
        extracted.raw.receipt_id,
        prior.documents["docs/uploads/source.pdf"].receipt
    );
    assert_eq!(
        store.binary_input(&entry.receipt).unwrap().1,
        include_bytes!("fixtures/two-page-unicode.pdf")
    );
    assert!(
        store
            .binary_input(&prior.documents["docs/uploads/source.pdf"].receipt)
            .is_err()
    );
    assert_eq!(
        engine.refresh_document_inventory().unwrap().documents,
        next.documents
    );
}
#[tokio::test]
async fn a_changed_document_cannot_receive_an_old_result_and_only_one_job_runs() {
    use std::os::unix::fs::PermissionsExt;
    let (_root, engine) = project();
    let deadline = Instant::now() + Duration::from_secs(10);
    let expected_sha = sha256_hex(include_bytes!("fixtures/two-page-unicode.pdf"));
    let _ = ready(&engine, &expected_sha, deadline).await;
    let harness = tempfile::tempdir().unwrap();
    let marker = harness.path().join("worker-started");
    let release = harness.path().join("worker-release");
    let wrapper = harness.path().join("delayed-worker");
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\"'\"'"));
    fs::write(
        &wrapper,
        format!(
            // The worker's wall deadline also bounds this barrier on test failure.
            "#!/bin/sh\necho started > {}\nwhile [ ! -e {} ]; do /bin/sleep 0.01; done\nexec {}\n",
            quote(marker.to_str().unwrap()),
            quote(release.to_str().unwrap()),
            quote(env!("CARGO_BIN_EXE_qboot-extract-worker"))
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    let delayed = PinnedWorker::pin(&wrapper, &sha256_hex(&fs::read(&wrapper).unwrap())).unwrap();
    let clone = engine.clone();
    let job = tokio::spawn(async move {
        clone
            .extract_document(
                "docs/uploads/source.pdf",
                &delayed,
                &Policy::default(),
                CancellationToken::new(),
            )
            .await
    });
    let marker_deadline = deadline.min(Instant::now() + Duration::from_secs(5));
    while !marker.exists() {
        assert!(Instant::now() < marker_deadline);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let busy = engine
        .extract_document(
            "docs/uploads/source.pdf",
            &worker(),
            &Policy::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert!(
        busy.to_string().contains("another document extraction"),
        "{busy}"
    );
    let path = engine.root().join("docs/uploads/source.pdf");
    fs::write(&path, include_bytes!("fixtures/image-only.pdf")).unwrap();
    engine.on_changes(&std::collections::BTreeSet::from([path]));
    fs::write(release, b"release").unwrap();
    assert!(
        job.await.unwrap().is_err(),
        "an edited document accepted a stale extraction"
    );
    let expected_sha = sha256_hex(include_bytes!("fixtures/image-only.pdf"));
    let current = ready(&engine, &expected_sha, deadline).await;
    assert_eq!(
        current.documents["docs/uploads/source.pdf"].status,
        PresenceStatus::ExtractionNeeded
    );
    let next = extract_revalidated(&engine, &expected_sha, deadline).await;
    assert_eq!(
        next.documents["docs/uploads/source.pdf"].status,
        PresenceStatus::ExtractionNeeded
    );
    assert_ne!(
        next.documents["docs/uploads/source.pdf"].receipt,
        current.documents["docs/uploads/source.pdf"].receipt
    );
}

#[tokio::test]
async fn an_unchanged_source_requires_a_fresh_selection_after_a_guarded_worker_refusal() {
    use std::os::unix::fs::PermissionsExt;
    let (root, engine) = project();
    let deadline = Instant::now() + Duration::from_secs(10);
    let raw = include_bytes!("fixtures/two-page-unicode.pdf");
    let expected_sha = sha256_hex(raw);
    let initial = ready(&engine, &expected_sha, deadline).await;
    let harness = tempfile::tempdir().unwrap();
    let started = harness.path().join("first-worker-started");
    let release = harness.path().join("release-first-worker");
    let invocations = harness.path().join("worker-invocations");
    let wrapper = harness.path().join("guarded-worker");
    let quote = |s: &Path| format!("'{}'", s.to_str().unwrap().replace('\'', "'\"'\"'"));
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nprintf 'started\\n' >> {}\nif [ ! -e {} ]; then\n  : > {}\n  while [ ! -e {} ]; do /bin/sleep 0.01; done\nfi\nexec {}\n",
            quote(&invocations), quote(&started), quote(&started), quote(&release),
            quote(Path::new(env!("CARGO_BIN_EXE_qboot-extract-worker"))),
        ),
    ).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    let pinned = PinnedWorker::pin(&wrapper, &sha256_hex(&fs::read(&wrapper).unwrap())).unwrap();
    let clone = engine.clone();
    let expected_for_job = expected_sha.clone();
    let job = tokio::spawn(async move {
        extract_revalidated_with(&clone, &expected_for_job, deadline, &pinned).await
    });
    // Poll a concrete child handshake, not a quiet interval or guessed settling delay.
    while !started.exists() {
        assert!(
            Instant::now() < deadline,
            "first child did not reach its barrier"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let source = engine.root().join(SOURCE);
    assert_eq!(fs::read(&source).unwrap(), raw);
    engine.on_changes(&std::collections::BTreeSet::from([source.clone()]));
    let refreshed = engine.refresh_document_inventory().unwrap();
    assert_original(&engine, &refreshed, &expected_sha);
    assert_eq!(
        refreshed.documents[SOURCE].receipt,
        initial.documents[SOURCE].receipt
    );
    fs::write(&release, b"release").unwrap();
    let final_inventory = tokio::time::timeout_at(deadline.into(), job)
        .await
        .unwrap()
        .unwrap();
    assert!(Instant::now() < deadline);
    assert_original(&engine, &final_inventory, &expected_sha);
    let count = fs::read_to_string(&invocations).unwrap().lines().count();
    assert!(
        count >= 2,
        "the invalidated first result must require another worker: {count}"
    );
    assert_eq!(fs::read(&source).unwrap(), raw);
    let entry = &final_inventory.documents[SOURCE];
    assert_eq!(entry.status, PresenceStatus::Ready);
    assert_ne!(entry.receipt, initial.documents[SOURCE].receipt);
    let store = Store::open_read(root.path()).unwrap();
    assert_eq!(store.tracked_inventory().unwrap(), final_inventory);
    assert_eq!(store.binary_input(&entry.receipt).unwrap().1, raw);
}
