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
    let _ = (surfaces, skills, guards, caller_limit);
    Err("The applicability population is not implemented.".into())
}
