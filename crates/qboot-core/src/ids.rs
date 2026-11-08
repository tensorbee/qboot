//! ID allocation (spec/03 §4): the next free number per prefix, never reused.
//! `.qboot/ids.toml` keeps the high-water mark per prefix.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;
use crate::formats::trace::is_id;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Ids {
    /// `"R-VIS" = 12` means R-VIS-012 is the highest ever allocated.
    #[serde(default)]
    pub high_water: BTreeMap<String, u32>,
}

/// `R-VIS-012` → (`R-VIS`, 12); `ADR-0002` → (`ADR`, 2).
fn split(id: &str) -> Option<(&str, u32)> {
    if !is_id(id) {
        return None;
    }
    let (prefix, n) = id.rsplit_once('-')?;
    n.parse().ok().map(|n| (prefix, n))
}

impl Ids {
    fn limit(prefix: &str) -> u32 {
        if prefix == "ADR" { 9999 } else { 999 }
    }

    fn exhausted(prefix: &str) -> ParseError {
        let label = if prefix.starts_with("Q-") {
            "Question"
        } else if prefix.starts_with("R-") {
            "Requirement"
        } else if prefix.starts_with("A-") {
            "Assumption"
        } else {
            match prefix {
                "TASK" => "Task",
                "STORY" => "Story",
                "E" => "Epic",
                "ADR" => "Decision record",
                _ => "Project",
            }
        };
        ParseError::new(
            "ids.capacity",
            crate::project::IDS,
            1,
            format!(
                "{label} IDs are exhausted or outside the supported range for {prefix}. No IDs were allocated."
            ),
        )
    }

    /// Imported control data must be valid before any infallible renderer uses
    /// it. Reaching the last supported ID is valid; incrementing past it is not.
    pub fn check_ranges(&self) -> Result<(), ParseError> {
        for (prefix, mark) in &self.high_water {
            if *mark > Self::limit(prefix) {
                return Err(Self::exhausted(prefix));
            }
        }
        Ok(())
    }

    /// Admit the whole allocation without incrementing, overflowing or changing
    /// the specified ID width. A zero-allocation operation needs no headroom.
    pub fn check_capacity(&self, prefix: &str, count: usize) -> Result<(), ParseError> {
        if count == 0 {
            return Ok(());
        }
        let mark = self.high_water.get(prefix).copied().unwrap_or(0);
        let available = Self::limit(prefix).checked_sub(mark);
        if available.is_none_or(|n| count > n as usize) {
            return Err(Self::exhausted(prefix));
        }
        Ok(())
    }

    pub fn parse(path: &str, text: &str) -> Result<Ids, ParseError> {
        toml::from_str(text).map_err(|e| ParseError::from_toml(path, text, &e))
    }

    pub fn write(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Raise marks to cover IDs that exist in files, so a lost or stale
    /// `ids.toml` can never cause reuse.
    pub fn observe<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        for id in ids {
            if let Some((prefix, n)) = split(id) {
                let mark = self.high_water.entry(prefix.to_string()).or_insert(0);
                *mark = (*mark).max(n);
            }
        }
    }

    /// Allocate the next ID for `prefix` (`R-VIS`, `ADR`, `STORY`, …).
    pub fn next(&mut self, prefix: &str) -> String {
        let mark = self.high_water.entry(prefix.to_string()).or_insert(0);
        *mark += 1;
        let width = if prefix == "ADR" { 4 } else { 3 };
        format!("{prefix}-{:0width$}", *mark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocates_padded_and_never_reuses() {
        let mut ids = Ids::default();
        assert_eq!(ids.next("R-VIS"), "R-VIS-001");
        assert_eq!(ids.next("R-VIS"), "R-VIS-002");
        assert_eq!(ids.next("ADR"), "ADR-0001");
        // R-VIS-007 exists in a file although ids.toml says 2.
        ids.observe(["R-VIS-007", "STORY-012", "not-an-id"]);
        assert_eq!(ids.next("R-VIS"), "R-VIS-008");
        assert_eq!(ids.next("STORY"), "STORY-013");
        // Deleting an item does not lower the mark.
        ids.observe(["R-VIS-001"]);
        assert_eq!(ids.next("R-VIS"), "R-VIS-009");
        let text = ids.write();
        assert_eq!(Ids::parse("ids.toml", &text).expect("parse"), ids);
        assert!(text.contains("R-VIS = 9"), "{text}");
    }

    #[test]
    fn whole_batches_respect_fixed_width_without_mutating_or_reusing_ids() {
        for prefix in ["Q-VIS", "R-STY", "A-ARC", "TASK", "STORY", "E", "ADR"] {
            let limit = if prefix == "ADR" { 9999 } else { 999 };
            let mut ids = Ids::default();
            ids.high_water.insert(prefix.into(), limit - 1);
            let original = ids.clone();
            assert!(ids.check_ranges().is_ok());
            assert!(ids.check_capacity(prefix, 1).is_ok());
            assert!(ids.check_capacity(prefix, 2).is_err());
            assert!(ids.check_capacity(prefix, usize::MAX).is_err());
            assert_eq!(ids, original, "admission cannot spend an ID");
            let final_id = ids.next(prefix);
            assert_eq!(final_id, format!("{prefix}-{limit}"));
            assert!(ids.check_ranges().is_ok());
            assert!(ids.check_capacity(prefix, 0).is_ok());
            assert!(ids.check_capacity(prefix, 1).is_err());
            ids.observe([format!("{prefix}-001").as_str()]);
            assert!(
                ids.check_capacity(prefix, 1).is_err(),
                "old rows cannot lower the mark"
            );
            ids.high_water.insert(prefix.into(), u32::MAX);
            let imported = ids.clone();
            assert!(ids.check_ranges().is_err());
            assert!(ids.check_capacity(prefix, 1).is_err());
            assert_eq!(
                ids, imported,
                "invalid imports must remain available for diagnosis"
            );
        }
    }
}
