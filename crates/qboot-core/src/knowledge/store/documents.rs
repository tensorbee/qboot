//! Bounded document history rooted at a committed capture prefix. Retaining
//! a newer receipt does not make that receipt part of the observed inventory.
use super::*;

pub struct DocumentReceiptPage {
    pub rows: Vec<(String, Receipt)>,
    pub next: Option<String>,
}

impl Store {
    /// Return a bounded page of latest observed or retained document versions.
    /// The supplied inventory must be the durable committed presence view.
    pub fn document_page(
        &self,
        inventory: &Inventory,
        after: Option<&str>,
        limit: usize,
    ) -> Result<DocumentReceiptPage, CoreError> {
        if !(1..=100).contains(&limit)
            || after.is_some_and(|p| !InputOrigin::Document { path: p.into() }.valid())
        {
            return Err(error("invalid document page cursor or size"));
        }
        if self.tracked_inventory()? != *inventory {
            return Err(error(
                "document inventory changed before reading its sources",
            ));
        }
        let prefix = self.document_prefix(inventory.capture_head.as_deref())?;
        let mut latest = BTreeMap::new();
        for receipt in prefix {
            if let InputOrigin::Document { path } = &receipt.body.origin {
                latest.insert(path.clone(), receipt);
            }
        }
        for (path, entry) in &inventory.documents {
            let receipt = prefix
                .iter()
                .find(|r| {
                    r.id == entry.receipt
                        && r.body.origin == (InputOrigin::Document { path: path.clone() })
                })
                .ok_or_else(|| error("observed document receipt is outside its capture prefix"))?;
            latest.insert(path.clone(), receipt);
        }
        let mut selected = latest
            .into_iter()
            .filter(|(path, _)| after.is_none_or(|a| path.as_str() > a));
        let page: Vec<_> = selected
            .by_ref()
            .take(limit)
            .map(|(p, r)| (p, r.clone()))
            .collect();
        for (_, receipt) in &page {
            self.check_receipt(receipt)?;
        }
        let next = selected
            .next()
            .and_then(|_| page.last().map(|(p, _)| p.clone()));
        Ok(DocumentReceiptPage { rows: page, next })
    }
    fn document_prefix(&self, capture_head: Option<&str>) -> Result<&[Receipt], CoreError> {
        self.require_capture_prefix()?;
        let Some(head) = capture_head else {
            return Ok(&[]);
        };
        if !digest(head) {
            return Err(error("invalid document capture head"));
        }
        let index = self
            .history
            .iter()
            .position(|r| r.id == head)
            .ok_or_else(|| error("document capture prefix is missing"))?;
        Ok(&self.history[..=index])
    }
    /// Paths with retained document evidence in this prefix, including removals.
    pub fn document_paths(
        &self,
        capture_head: Option<&str>,
    ) -> Result<BTreeSet<String>, CoreError> {
        Ok(self
            .document_prefix(capture_head)?
            .iter()
            .filter_map(|r| match &r.body.origin {
                InputOrigin::Document { path } => Some(path.clone()),
                _ => None,
            })
            .collect())
    }
    pub fn document_receipt(
        &self,
        path: &str,
        id: &str,
        capture_head: Option<&str>,
    ) -> Result<Receipt, CoreError> {
        let origin = InputOrigin::Document { path: path.into() };
        if !origin.valid() || !digest(id) {
            return Err(error("invalid document selection"));
        }
        let receipt = self
            .document_prefix(capture_head)?
            .iter()
            .find(|r| r.id == id && r.body.origin == origin)
            .ok_or_else(|| error("document version is outside the committed capture prefix"))?;
        self.check_receipt(receipt)?;
        Ok(receipt.clone())
    }
    /// Newest first, with an exclusive sequence cursor and an explicit page cap.
    pub fn document_history(
        &self,
        path: &str,
        capture_head: Option<&str>,
        before: Option<u64>,
        limit: usize,
    ) -> Result<(Vec<Receipt>, Option<u64>), CoreError> {
        let origin = InputOrigin::Document { path: path.into() };
        if !origin.valid() || !(1..=100).contains(&limit) {
            return Err(error("invalid document history path or page size"));
        }
        let mut matches = self
            .document_prefix(capture_head)?
            .iter()
            .rev()
            .filter(|r| r.body.origin == origin && before.is_none_or(|n| r.body.sequence < n));
        let receipts: Vec<_> = matches.by_ref().take(limit).cloned().collect();
        for receipt in &receipts {
            self.check_receipt(receipt)?;
        }
        let next = matches
            .next()
            .and_then(|_| receipts.last().map(|r| r.body.sequence));
        Ok((receipts, next))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn text(path: &str, value: &str) -> TextSource {
        TextSource::capture(
            InputOrigin::Document { path: path.into() },
            value,
            "2026-11-06T12:00:00Z",
        )
        .unwrap()
    }
    #[test]
    fn history_is_paged_and_confined_to_the_selected_origin_and_capture_prefix() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open_write(root.path()).unwrap();
        let a = store.capture_text(&text("docs/a.txt", "first")).unwrap();
        let b = store.capture_text(&text("docs/a.txt", "second")).unwrap();
        let other = store.capture_text(&text("docs/b.txt", "other")).unwrap();
        let tail = store
            .capture_text(&text("docs/a.txt", "unpublished tail"))
            .unwrap();
        let prefix = Some(other.id.as_str());
        let (page, next) = store
            .document_history("docs/a.txt", prefix, None, 1)
            .unwrap();
        assert_eq!(page, std::slice::from_ref(&b));
        assert_eq!(next, Some(b.body.sequence));
        assert_eq!(
            store
                .document_history("docs/a.txt", prefix, next, 1)
                .unwrap(),
            (vec![a.clone()], None)
        );
        assert_eq!(
            store.document_receipt("docs/a.txt", &a.id, prefix).unwrap(),
            a
        );
        assert!(
            store
                .document_receipt("docs/a.txt", &other.id, prefix)
                .is_err()
        );
        assert!(
            store
                .document_receipt("docs/a.txt", &tail.id, prefix)
                .is_err()
        );
        assert!(store.document_receipt("docs/a.txt", &b.id, None).is_err());
        assert!(store.document_paths(None).unwrap().is_empty());
        assert_eq!(
            store.document_paths(prefix).unwrap(),
            BTreeSet::from(["docs/a.txt".into(), "docs/b.txt".into()])
        );
        for limit in [0, 101, usize::MAX] {
            assert!(
                store
                    .document_history("docs/a.txt", prefix, None, limit)
                    .is_err()
            );
        }
        assert!(
            store
                .document_history("docs/../a.txt", prefix, None, 1)
                .is_err()
        );
        assert!(store.document_paths(Some(&"f".repeat(64))).is_err());
        drop(store);
        let read = Store::open_read(root.path()).unwrap();
        assert_eq!(
            read.document_history("docs/a.txt", prefix, None, 2)
                .unwrap(),
            (vec![b, a], None)
        );
    }
}
