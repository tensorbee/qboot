//! Borrowed, read-only guard focus. Source identity is not applicability or proof.
use super::*;
mod applicability;
mod proposal;
pub use proposal::{
    GuardApplicabilityInputs, GuardApplicabilityProposal, RetainedGuardApplicability,
};

#[derive(Serialize)]
struct Focus<'a> {
    protocol: &'static str,
    id: &'a str,
    pointer: String,
    value_sha256: String,
    definition_sha256: String,
}
#[derive(Serialize)]
struct Envelope<'a> {
    #[serde(flatten)]
    surface: &'a Value,
    guard_focus: Focus<'a>,
}

/// Not deserializable or Clone: JSON data cannot recreate this source capability.
pub struct GuardFocusInputs<
    'surface,
    'classified,
    'inputs,
    'tasks,
    'design,
    'packet,
    'story,
    'project,
> {
    parent: &'surface SurfaceAssuranceInputs<
        'classified,
        'inputs,
        'tasks,
        'design,
        'packet,
        'story,
        'project,
    >,
    body: Value,
    guard_index: usize,
    tokens: u32,
}
impl<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>
    SurfaceAssuranceInputs<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>
{
    pub fn guard_focus_inputs<'surface>(
        &'surface self,
        guard_id: &str,
        token_budget: u32,
    ) -> Result<
        GuardFocusInputs<
            'surface,
            'classified,
            'inputs,
            'tasks,
            'design,
            'packet,
            'story,
            'project,
        >,
        CoreError,
    > {
        self.require_current()?;
        if self.body.get("guard_focus").is_some() {
            return Err(fail("guard input namespace differs"));
        }
        let mut found = array(&self.body["inputs"], "guards")
            .iter()
            .enumerate()
            .filter(|(_, guard)| text(&guard["definition"], "id") == guard_id);
        let (index, guard) = found.next().ok_or_else(|| {
            fail("select one exact observed guard; missing guards need a separate proposal")
        })?;
        if found.next().is_some() {
            return Err(fail("the observed guard identity is repeated"));
        }
        let envelope = Envelope {
            surface: &self.body,
            guard_focus: Focus {
                protocol: "qboot-guard-focus-v1",
                id: text(&guard["definition"], "id"),
                pointer: format!("/inputs/guards/{index}"),
                value_sha256: review::artifact_hash(guard),
                definition_sha256: review::artifact_hash(&guard["definition"]),
            },
        };
        let (body, tokens) = bounded_json(&envelope, token_budget)?;
        self.require_current()?;
        Ok(GuardFocusInputs {
            parent: self,
            body,
            guard_index: index,
            tokens,
        })
    }
}
impl GuardFocusInputs<'_, '_, '_, '_, '_, '_, '_, '_> {
    pub fn body(&self) -> &Value {
        &self.body
    }
    /// Packet estimate only; model requests require their own complete limits.
    pub fn tokens(&self) -> u32 {
        self.tokens
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.parent.require_current()
    }
}
