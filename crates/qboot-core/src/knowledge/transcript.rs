//! SRT/VTT provenance anchors. Retain every original line, including headers,
//! comments and cue settings; only spoken-text lines gain timestamp anchors.

use super::{TextUnit, UnitAnchor};
use crate::error::ParseError;

pub(super) const SRT_EXTRACTOR: &str = "qboot-srt-lines-v1";
pub(super) const VTT_EXTRACTOR: &str = "qboot-vtt-lines-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Srt,
    Vtt,
}

fn time(value: &str, separator: char, short: bool) -> Option<u64> {
    let (clock, millis) = value.split_once(separator)?;
    if millis.len() != 3 || !millis.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let parts: Vec<_> = clock.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [minutes, seconds] if short => ("00", *minutes, *seconds),
        [hours, minutes, seconds] => (*hours, *minutes, *seconds),
        _ => return None,
    };
    if hours.len() < 2
        || minutes.len() != 2
        || seconds.len() != 2
        || ![hours, minutes, seconds]
            .iter()
            .all(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let h: u64 = hours.parse().ok()?;
    let m: u64 = minutes.parse().ok()?;
    let s: u64 = seconds.parse().ok()?;
    if m > 59 || s > 59 {
        return None;
    }
    h.checked_mul(60)?
        .checked_add(m)?
        .checked_mul(60)?
        .checked_add(s)?
        .checked_mul(1000)?
        .checked_add(millis.parse().ok()?)
}

pub(super) fn attach_anchors(
    path: &str,
    text: &str,
    format: Format,
    units: &mut [TextUnit],
) -> Result<(), ParseError> {
    let lines: Vec<_> = text.lines().collect();
    let problem = |line: usize, message| {
        ParseError::new(
            "knowledge.transcript.invalid",
            path,
            u32::try_from(line + 1).unwrap_or(u32::MAX),
            message,
        )
    };
    let mut from = 0;
    if format == Format::Vtt {
        let first = lines
            .first()
            .copied()
            .unwrap_or_default()
            .trim_start_matches('\u{feff}');
        if first != "WEBVTT" && !first.starts_with("WEBVTT ") && !first.starts_with("WEBVTT\t") {
            return Err(problem(0, "a VTT transcript must start with WEBVTT"));
        }
        while from < lines.len() && !lines[from].trim().is_empty() {
            from += 1;
        }
    }
    let mut cues = 0;
    while from < lines.len() {
        if lines[from].trim().is_empty() {
            from += 1;
            continue;
        }
        let begin = from;
        while from < lines.len() && !lines[from].trim().is_empty() {
            from += 1;
        }
        let end = from;
        let first = lines[begin].trim_start_matches('\u{feff}');
        if format == Format::Vtt
            && (matches!(first, "NOTE" | "STYLE" | "REGION")
                || first.starts_with("NOTE ")
                || first.starts_with("NOTE\t"))
        {
            continue;
        }
        let timing = if first.contains("-->") {
            begin
        } else {
            begin + 1
        };
        if timing >= end {
            return Err(problem(begin, "a transcript cue has no timing line"));
        }
        if format == Format::Srt && timing != begin && !first.bytes().all(|b| b.is_ascii_digit()) {
            return Err(problem(begin, "an SRT cue identifier must be numeric"));
        }
        let Some((start, stop)) = lines[timing].split_once("-->") else {
            return Err(problem(timing, "a cue timing line needs -->"));
        };
        let separator = if format == Format::Srt { ',' } else { '.' };
        let Some(start_ms) = time(start.trim(), separator, format == Format::Vtt) else {
            return Err(problem(timing, "invalid cue start timestamp"));
        };
        let stop = stop.split_whitespace().next().unwrap_or_default();
        let Some(end_ms) = time(stop, separator, format == Format::Vtt) else {
            return Err(problem(timing, "invalid cue end timestamp"));
        };
        if end_ms <= start_ms {
            return Err(problem(timing, "cue end must follow cue start"));
        }
        if timing + 1 >= end {
            return Err(problem(timing, "a transcript cue needs text"));
        }
        for unit in &mut units[timing + 1..end] {
            unit.anchor = UnitAnchor::Timestamp {
                start_ms,
                end_ms,
                line: unit.line,
            };
        }
        cues += 1;
    }
    if cues == 0 {
        return Err(problem(0, "transcript has no usable timed cues"));
    }
    Ok(())
}
