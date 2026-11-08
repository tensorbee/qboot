//! Framework implementation after the bounded Qwen development trial failed.
//! This source is not claimed as Qwen-only output or an accepted model helper.
pub(super) fn reconstruct(
    source: &str,
    edits: &[(&str, &str)],
    max_bytes: usize,
) -> Result<String, String> {
    if edits.is_empty() || edits.len() > 32 || source.len() > max_bytes {
        return Err("source bytes or edit population exceed their limits".into());
    }
    let mut ranges = Vec::with_capacity(edits.len());
    let mut removed = 0usize;
    let mut inserted = 0usize;
    for &(old, new) in edits {
        if old.is_empty() || old == new {
            return Err("old text must be nonempty and differ from its replacement".into());
        }
        let start = source
            .find(old)
            .ok_or("old text is absent from the original source")?;
        let first = old.chars().next().ok_or("old text is empty")?.len_utf8();
        let next = start.checked_add(first).ok_or("source offset overflow")?;
        if source[next..].contains(old) {
            return Err("old text is ambiguous, including overlapping occurrences".into());
        }
        let end = start
            .checked_add(old.len())
            .ok_or("source range overflow")?;
        removed = removed
            .checked_add(old.len())
            .ok_or("removed byte count overflow")?;
        inserted = inserted
            .checked_add(new.len())
            .ok_or("inserted byte count overflow")?;
        ranges.push((start, end, new));
    }
    ranges.sort_by_key(|r| r.0);
    if ranges.windows(2).any(|p| p[0].1 > p[1].0) {
        return Err("edit ranges overlap in the original source".into());
    }
    let size = source
        .len()
        .checked_sub(removed)
        .and_then(|n| n.checked_add(inserted))
        .ok_or("result byte count overflow")?;
    if size > max_bytes {
        return Err("result exceeds its byte limit".into());
    }
    let mut result = String::new();
    result
        .try_reserve_exact(size)
        .map_err(|_| "cannot allocate the bounded edit result")?;
    let mut at = 0;
    for (start, end, new) in ranges {
        result.push_str(&source[at..start]);
        result.push_str(new);
        at = end;
    }
    result.push_str(&source[at..]);
    Ok(result)
}
