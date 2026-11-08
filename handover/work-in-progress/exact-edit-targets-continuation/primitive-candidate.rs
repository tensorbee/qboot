pub fn reconstruct(source: &str, edits: &[(&str, &str)], max_bytes: usize) -> Result<String, String> {
    let n = edits.len();
    if n < 1 || n > 32 {
        return Err(format!("edit count must be between 1 and 32, got {}", n));
    }
    let src_bytes = source.len();
    if src_bytes > max_bytes {
        return Err(format!("source byte length {} exceeds max_bytes {}", src_bytes, max_bytes));
    }

    let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(n);
    for (i, (old, repl)) in edits.iter().enumerate() {
        if old.is_empty() {
            return Err(format!("edit {} old text must be nonempty", i));
        }
        if old == *repl {
            return Err(format!("edit {} old and replacement must differ", i));
        }
        let count = source.matches(*old).count();
        if count != 1 {
            return Err(format!("edit {} old text must occur exactly once in original source, found {}", i, count));
        }
        let start = source.find(*old).ok_or_else(|| format!("edit {} old text not found", i))?;
        let end = start + old.len();
        ranges.push((start, end));
    }

    ranges.sort_by_key(|r| r.0);
    for i in 1..ranges.len() {
        if ranges[i].0 < ranges[i - 1].1 {
            return Err("edit source byte ranges intersect".to_string());
        }
    }

    let mut total = src_bytes;
    for (i, (old, repl)) in edits.iter().enumerate() {
        let delta = repl.len().saturating_sub(old.len());
        total = total.checked_add(delta).ok_or_else(|| format!("edit {} causes byte-length overflow", i))?;
    }
    if total > max_bytes {
        return Err(format!("reconstructed byte length {} exceeds max_bytes {}", total, max_bytes));
    }

    let mut out = String::with_capacity(total);
    let mut pos = 0usize;
    for (i, (old, repl)) in edits.iter().enumerate() {
        let (start, end) = ranges[i];
        out.push_str(&source[pos..start]);
        out.push_str(repl);
        pos = end;
    }
    out.push_str(&source[pos..]);
    Ok(out)
}
