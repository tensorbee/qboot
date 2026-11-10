//! Structural indexes only; no source, applicability or execution authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Family {
    Skill,
    Guard,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct UnitIndex {
    pub surface: usize,
    pub family: Family,
    pub item: usize,
}
pub(super) fn enumerate(
    surfaces: usize,
    skills: usize,
    guards: usize,
    caller_limit: usize,
) -> Result<Vec<UnitIndex>, String> {
    const HARD_LIMIT: usize = 4096;
    let per_surface = skills
        .checked_add(guards)
        .ok_or_else(|| "skill+guard addition overflow".to_string())?;
    let total = surfaces
        .checked_mul(per_surface)
        .ok_or_else(|| "surfaces*(skills+guards) multiplication overflow".to_string())?;
    if total > HARD_LIMIT || total > caller_limit {
        return Err(format!("population total {total} exceeds limit"));
    }
    if total == 0 {
        return Ok(Vec::new());
    }
    let mut out = Vec::with_capacity(total);
    for surface in 0..surfaces {
        for item in 0..skills {
            out.push(UnitIndex {
                surface,
                family: Family::Skill,
                item,
            });
        }
        for item in 0..guards {
            out.push(UnitIndex {
                surface,
                family: Family::Guard,
                item,
            });
        }
    }
    Ok(out)
}
