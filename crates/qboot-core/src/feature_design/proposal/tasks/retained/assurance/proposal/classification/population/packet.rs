//! Byte-bounded metadata projection; original normative values are never cloned here.
use super::*;
use indexes::{Family, UnitIndex};
use serde::{
    Serializer,
    ser::{Error as _, SerializeSeq},
};
use std::collections::HashSet;

#[derive(Serialize)]
struct Witness {
    pointer: String,
    value_sha256: String,
}
fn witness(pointer: String, value: &Value) -> Witness {
    Witness {
        pointer,
        value_sha256: review::artifact_hash(value),
    }
}
#[derive(Serialize)]
struct Surface<'a> {
    task_key: &'a str,
    path: &'a str,
    source: Witness,
    task: Witness,
    classification: Witness,
    domains: &'a [Value],
}
#[derive(Serialize)]
struct Entry<'a> {
    id: &'a str,
    source: Witness,
}
#[derive(Serialize)]
struct Version<'a> {
    path: &'a str,
    sha256: &'a str,
}
#[derive(Serialize)]
struct Inventory<'a> {
    skills: &'a [Entry<'a>],
    guards: &'a [Entry<'a>],
}
#[derive(Serialize)]
struct Row<'a> {
    task_key: &'a str,
    path: &'a str,
    kind: &'static str,
    id: &'a str,
    task: &'a Witness,
    classification: &'a Witness,
    registry: &'a Witness,
    status: &'static str,
}
struct Units<'a> {
    indices: &'a [UnitIndex],
    surfaces: &'a [Surface<'a>],
    skills: &'a [Entry<'a>],
    guards: &'a [Entry<'a>],
}
impl Serialize for Units<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.indices.len()))?;
        for index in self.indices {
            let surface = self
                .surfaces
                .get(index.surface)
                .ok_or_else(|| S::Error::custom("population surface index differs"))?;
            let (kind, entries) = match index.family {
                Family::Skill => ("skill", self.skills),
                Family::Guard => ("guard", self.guards),
            };
            let entry = entries
                .get(index.item)
                .ok_or_else(|| S::Error::custom("population registry index differs"))?;
            seq.serialize_element(&Row {
                task_key: surface.task_key,
                path: surface.path,
                kind,
                id: entry.id,
                task: &surface.task,
                classification: &surface.classification,
                registry: &entry.source,
                status: "unreviewed",
            })?;
        }
        seq.end()
    }
}
#[derive(Serialize)]
struct Packet<'a> {
    protocol: &'static str,
    authority: &'static str,
    source: Version<'a>,
    surfaces: &'a [Surface<'a>],
    inventories: Inventory<'a>,
    units: Units<'a>,
    unresolved_questions: &'a [Witness],
    missing_registries: &'a Value,
    blockers: &'a [String],
    unit_limit: u32,
    scope: &'static str,
}
fn surface_binding<'a>(
    inputs: &'a Value,
    candidate: &'a Value,
    n: usize,
    planned: &'a Value,
) -> Result<Surface<'a>, CoreError> {
    let key = text(planned, "task_key");
    let path = text(planned, "path");
    let (task_index, task) = array(&inputs["tasks"], "tasks")
        .iter()
        .enumerate()
        .find(|(_, task)| text(task, "key") == key)
        .ok_or_else(|| fail("the full original population task is missing"))?;
    let mut matching = array(candidate, "surfaces")
        .iter()
        .enumerate()
        .filter(|(_, row)| text(row, "task_key") == key && text(row, "path") == path);
    let (classification_index, row) = matching
        .next()
        .ok_or_else(|| fail("the original planned surface lacks a classification"))?;
    if matching.next().is_some() {
        return Err(fail(
            "the original planned surface has repeated classifications",
        ));
    }
    Ok(Surface {
        task_key: key,
        path,
        source: witness(format!("/inputs/planned_surfaces/{n}"), planned),
        task: witness(format!("/inputs/tasks/tasks/{task_index}"), task),
        classification: witness(format!("/candidate/surfaces/{classification_index}"), row),
        domains: array(row, "domains"),
    })
}
fn entries<'a>(inputs: &'a Value, family: &str) -> Result<Vec<Entry<'a>>, CoreError> {
    let mut seen = HashSet::new();
    array(inputs, family)
        .iter()
        .enumerate()
        .map(|(n, entry)| {
            let id = text(&entry["definition"], "id");
            if id.is_empty() || !seen.insert(id) {
                return Err(fail(
                    "observed population registry identities are missing or repeated",
                ));
            }
            Ok(Entry {
                id,
                source: witness(format!("/inputs/{family}/{n}"), entry),
            })
        })
        .collect()
}
pub(super) fn materialize(
    parent: &RetainedClassifications<'_, '_, '_, '_, '_, '_>,
    indices: &[UnitIndex],
    limit: u32,
) -> Result<Value, CoreError> {
    let proposal = parent.proposal();
    let inputs = &proposal.inputs;
    let candidate = proposal
        .candidate
        .as_ref()
        .ok_or_else(|| fail("the population classification is missing"))?;
    let planned = array(inputs, "planned_surfaces");
    let skills = array(inputs, "skills");
    let guards = array(inputs, "guards");
    let expected = skills
        .len()
        .checked_add(guards.len())
        .and_then(|n| n.checked_mul(planned.len()))
        .ok_or_else(|| fail("the complete population count overflows"))?;
    let mut seen = HashSet::new();
    if indices.len() != expected
        || indices.iter().any(|i| {
            i.surface >= planned.len()
                || i.item
                    >= match i.family {
                        Family::Skill => skills.len(),
                        Family::Guard => guards.len(),
                    }
                || !seen.insert(*i)
        })
    {
        return Err(fail(
            "the complete original applicability population differs",
        ));
    }
    let surfaces = planned
        .iter()
        .enumerate()
        .map(|(n, p)| surface_binding(inputs, candidate, n, p))
        .collect::<Result<Vec<_>, _>>()?;
    let skills = entries(inputs, "skills")?;
    let guards = entries(inputs, "guards")?;
    let questions: Vec<_> = array(candidate, "questions")
        .iter()
        .enumerate()
        .map(|(n, q)| witness(format!("/candidate/questions/{n}"), q))
        .collect();
    surface::bounded_bytes(&Packet {
        protocol: "qboot-applicability-population-v1",
        authority: "inspection_only",
        source: Version {
            path: parent.path(),
            sha256: parent.hash(),
        },
        surfaces: &surfaces,
        inventories: Inventory {
            skills: &skills,
            guards: &guards,
        },
        units: Units {
            indices,
            surfaces: &surfaces,
            skills: &skills,
            guards: &guards,
        },
        unresolved_questions: &questions,
        missing_registries: &inputs["missing_registries"],
        blockers: &proposal.blockers,
        unit_limit: limit,
        scope: "Engine-derived metadata only; resolve pointers against the exact retained source record. This is not a model context. All original normative data remains source-bound. No applicability, coverage, fixture meaning, proof, promotion, plan approval or execution is established. Questions remain unanswered. An empty inventory grants no exemption.",
    })
}
