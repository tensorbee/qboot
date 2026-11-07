//! Exercise the actual sidecar and parent protocol, not a parser in the app.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    hash::sha256_hex,
    knowledge::{
        extracted::{BinaryAnchor, ExtractionOutcome},
        extractor::{PinnedWorker, Policy},
        scan::{SourceFile, SourceFormat},
        store::Store,
    },
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use tokio_util::sync::CancellationToken;
const AT: &str = "2026-11-06T10:00:00Z";
fn receipt(root: &Path, raw: &[u8], format: SourceFormat) -> qboot_core::knowledge::store::Receipt {
    let mut store = Store::open_write(root).unwrap();
    store
        .capture_document(
            &SourceFile {
                path: if format == SourceFormat::Pdf {
                    "docs/source.pdf"
                } else {
                    "docs/source.docx"
                }
                .into(),
                format,
                original: raw.to_vec(),
                sha256: sha256_hex(raw),
                managed_edit: false,
            },
            AT,
        )
        .unwrap()
}
fn worker() -> PinnedWorker {
    let path = Path::new(env!("CARGO_BIN_EXE_qboot-extract-worker"));
    let bytes = fs::read(path).unwrap();
    PinnedWorker::pin(path, &sha256_hex(&bytes)).unwrap()
}
#[tokio::test]
async fn actual_process_acknowledges_limits_and_extracts_pdf_and_docx_with_raw_binding() {
    let worker = worker();
    let policy = Policy::default();
    for (raw, format) in [
        (
            include_bytes!("fixtures/two-page-unicode.pdf").as_slice(),
            SourceFormat::Pdf,
        ),
        (
            include_bytes!("fixtures/simple.docx").as_slice(),
            SourceFormat::Docx,
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let receipt = receipt(root.path(), raw, format);
        let source = worker
            .extract(&receipt, raw, &policy, CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(source.outcome, ExtractionOutcome::Ready);
        source.verify(&receipt, raw).unwrap();
        assert!(source.units.iter().any(|u| u.text.contains("Café")));
        if format == SourceFormat::Pdf {
            assert!(source.units.iter().any(|u| u.anchor
                == BinaryAnchor::PdfPage {
                    page: 2,
                    segment: 1
                }));
        }
    }
}
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}
fn fake(root: &Path, body: &str) -> PinnedWorker {
    let path = root.join("fake-worker");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    PinnedWorker::pin(&path, &sha256_hex(&fs::read(&path).unwrap())).unwrap()
}
fn hello() -> String {
    format!(
        r#"hello='{{"type":"hello","protocol":1,"pid":'$$',"build":"{}"}}'
printf '\000\000\000'
printf "\\$(printf '%03o' ${{#hello}})"
printf '%s' "$hello"
"#,
        qboot_core::knowledge::extractor::BUILD
    )
}
#[tokio::test]
async fn no_document_bytes_are_sent_without_an_installed_limit_ack() {
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("observed-input");
    let body = format!(
        "{}\n/bin/cat > {}",
        hello(),
        shell_quote(log.to_str().unwrap())
    );
    let worker = fake(root.path(), &body);
    let raw = b"%PDF SECRET_UNACKNOWLEDGED_DOCUMENT";
    let receipt = receipt(root.path(), raw, SourceFormat::Pdf);
    let policy = Policy {
        wall_ms: 1500,
        ..Policy::default()
    };
    assert!(
        worker
            .extract(&receipt, raw, &policy, CancellationToken::new())
            .await
            .is_err()
    );
    let observed = fs::read(log).unwrap();
    assert!(
        observed
            .windows(b"configure".len())
            .any(|w| w == b"configure"),
        "the fake helper received configuration"
    );
    assert!(
        !observed.windows(raw.len()).any(|w| w == raw),
        "raw bytes crossed the acknowledgement gate"
    );
}
#[tokio::test]
async fn oversized_frames_hanging_workers_and_cancellation_do_not_publish_sources() {
    let root = tempfile::tempdir().unwrap();
    let raw = b"%PDF failed-worker fixture";
    let receipt = receipt(root.path(), raw, SourceFormat::Pdf);
    let oversized = fake(root.path(), "printf '\\177\\377\\377\\377'\n/bin/sleep 10");
    let policy = Policy {
        wall_ms: 200,
        ..Policy::default()
    };
    assert!(
        oversized
            .extract(&receipt, raw, &policy, CancellationToken::new())
            .await
            .is_err()
    );
    let hanging = fake(root.path(), "/bin/sleep 10");
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    let full_policy = Policy::default();
    let (result, ()) = tokio::join!(
        hanging.extract(&receipt, raw, &full_policy, cancel),
        async move {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            trigger.cancel();
        }
    );
    assert!(result.is_err());
    let store = Store::open_read(root.path()).unwrap();
    assert_eq!(store.current().len(), 1);
    assert!(store.current()[0].body.text.is_none());
}
#[tokio::test]
async fn dropping_an_extraction_future_terminates_its_owned_process_group() {
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("owned-pids");
    let body = format!(
        "/bin/sleep 30 &\necho \"$$ $!\" > {}\nwait",
        shell_quote(log.to_str().unwrap())
    );
    let worker = fake(root.path(), &body);
    let raw = b"%PDF cancelled-future fixture";
    let receipt = receipt(root.path(), raw, SourceFormat::Pdf);
    let task = tokio::spawn(async move {
        worker
            .extract(&receipt, raw, &Policy::default(), CancellationToken::new())
            .await
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while !log.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "fake worker did not start"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let pids = fs::read_to_string(log).unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        let mut live = false;
        for pid in pids.split_ascii_whitespace() {
            let out = tokio::process::Command::new("/bin/ps")
                .args(["-o", "stat=", "-p", pid])
                .output()
                .await
                .unwrap();
            let status = String::from_utf8_lossy(&out.stdout);
            live |= status
                .split_ascii_whitespace()
                .any(|state| !state.starts_with('Z'));
        }
        if !live {
            break;
        }
        if std::time::Instant::now() >= deadline {
            // Cleanup only PIDs emitted by this owned fixture, even on the red run.
            for pid in pids.split_ascii_whitespace() {
                if let Some(pid) = pid
                    .parse::<i32>()
                    .ok()
                    .and_then(rustix::process::Pid::from_raw)
                {
                    let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
                }
            }
            panic!("aborted extraction left owned processes running: {pids}");
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}
