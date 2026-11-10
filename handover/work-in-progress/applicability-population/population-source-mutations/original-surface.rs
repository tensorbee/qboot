//! Complete single-surface inputs, bound to a retained classification capability.
use super::*;
use std::io::{self, Write};
mod guard;
pub use guard::{
    GuardApplicabilityInputs, GuardApplicabilityProposal, GuardFocusInputs,
    RetainedGuardApplicability,
};
mod skill;
pub use skill::{RetainedSkillApplicability, SkillApplicabilityInputs, SkillApplicabilityProposal};

const MAX_BYTES: usize = 256 * 1024;

struct Counter(usize);
impl Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_add(bytes.len())
            .filter(|n| *n <= MAX_BYTES)
            .ok_or_else(|| io::Error::other("surface inputs exceed 256 KiB"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Serialize)]
struct Classification<'a> {
    path: &'a str,
    sha256: &'a str,
    candidate: &'a Value,
}
#[derive(Serialize)]
struct Obligations<'a> {
    task_key: &'a str,
    pointer: String,
    value_sha256: String,
}
#[derive(Serialize)]
struct Packet<'a> {
    protocol: &'static str,
    authority: &'static str,
    inputs: &'a Value,
    classification: Classification<'a>,
    focus: &'a Value,
    task_obligations: Obligations<'a>,
    scope: &'static str,
}

/// Not cloneable/serializable: the body is data and grants no selection authority.
pub struct SurfaceAssuranceInputs<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>
{
    parent:
        &'classified RetainedClassifications<'inputs, 'tasks, 'design, 'packet, 'story, 'project>,
    body: Value,
    tokens: u32,
}

impl<'inputs, 'tasks, 'design, 'packet, 'story, 'project>
    RetainedClassifications<'inputs, 'tasks, 'design, 'packet, 'story, 'project>
{
    pub fn surface_inputs<'classified>(
        &'classified self,
        task_key: &str,
        path: &str,
        token_budget: u32,
    ) -> Result<
        SurfaceAssuranceInputs<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>,
        CoreError,
    > {
        self.require_current()?;
        let proposal = self.proposal();
        let candidate = proposal
            .candidate
            .as_ref()
            .ok_or_else(|| fail("retained classifications have no candidate"))?;
        let mut matching = array(candidate, "surfaces")
            .iter()
            .filter(|row| text(row, "task_key") == task_key && text(row, "path") == path);
        let focus = matching
            .next()
            .ok_or_else(|| fail("select one exact retained task/path pair"))?;
        if matching.next().is_some() {
            return Err(fail("the retained focus is repeated"));
        }
        let (task_index, task) = array(&proposal.model_inputs["tasks"], "tasks")
            .iter()
            .enumerate()
            .find(|(_, task)| text(task, "key") == task_key)
            .ok_or_else(|| fail("the parent task is absent"))?;
        let borrowed = Packet {
            protocol: "qboot-assurance-surface-inputs-v1",
            authority: "proposal_inputs_only",
            inputs: &proposal.model_inputs,
            classification: Classification {
                path: self.path(),
                sha256: self.hash(),
                candidate,
            },
            focus,
            task_obligations: Obligations {
                task_key: text(task, "key"),
                pointer: format!("/inputs/tasks/tasks/{task_index}"),
                value_sha256: review::artifact_hash(task),
            },
            scope: "Follow task_obligations.pointer to the complete unchanged parent task, including its contract, paths, limits, behaviour and tests; value_sha256 binds that whole value. Proposed surface traces are not the required obligation population. Planned writes are not scan subjects. No skill/guard selection, applicability, coverage, proof, promotion, approval or execution is established.",
        };
        let (body, tokens) = materialize(&borrowed, token_budget)?;
        self.require_current()?;
        Ok(SurfaceAssuranceInputs {
            parent: self,
            body,
            tokens,
        })
    }
}

pub(super) fn bounded_bytes(borrowed: &impl Serialize) -> Result<Value, CoreError> {
    // Count the exact repeated populations and envelope before cloning maps.
    let mut bytes = Counter(0);
    serde_json::to_writer(&mut bytes, borrowed).map_err(|e| fail(e.to_string()))?;
    let body = serde_json::to_value(borrowed).map_err(|e| fail(e.to_string()))?;
    let rendered = body.to_string();
    if rendered.len() != bytes.0 {
        return Err(fail("surface input byte population differs"));
    }
    Ok(body)
}

fn bounded_json(borrowed: &impl Serialize, token_budget: u32) -> Result<(Value, u32), CoreError> {
    let body = bounded_bytes(borrowed)?;
    let rendered = body.to_string();
    let tokens = qboot_model::tokens::estimate(&rendered).tokens;
    let budget = token_budget.min(6000);
    if tokens > budget {
        return Err(CoreError::OverBudget {
            tokens,
            budget,
            slots: vec![context::SlotUsage {
                name: "Complete assurance unit inputs".into(),
                priority: 1,
                tokens,
                truncated: false,
            }],
        });
    }
    Ok((body, tokens))
}
fn check_obligations(body: &Value) -> Result<(), CoreError> {
    let reference = &body["task_obligations"];
    let pointer = reference["pointer"]
        .as_str()
        .ok_or_else(|| fail("task obligation pointer is missing"))?;
    let suffix = pointer
        .strip_prefix("/inputs/tasks/tasks/")
        .ok_or_else(|| fail("task obligations must reference the complete original task"))?;
    let index: usize = suffix
        .parse()
        .map_err(|_| fail("task obligation index is invalid"))?;
    let task = body
        .pointer(pointer)
        .ok_or_else(|| fail("the whole task obligation reference is missing"))?;
    if index >= 20
        || index.to_string() != suffix
        || text(task, "key") != text(reference, "task_key")
        || review::artifact_hash(task) != text(reference, "value_sha256")
    {
        return Err(fail(
            "the whole task obligation reference differs from its original value",
        ));
    }
    Ok(())
}
fn materialize(borrowed: &Packet<'_>, token_budget: u32) -> Result<(Value, u32), CoreError> {
    let result = bounded_json(borrowed, token_budget)?;
    check_obligations(&result.0)?;
    Ok(result)
}

impl SurfaceAssuranceInputs<'_, '_, '_, '_, '_, '_, '_> {
    pub fn body(&self) -> &Value {
        &self.body
    }
    /// This is a packet estimate, not a complete serialized model request.
    pub fn tokens(&self) -> u32 {
        self.tokens
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.parent.require_current()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn packet<'a>(shared: &'a Value, empty: &'a Value) -> Packet<'a> {
        Packet {
            protocol: "qboot-assurance-surface-inputs-v1",
            authority: "proposal_inputs_only",
            inputs: shared,
            classification: Classification {
                path: ".qboot/features/STORY-001/assurance-classifications/run.json",
                sha256: "hash",
                candidate: empty,
            },
            focus: shared,
            task_obligations: Obligations {
                task_key: text(&shared["tasks"]["tasks"][0], "key"),
                pointer: "/inputs/tasks/tasks/0".into(),
                value_sha256: review::artifact_hash(&shared["tasks"]["tasks"][0]),
            },
            scope: "No authority.",
        }
    }
    #[test]
    fn oversized_byte_preflight_stops_streaming_before_the_full_population_is_owned() {
        use serde::ser::SerializeSeq;
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Stream<'a>(&'a AtomicUsize);
        impl Serialize for Stream<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut rows = serializer.serialize_seq(Some(8192))?;
                let block = "x".repeat(128);
                for _ in 0..8192 {
                    self.0.fetch_add(1, Ordering::Relaxed);
                    rows.serialize_element(&block)?;
                }
                rows.end()
            }
        }
        let produced = AtomicUsize::new(0);
        let error = bounded_bytes(&Stream(&produced)).unwrap_err();
        assert!(error.to_string().contains("256 KiB"), "{error}");
        assert!(produced.load(Ordering::Relaxed) > 0);
        assert!(
            produced.load(Ordering::Relaxed) < 8192,
            "Do not create the complete owned JSON before the byte preflight."
        );
    }
    #[test]
    fn repeated_surface_populations_hit_the_byte_limit_before_becoming_owned_json() {
        let shared =
            json!({"tasks":{"tasks":[{"key":"tmp:001","normative_text":"x".repeat(140000)}]}});
        let empty = json!([]);
        assert!(shared.to_string().len() < 256 * 1024);
        let error = materialize(&packet(&shared, &empty), u32::MAX).unwrap_err();
        assert!(error.to_string().contains("256 KiB"), "{error}");
    }
    #[test]
    fn surface_packet_budget_only_lowers_the_hard_cap_and_never_normalizes_sources() {
        let empty = json!([]);
        let shared = json!({"tasks":{"tasks":[{"key":"tmp:001","text":"  Exact \"source\" text, punctuation and no new policy.\n"}]}});
        let (body, tokens) = materialize(&packet(&shared, &empty), u32::MAX).unwrap();
        assert!(tokens > 1 && tokens < 6000);
        assert_eq!(body["inputs"], shared);
        assert_eq!(body["focus"], shared);
        let error = materialize(&packet(&shared, &empty), 1).unwrap_err();
        assert!(matches!(error, CoreError::OverBudget { budget: 1, .. }));
        let oversized = json!({"tasks":{"tasks":[{"key":"tmp:001","text":"x".repeat(30000)}]}});
        let error = materialize(&packet(&oversized, &empty), u32::MAX).unwrap_err();
        assert!(matches!(error, CoreError::OverBudget { budget: 6000, .. }));
    }

    #[test]
    fn obligation_references_bind_the_complete_task_and_cannot_name_another_value() {
        let shared = json!({"tasks":{"tasks":[{"key":"tmp:001","contract":{"code":"Exact signature"},"behaviour":["Keep this requirement"],"est_lines":150}]}});
        let empty = json!([]);
        let (body, _) = materialize(&packet(&shared, &empty), 6000).unwrap();
        assert_eq!(
            body.pointer(body["task_obligations"]["pointer"].as_str().unwrap())
                .unwrap(),
            &shared["tasks"]["tasks"][0]
        );
        for fault in [
            "partial",
            "outside",
            "noncanonical",
            "missing",
            "key",
            "hash",
        ] {
            let mut candidate = packet(&shared, &empty);
            match fault {
                "partial" => {
                    candidate.task_obligations.pointer = "/inputs/tasks/tasks/0/behaviour".into()
                }
                "outside" => {
                    candidate.task_obligations.pointer = "/classification/candidate".into()
                }
                "noncanonical" => {
                    candidate.task_obligations.pointer = "/inputs/tasks/tasks/00".into()
                }
                "missing" => candidate.task_obligations.pointer = "/inputs/tasks/tasks/1".into(),
                "key" => candidate.task_obligations.task_key = "tmp:other",
                "hash" => candidate.task_obligations.value_sha256 = "0".repeat(64),
                _ => unreachable!(),
            }
            assert!(materialize(&candidate, 6000).is_err(), "{fault}");
        }
    }
}
