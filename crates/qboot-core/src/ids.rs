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
}
