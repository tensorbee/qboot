//! The app's signed bytes, not an adjacent file or project manifest, select code.
use qboot_core::{error::CoreError, knowledge::extractor::PinnedWorker};
include!(concat!(env!("OUT_DIR"), "/extractor_payload.rs"));
pub fn bundled_worker() -> Result<PinnedWorker, CoreError> {
    let (bytes, sha) = BUNDLED_WORKER.ok_or_else(|| {
        CoreError::Refused("this development build has no prepared document worker".into())
    })?;
    PinnedWorker::from_bundled_bytes(bytes, sha)
}
/// Application-owned extraction service; no project can replace this worker.
#[derive(Default)]
pub struct State {
    worker: Option<Result<std::sync::Arc<PinnedWorker>, String>>,
}
impl State {
    pub fn load() -> Self {
        Self {
            worker: Some(
                bundled_worker()
                    .map(std::sync::Arc::new)
                    .map_err(|e| e.to_string()),
            ),
        }
    }
    pub fn worker(&self) -> Result<std::sync::Arc<PinnedWorker>, CoreError> {
        self.worker
            .as_ref()
            .ok_or_else(|| CoreError::Refused("document worker has not been loaded".into()))?
            .clone()
            .map_err(CoreError::Refused)
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    #[test]
    fn prepared_application_payload_is_pinned_and_tampering_is_rejected() {
        let (bytes, sha) =
            BUNDLED_WORKER.expect("run cargo xtask extractor before testing the app");
        assert!(bundled_worker().is_ok());
        assert!(PinnedWorker::from_bundled_bytes(bytes, &"0".repeat(64)).is_err());
        let mut changed = bytes.to_vec();
        changed[0] ^= 1;
        assert!(PinnedWorker::from_bundled_bytes(&changed, sha).is_err());
    }
}
