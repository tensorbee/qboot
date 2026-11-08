pub fn reconstruct(source: &str, edits: &[(&str, &str)], max_bytes: usize) -> Result<String, String> {
    let n = edits.len();
    if n < 1 || n > 32 {
        return Err(format!("edit count must be between 1 and 32, got {}", n));
    }
    let src_bytes = source.len();
    if src_bytes > max_bytes {
        return Err(format!("source byte length {} exceeds max_bytes {}", src_bytes, max_bytes));
    }

    let mut ranges: Vec<(usize, usize, &str)> = Vec::with_capacity(n);
    for (i, (old, repl)) in edits.iter().enumerate() {
        if old.is_empty() {
            return Err(format!("edit {} old text must be nonempty", i));
        }
        if *old == *repl {
            return Err(format!("edit {} old and replacement must differ", i));
        }
        let count = count_overlapping(source, old);
        if count != 1 {
            return Err(format!("edit {} old text must occur exactly once in original source, found {}", i, count));
        }
        let start = source.find(*old).ok_or_else(|| format!("edit {} old text not found", i))?;
        let end = start + old.len();
        ranges.push((start, end, *repl));
    }

    ranges.sort_by_key(|r| r.0);
    for i in 1..ranges.len() {
        if ranges[i].0 < ranges[i - 1].1 {
            return Err("edit source byte ranges intersect".to_string());
        }
    }

    let mut total = src_bytes;
    for (_, _, repl) in &ranges {
        let old_len = ranges.iter().find(|r| r.2 == *repl).map(|r| r.1 - r.0).unwrap_or(0);
        total = total.checked_sub(old_len).ok_or_else(|| "byte-length underflow".to_string())?;
        total = total.checked_add(repl.len()).ok_or_else(|| "byte-length overflow".to_string())?;
    }
    if total > max_bytes {
        return Err(format!("reconstructed byte length {} exceeds max_bytes {}", total, max_bytes));
    }

    let mut out = String::with_capacity(total);
    let mut pos = 0usize;
    for (start, end, repl) in &ranges {
        out.push_str(&source[pos..*start]);
        out.push_str(repl);
        pos = *end;
    }
    out.push_str(&source[pos..]);
    Ok(out)
}

fn count_overlapping(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut count = 0;
    let mut start = 0;
    while let Some(idx) = haystack[start..].find(needle) {
        count += 1;
        start += idx + 1;
    }
    count
}
