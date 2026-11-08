//! Source-bound observation of the one project skill/guard registry pair.
//! A declaration is not applicability, review, runtime proof or plan approval.
use crate::{
    error::CoreError, execution::publication, formats::stores, fsio::confined, hash::sha256_hex,
    project::Project,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod invocation;
mod proof;
pub use proof::{GuardProofCase, GuardProofTrial, GuardTrialRuntime};
mod audit;
mod protocol;
pub use audit::{
    CaseAudit, GuardAuditView, GuardTrialAudit, InvocationAudit, RawAudit, SavedGuardAudit,
    ScanAudit, SelfTestAudit, read_guard_audit,
};
pub use invocation::{ExecutedScan, ScanInvocationFailure};
pub use protocol::{AdmittedScan, GuardVerdict, ScanManifest};

const SKILLS: &str = ".qboot/skills/registry.toml";
const GUARDS: &str = ".qboot/guards/registry.toml";
const MIB: usize = 1024 * 1024;
fn refused(message: impl Into<String>) -> CoreError {
    CoreError::Refused(format!("project assurance: {}", message.into()))
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Skills {
    version: u32,
    #[serde(default)]
    skills: Vec<Skill>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Guards {
    version: u32,
    #[serde(default)]
    guards: Vec<Guard>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub id: String,
    pub path: String,
    pub sha256: String,
    pub technology: String,
    pub traces: Vec<String>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckerFile {
    pub path: String,
    pub sha256: String,
}
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardDomain {
    Security,
    Workflow,
    Quality,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    pub id: String,
    pub purpose: String,
    pub domains: Vec<GuardDomain>,
    pub traces: Vec<String>,
    pub checker_files: Vec<CheckerFile>,
    /// A literal argv script invocation. Exactly one @subjects argument receives
    /// the engine's sealed population manifest; no shell interpolation is used.
    pub command: Vec<String>,
    pub self_test: Vec<String>,
    /// Exact paths or directory prefixes, not implicit shell globs. Each selector
    /// must have subjects. Proof populations must be disjoint from real subjects.
    pub subjects: Vec<String>,
    pub positive_inputs: Vec<String>,
    pub negative_inputs: Vec<String>,
    pub trigger_inputs: Vec<String>,
}
pub struct ObservedSkill {
    pub definition: Skill,
    pub text: String,
}
pub struct ObservedGuard {
    pub definition: Guard,
    pub subjects: BTreeMap<String, String>,
    pub positive_inputs: BTreeMap<String, String>,
    pub negative_inputs: BTreeMap<String, String>,
    pub checker_inputs: BTreeMap<String, String>,
    pub trigger_inputs: BTreeMap<String, String>,
}
/// This borrowed handle deliberately has no deserializer, approval status or
/// execution method. A plan must separately establish review and actual proof.
pub struct ObservedAssurance<'p> {
    project: &'p Project,
    skills: Vec<ObservedSkill>,
    guards: Vec<ObservedGuard>,
    missing: Vec<String>,
    versions: BTreeMap<String, String>,
}
struct Reader<'p> {
    project: &'p Project,
    left: usize,
    files: BTreeMap<String, Option<confined::Inspected>>,
    versions: BTreeMap<String, String>,
}
impl Reader<'_> {
    fn read(&mut self, path: &str, limit: usize) -> Result<Option<Vec<u8>>, CoreError> {
        confined::validate_relative_path(path)?;
        if !self.files.contains_key(path) {
            if self.left == 0 || self.files.len() >= 4096 {
                return Err(refused("registry observation exceeded its read budget"));
            }
            let file = confined::inspect(&self.project.root, path, limit.min(self.left))?;
            let token = if let Some(file) = &file {
                self.left = self.left.saturating_sub(file.bytes.len());
                publication::metadata_token(file)
            } else {
                "absent".into()
            };
            self.versions.insert(path.into(), token);
            self.files.insert(path.into(), file);
        }
        let file = self.files.get(path).and_then(Option::as_ref);
        if file.is_some_and(|f| f.bytes.len() > limit) {
            return Err(refused("a registered input exceeds its per-file limit"));
        }
        Ok(file.map(|f| f.bytes.clone()))
    }
    fn required(&mut self, path: &str, limit: usize) -> Result<Vec<u8>, CoreError> {
        self.read(path, limit)?
            .ok_or_else(|| refused(format!("registered input {path} is missing")))
    }
    fn token(&self, path: &str) -> Result<String, CoreError> {
        self.versions
            .get(path)
            .cloned()
            .ok_or_else(|| refused("an input has no original observation"))
    }
}
fn slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn trace(ids: &[String], active: &BTreeSet<String>) -> Result<(), CoreError> {
    if ids.is_empty()
        || ids.len() > 64
        || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
        || ids.iter().any(|id| !active.contains(id))
    {
        return Err(refused(
            "each registration needs unique active requirement traces",
        ));
    }
    Ok(())
}
fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, CoreError> {
    toml::from_str(std::str::from_utf8(bytes).map_err(|e| refused(e.to_string()))?)
        .map_err(|e| refused(e.to_string()))
}
fn declared_file(
    reader: &mut Reader<'_>,
    path: &str,
    hash: &str,
    limit: usize,
) -> Result<Vec<u8>, CoreError> {
    if !crate::knowledge::catalogue::valid_sha256(hash) {
        return Err(refused("a registration needs an exact SHA256"));
    }
    let bytes = reader.required(path, limit)?;
    if sha256_hex(&bytes) != hash {
        return Err(refused(format!(
            "registered input {path} differs from its declared SHA256"
        )));
    }
    Ok(bytes)
}
fn select(
    reader: &mut Reader<'_>,
    population: &BTreeSet<String>,
    selectors: &[String],
    required: bool,
) -> Result<BTreeMap<String, String>, CoreError> {
    if selectors.len() > 16 || (required && selectors.is_empty()) {
        return Err(refused(
            "a mandatory population needs bounded nonempty selectors",
        ));
    }
    let mut selected = BTreeSet::new();
    let mut unique = BTreeSet::new();
    for selector in selectors {
        let path = selector.strip_suffix('/').unwrap_or(selector);
        confined::validate_relative_path(path)?;
        if selector.chars().any(|c| matches!(c, '*' | '?' | '[' | ']'))
            || !unique.insert(selector.to_lowercase())
        {
            return Err(refused(
                "selectors must be distinct literal paths or directory prefixes",
            ));
        }
        let matched: Vec<_> = population
            .iter()
            .filter(|p| *p == selector || (selector.ends_with('/') && p.starts_with(selector)))
            .cloned()
            .collect();
        if matched.is_empty() {
            return Err(refused(format!(
                "mandatory selector {selector} has zero subjects"
            )));
        }
        selected.extend(matched);
    }
    if selected.len() > 512 {
        return Err(refused("the guard population exceeds its file limit"));
    }
    selected
        .into_iter()
        .map(|path| {
            reader.required(&path, 32 * MIB)?;
            Ok((path.clone(), reader.token(&path)?))
        })
        .collect()
}
fn script_entry(
    args: &[String],
    manifest: bool,
    bound: &BTreeSet<String>,
    reader: &Reader<'_>,
) -> Result<(), CoreError> {
    if args.is_empty()
        || args.len() > 24
        || args
            .iter()
            .any(|a| a.is_empty() || a.len() > 2048 || a.contains(['\0', '\n', '\r']))
        || args.iter().map(String::len).sum::<usize>() > 8192
        || args.iter().filter(|a| a.as_str() == "@subjects").count() != usize::from(manifest)
    {
        return Err(refused(
            "a guard invocation needs bounded literal argv and exactly its required population manifest",
        ));
    }
    let (entry, direct) = match args[0].as_str() {
        "python3" | "python" | "sh" | "bash" | "node" => (
            args.get(1)
                .ok_or_else(|| refused("a script entry point is missing"))?,
            false,
        ),
        path if path.starts_with("scripts/") => (&args[0], true),
        _ => {
            return Err(refused(
                "the guard interpreter cannot be classified; use a registered scripts/ entry point",
            ));
        }
    };
    if !bound.contains(entry) {
        return Err(refused(
            "a command entry point is not an exact registered checker input",
        ));
    }
    let file = reader
        .files
        .get(entry)
        .and_then(Option::as_ref)
        .ok_or_else(|| refused("the checker entry point disappeared"))?;
    std::str::from_utf8(&file.bytes)
        .map_err(|_| refused("checker entry points must contain inspectable source text"))?;
    if direct && file.mode & 0o111 == 0 {
        return Err(refused("a directly invoked checker is not executable"));
    }
    if !direct {
        let supported = match args[0].as_str() {
            "python" | "python3" => entry.ends_with(".py"),
            "sh" | "bash" => entry.ends_with(".sh"),
            "node" => [".js", ".mjs", ".cjs"].iter().any(|s| entry.ends_with(s)),
            _ => false,
        };
        if !supported {
            return Err(refused("the declared script language cannot be classified"));
        }
    }
    Ok(())
}
impl<'p> ObservedAssurance<'p> {
    pub fn inspect(project: &'p Project) -> Result<Self, CoreError> {
        let mut reader = Reader {
            project,
            left: 64 * MIB,
            files: BTreeMap::new(),
            versions: BTreeMap::new(),
        };
        let requirements = reader.required(crate::hash::REQUIREMENTS, MIB)?;
        let requirements: stores::Requirements = stores::parse(
            crate::hash::REQUIREMENTS,
            std::str::from_utf8(&requirements).map_err(|e| refused(e.to_string()))?,
        )?;
        if requirements != project.requirements {
            return Err(refused(
                "loaded requirement traces differ from their original bytes",
            ));
        }
        let active = requirements
            .items
            .iter()
            .filter(|r| r.status == "active")
            .map(|r| r.id.clone())
            .collect();
        let code = confined::inventory::files(&project.root)?;
        let artifacts = confined::artifact_files(&project.root)?;
        reader.versions.insert(
            confined::inventory::KEY.into(),
            confined::inventory::token(&code)?,
        );
        reader.versions.insert(
            "@files".into(),
            crate::context::observation::population(&artifacts, None),
        );
        let population = code
            .keys()
            .cloned()
            .chain(artifacts)
            .collect::<BTreeSet<_>>();
        let mut missing = Vec::new();
        let mut skills = Vec::new();
        let mut guards = Vec::new();
        if let Some(bytes) = reader.read(SKILLS, 64 * 1024)? {
            let data: Skills = parse(&bytes)?;
            if data.version != 1 || data.skills.len() > 64 {
                return Err(refused("unsupported skill registry version or population"));
            }
            let mut ids = BTreeSet::new();
            let mut paths = BTreeSet::new();
            for skill in data.skills {
                if !slug(&skill.id)
                    || !slug(&skill.technology)
                    || !ids.insert(skill.id.clone())
                    || !paths.insert(skill.path.to_lowercase())
                    || !skill.path.starts_with(".qboot/skills/")
                    || !skill.path.ends_with(".md")
                {
                    return Err(refused(
                        "skill registrations need unique IDs, technology tags and canonical skill document paths",
                    ));
                }
                trace(&skill.traces, &active)?;
                let bytes = declared_file(&mut reader, &skill.path, &skill.sha256, 16 * 1024)?;
                let text = String::from_utf8(bytes)
                    .map_err(|_| refused("a skill document is not UTF-8"))?;
                if text.trim().is_empty() {
                    return Err(refused("a registered skill is empty"));
                }
                skills.push(ObservedSkill {
                    definition: skill,
                    text,
                });
            }
        } else {
            missing.push(SKILLS.into());
        }
        if let Some(bytes) = reader.read(GUARDS, 64 * 1024)? {
            let data: Guards = parse(&bytes)?;
            if data.version != 1 || data.guards.len() > 128 {
                return Err(refused("unsupported guard registry version or population"));
            }
            let mut ids = BTreeSet::new();
            for guard in data.guards {
                if !slug(&guard.id)
                    || !ids.insert(guard.id.clone())
                    || guard.purpose.trim().is_empty()
                    || guard.purpose.len() > 300
                    || guard.domains.is_empty()
                    || guard.domains.iter().collect::<BTreeSet<_>>().len() != guard.domains.len()
                    || guard.checker_files.is_empty()
                    || guard.checker_files.len() > 8
                {
                    return Err(refused(
                        "a guard needs a unique ID, purpose, domains and bounded checker population",
                    ));
                }
                trace(&guard.traces, &active)?;
                let mut bound = BTreeSet::new();
                let mut aliases = BTreeSet::new();
                let mut checker_inputs = BTreeMap::new();
                for checker in &guard.checker_files {
                    if !checker.path.starts_with("scripts/")
                        || !bound.insert(checker.path.clone())
                        || !aliases.insert(checker.path.to_lowercase())
                    {
                        return Err(refused(
                            "checker files must be distinct ordinary scripts/ inputs",
                        ));
                    }
                    declared_file(&mut reader, &checker.path, &checker.sha256, MIB)?;
                    checker_inputs.insert(checker.path.clone(), reader.token(&checker.path)?);
                }
                script_entry(&guard.command, true, &bound, &reader)?;
                script_entry(&guard.self_test, false, &bound, &reader)?;
                let subjects = select(&mut reader, &population, &guard.subjects, true)?;
                let positive_inputs =
                    select(&mut reader, &population, &guard.positive_inputs, true)?;
                let negative_inputs =
                    select(&mut reader, &population, &guard.negative_inputs, true)?;
                if positive_inputs
                    .keys()
                    .any(|p| negative_inputs.contains_key(p) || subjects.contains_key(p))
                    || negative_inputs.keys().any(|p| subjects.contains_key(p))
                {
                    return Err(refused(
                        "real, positive and negative guard populations must be distinct",
                    ));
                }
                let trigger_inputs =
                    select(&mut reader, &population, &guard.trigger_inputs, false)?;
                guards.push(ObservedGuard {
                    definition: guard,
                    subjects,
                    positive_inputs,
                    negative_inputs,
                    checker_inputs,
                    trigger_inputs,
                });
            }
        } else {
            missing.push(GUARDS.into());
        }
        let result = Self {
            project,
            skills,
            guards,
            missing,
            versions: reader.versions,
        };
        result.require_current()?;
        Ok(result)
    }
    pub fn missing_registries(&self) -> &[String] {
        &self.missing
    }
    pub fn skills(&self) -> &[ObservedSkill] {
        &self.skills
    }
    pub fn guards(&self) -> &[ObservedGuard] {
        &self.guards
    }
    pub fn versions(&self) -> &BTreeMap<String, String> {
        &self.versions
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        publication::require_metadata(&self.project.root, &self.versions)
    }
}
