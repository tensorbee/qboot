//! Immutable pairing objects, separate from committed generation/publication.
use super::super::generation::{
    MAX_QUESTION_BLOCK_BYTES, MAX_QUESTION_PAIR_BYTES, QuestionPairEvidence,
};
use super::*;

impl Store {
    /// Retain data only; this does not activate a question or source capability.
    pub fn capture_question_pair(
        &mut self,
        pair: &QuestionPairEvidence,
    ) -> Result<String, CoreError> {
        if self._writer.is_none() {
            return Err(CoreError::ReadOnly);
        }
        if self.poisoned {
            return Err(error(
                "source publication was interrupted; reopen before retaining a pair",
            ));
        }
        let metadata = pair.metadata()?;
        QuestionPairEvidence::decode(pair.id(), &metadata, pair.block().as_bytes())?;
        self.require_capture_prefix()?;
        self.objects
            .publish(pair.block_sha256(), pair.block().as_bytes())?;
        self.objects.publish(pair.id(), &metadata)?;
        Ok(pair.id().to_string())
    }
    /// Failed lookups exhaust this quota: an I/O failure can consume bytes
    /// before returning an error, so its unused portion cannot be reclaimed.
    pub fn load_question_pair(
        &self,
        id: &str,
        remaining: &mut usize,
    ) -> Result<QuestionPairEvidence, CoreError> {
        if *remaining == 0 {
            return Err(error("question pair read budget is exhausted"));
        }
        let result = (|| {
            if !digest(id) {
                return Err(error("invalid question pair object hash"));
            }
            let metadata = self
                .objects
                .read(id, (*remaining).min(MAX_QUESTION_PAIR_BYTES))?;
            *remaining -= metadata.len();
            let block_id = QuestionPairEvidence::block_reference(id, &metadata)?;
            if *remaining == 0 {
                return Err(error("question pair read budget is exhausted"));
            }
            let block = self
                .objects
                .read(&block_id, (*remaining).min(MAX_QUESTION_BLOCK_BYTES))?;
            *remaining -= block.len();
            QuestionPairEvidence::decode(id, &metadata, &block).map_err(Into::into)
        })();
        if result.is_err() {
            *remaining = 0;
        }
        result
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::knowledge::input::QuestionContext;
    use std::fs;
    fn load(store: &Store, id: &str) -> Result<QuestionPairEvidence, CoreError> {
        let mut remaining = MAX_QUESTION_PAIR_BYTES + MAX_QUESTION_BLOCK_BYTES;
        store.load_question_pair(id, &mut remaining)
    }
    fn pair() -> QuestionPairEvidence {
        QuestionPairEvidence::from_fragment(QuestionContext {
            question_id: "Q-VIS-007".into(), scope: "vision".into(), category: "actors".into(), text: "Who?".into(), why: "Access".into(), options: vec![], proposed_default: String::new(), blocks: vec![], mandatory: true,
        }, "docs/interview/vision/round-01.md#Q-VIS-007", "<!-- qboot:question id=Q-VIS-007 category=actors priority=1 -->\n**Who?**\n\nWhy: Access (R-CON-001)\n<!-- /qboot:question -->\n").unwrap()
    }
    #[test]
    fn failed_partial_reads_exhaust_the_shared_budget_before_any_retry() {
        for until_failure in [0, 1] {
            let root = tempfile::tempdir().unwrap();
            let pair = pair();
            let mut store = Store::open_write(root.path()).unwrap();
            let id = store.capture_question_pair(&pair).unwrap();
            store.objects.2.set(Some(until_failure));
            let mut budget = MAX_QUESTION_PAIR_BYTES + MAX_QUESTION_BLOCK_BYTES;
            let error = store.load_question_pair(&id, &mut budget).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("injected partial object read after 1 bytes"),
                "{error}"
            );
            assert_eq!(
                budget, 0,
                "uncertain consumption must not become reusable quota"
            );
            store.objects.2.set(Some(0));
            assert!(store.load_question_pair(&id, &mut budget).is_err());
            assert_eq!(
                store.objects.2.get(),
                Some(0),
                "zero quota must refuse before even attempting a read"
            );
        }
    }

    #[test]
    fn retained_pair_is_immutable_reopenable_and_does_not_become_a_user_source() {
        let root = tempfile::tempdir().unwrap();
        let pair = pair();
        let mut store = Store::open_write(root.path()).unwrap();
        let id = store.capture_question_pair(&pair).unwrap();
        assert_eq!(id, pair.id());
        assert_eq!(store.capture_question_pair(&pair).unwrap(), id);
        assert!(store.current().is_empty());
        assert_eq!(store.head(), None);
        assert!(!root.path().join("docs/questions.toml").exists());
        assert!(!root.path().join(".qboot/state.toml").exists());
        let cost = pair.metadata().unwrap().len() + pair.block().len();
        drop(store);
        let mut read = Store::open_read(root.path()).unwrap();
        let mut budget = cost;
        assert_eq!(read.load_question_pair(&id, &mut budget).unwrap(), pair);
        assert_eq!(budget, 0);
        assert!(matches!(
            read.capture_question_pair(&pair),
            Err(CoreError::ReadOnly)
        ));
        let mut budget = cost * 2 - 1;
        assert!(read.load_question_pair(&id, &mut budget).is_ok());
        assert!(read.load_question_pair(&id, &mut budget).is_err());
    }
    #[test]
    fn pair_object_or_block_tampering_links_and_read_budgets_fail_closed() {
        let root = tempfile::tempdir().unwrap();
        let pair = pair();
        let mut store = Store::open_write(root.path()).unwrap();
        let id = store.capture_question_pair(&pair).unwrap();
        let metadata_path = root.path().join(".qboot/knowledge/objects").join(&id);
        let block_path = root
            .path()
            .join(".qboot/knowledge/objects")
            .join(pair.block_sha256());
        let mut budget = pair.metadata().unwrap().len() + pair.block().len() - 1;
        assert!(store.load_question_pair(&id, &mut budget).is_err());
        fs::write(&metadata_path, b"{}").unwrap();
        assert!(load(&store, &id).is_err());
        fs::write(&metadata_path, pair.metadata().unwrap()).unwrap();
        fs::write(&block_path, b"changed").unwrap();
        assert!(load(&store, &id).is_err());
        fs::remove_file(&block_path).unwrap();
        std::os::unix::fs::symlink(&metadata_path, &block_path).unwrap();
        assert!(load(&store, &id).is_err());
        assert!(load(&store, "../../outside").is_err());
        fs::remove_file(&block_path).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&block_path)
                .status()
                .unwrap()
                .success()
        );
        assert!(load(&store, &id).is_err());
    }
    #[test]
    fn interrupted_immutable_publication_retries_without_promoting_or_overwriting() {
        for fault in [
            PublishFault::AfterLink,
            PublishFault::AfterSync,
            PublishFault::Cleanup,
        ] {
            let root = tempfile::tempdir().unwrap();
            let pair = pair();
            let mut store = Store::open_write(root.path()).unwrap();
            store.objects.1.set(Some(fault));
            assert!(store.capture_question_pair(&pair).is_err());
            assert!(store.current().is_empty());
            assert_eq!(store.capture_question_pair(&pair).unwrap(), pair.id());
            assert_eq!(load(&store, pair.id()).unwrap(), pair);
        }
        let root = tempfile::tempdir().unwrap();
        let pair = pair();
        let mut store = Store::open_write(root.path()).unwrap();
        let occupied = root.path().join(".qboot/knowledge/objects").join(pair.id());
        fs::write(&occupied, b"foreign original").unwrap();
        assert!(store.capture_question_pair(&pair).is_err());
        assert_eq!(fs::read(&occupied).unwrap(), b"foreign original");
        assert!(store.current().is_empty());
    }
}
