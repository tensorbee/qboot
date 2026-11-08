//! Explicit provenance for copying a complete verified finding. This is a
//! framework selection, not a new model review or approval.
use crate::{
    error::CoreError,
    hash::sha256_hex,
    review::{FindingRecord, Ledger, ReviewStatus},
    state::StateFile,
};
use crate::{interview::Changes, project::Project};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn refused(message: impl Into<String>) -> CoreError {
    CoreError::Refused(message.into())
}
fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, CoreError> {
    serde_json::to_vec(value).map_err(|e| CoreError::Refused(e.to_string()))
}

// Field order preserves historical framing-binding bytes and identities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Binding {
    pub(crate) source_artifact: String,
    pub(crate) source_run: String,
    pub(crate) scope: String,
    pub(crate) attempt_hash: String,
    pub(crate) finding: FindingRecord,
    pub(crate) documents: BTreeMap<String, String>,
    pub(crate) metadata: BTreeMap<String, String>,
}
impl Binding {
    pub(crate) fn selection_key(&self) -> Result<String, CoreError> {
        Ok(sha256_hex(&encode(&(
            &self.source_artifact,
            &self.source_run,
            &self.attempt_hash,
            &self.finding,
        ))?))
    }
    pub(crate) fn require_source(
        &self,
        source: &Ledger,
        state: &StateFile,
    ) -> Result<(), CoreError> {
        let critique = source
            .attempts
            .iter()
            .rev()
            .find(|a| !a.lenses.is_empty())
            .ok_or_else(|| refused("The source review has no critique."))?;
        if state
            .review
            .get(&self.source_artifact)
            .is_none_or(|r| r.run_id != self.source_run || r.status != source.status)
            || source.status == ReviewStatus::Discarded
            || source.run_id != self.source_run
            || source.scope != self.scope
            || source.artifact != self.source_artifact
            || critique.artifact_hash != self.attempt_hash
            || source
                .attempts
                .last()
                .is_none_or(|a| a.artifact_hash != self.attempt_hash)
            || !critique.findings.contains(&self.finding)
            || !self.finding.verified()
        {
            return Err(refused(
                "This finding was superseded or its evidence changed. Review the current artifact first.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Origin {
    pub(crate) selection: String,
    pub(crate) source_ledger: String,
    pub(crate) binding: String,
    pub(crate) before_state: String,
    pub(crate) source_status: ReviewStatus,
}
impl Origin {
    pub(crate) fn operation(&self) -> String {
        format!("selected-{}", self.selection)
    }
    pub(crate) fn shape(&self) -> bool {
        [
            &self.selection,
            &self.source_ledger,
            &self.binding,
            &self.before_state,
        ]
        .into_iter()
        .all(|s| super::catalogue::valid_sha256(s))
            && self.source_status != ReviewStatus::Discarded
    }
    pub(crate) fn originals(
        binding: &Binding,
        ledger: &str,
        state: &str,
    ) -> Result<(Self, BTreeMap<String, Vec<u8>>), CoreError> {
        let binding_bytes = encode(binding)?;
        if ledger.len() > 512 * 1024
            || binding_bytes.len() > 512 * 1024
            || state.len() > 8 * 1024 * 1024
        {
            return Err(refused(
                "The selected finding exceeds its original-input limit.",
            ));
        }
        let source: Ledger =
            toml::from_str(ledger).map_err(|e| CoreError::Refused(e.to_string()))?;
        let origin = Self {
            selection: binding.selection_key()?,
            source_ledger: sha256_hex(ledger.as_bytes()),
            binding: sha256_hex(&binding_bytes),
            before_state: sha256_hex(state.as_bytes()),
            source_status: source.status,
        };
        let originals = BTreeMap::from([
            (origin.source_ledger.clone(), ledger.as_bytes().to_vec()),
            (origin.binding.clone(), binding_bytes),
            (origin.before_state.clone(), state.as_bytes().to_vec()),
        ]);
        origin.validate(|id| {
            originals
                .get(id)
                .cloned()
                .ok_or_else(|| refused("A selected-finding original is missing."))
        })?;
        Ok((origin, originals))
    }
    pub(crate) fn validate(
        &self,
        mut object: impl FnMut(&str) -> Result<Vec<u8>, CoreError>,
    ) -> Result<(Binding, Ledger, StateFile), CoreError> {
        if !self.shape() {
            return Err(refused("Invalid selected-finding origin."));
        }
        let mut read = |id: &str, limit: usize| -> Result<Vec<u8>, CoreError> {
            let bytes = object(id)?;
            if bytes.len() > limit || sha256_hex(&bytes) != id {
                return Err(refused(
                    "A selected-finding original changed or exceeds its limit.",
                ));
            }
            Ok(bytes)
        };
        let bytes = read(&self.binding, 512 * 1024)?;
        let binding: Binding =
            serde_json::from_slice(&bytes).map_err(|e| CoreError::Refused(e.to_string()))?;
        let ledger_bytes = read(&self.source_ledger, 512 * 1024)?;
        let ledger_text =
            std::str::from_utf8(&ledger_bytes).map_err(|e| CoreError::Refused(e.to_string()))?;
        let ledger: Ledger =
            toml::from_str(ledger_text).map_err(|e| CoreError::Refused(e.to_string()))?;
        let state_bytes = read(&self.before_state, 8 * 1024 * 1024)?;
        let state = StateFile::parse(
            crate::project::STATE,
            std::str::from_utf8(&state_bytes).map_err(|e| CoreError::Refused(e.to_string()))?,
        )?;
        binding.require_source(&ledger, &state)?;
        let prompt = binding
            .finding
            .question_prompt
            .as_ref()
            .ok_or_else(|| refused("The selected finding has no complete question."))?;
        if self.selection != binding.selection_key()?
            || self.source_status != ledger.status
            || bytes != encode(&binding)?
            || binding.metadata.len() > 4096
            || binding.documents.is_empty()
            || !crate::operator_question::check(
                &serde_json::to_value(prompt).map_err(|e| CoreError::Refused(e.to_string()))?,
                "",
            )
            .is_empty()
            || binding
                .metadata
                .get(&crate::review::ledger_path(&binding.source_run))
                .and_then(|t| t.split(':').next())
                != Some(self.source_ledger.as_str())
        {
            return Err(refused(
                "The selected question differs from its exact verified source.",
            ));
        }
        let candidate_path = crate::review::pending_path(&binding.source_run);
        if let Some(candidate) = binding.documents.get(&candidate_path) {
            let value: serde_json::Value =
                serde_json::from_str(candidate).map_err(|e| refused(e.to_string()))?;
            if crate::review::artifact_hash(&value) != binding.attempt_hash {
                return Err(refused(
                    "The selected candidate differs from its source review.",
                ));
            }
        } else if ledger.written_outputs.is_empty()
            || binding.metadata.get(&candidate_path).map(String::as_str) != Some("absent")
        {
            return Err(refused(
                "The selected source has neither actual reviewed outputs nor an exact retained candidate.",
            ));
        }
        for (path, hash) in &ledger.written_outputs {
            if binding
                .documents
                .get(path)
                .map(|s| sha256_hex(s.as_bytes()))
                .as_ref()
                != Some(hash)
            {
                return Err(refused(
                    "The selected source omitted an actual reviewed output.",
                ));
            }
        }
        for (path, text) in &binding.documents {
            if binding.metadata.get(path).and_then(|t| t.split(':').next())
                != Some(sha256_hex(text.as_bytes()).as_str())
            {
                return Err(refused(
                    "A selected source document has no exact original witness.",
                ));
            }
        }
        Ok((binding, ledger, state))
    }
}

pub(crate) fn question_changes(
    project: &Project,
    b: &Binding,
    prompt: &crate::operator_question::OperatorQuestion,
    input: Option<&str>,
    created: &str,
) -> Result<Changes, CoreError> {
    project
        .ids
        .check_capacity(&format!("Q-{}", crate::interview::code(&b.scope)), 1)?;
    let mut p = project.clone();
    let mut ids = p.ids.clone();
    let mut changes = Changes::default();
    let q = crate::playback::DiagramNewQuestion {
        key: "tmp:1".into(),
        category: b.finding.lens.clone(),
        question: prompt.question.clone(),
        why: prompt.why.clone(),
        recommendation_reason: prompt.recommendation_reason.clone(),
        proposed_default: prompt.proposed_default.clone(),
        options: prompt.options.clone(),
    };
    let (_, made) = crate::playback::add_questions(
        &mut p,
        &mut ids,
        &b.scope,
        &[q],
        "review",
        created,
        &mut changes,
    );
    let selection = b.selection_key()?;
    for (file, text) in &mut changes.files {
        if file == crate::project::QUESTIONS {
            let mut questions: crate::formats::stores::Questions =
                toml::from_str(text).map_err(|e| refused(e.to_string()))?;
            for row in questions.items.iter_mut().filter(|q| made.contains(&q.id)) {
                row.extra.insert(
                    "review_finding".into(),
                    toml::Value::String(selection.clone()),
                );
                row.extra.insert(
                    "review_source_run".into(),
                    toml::Value::String(b.source_run.clone()),
                );
                if let Some(path) = input {
                    row.extra
                        .insert("review_binding".into(), toml::Value::String(path.into()));
                }
            }
            *text = toml::to_string(&questions).map_err(|e| refused(e.to_string()))?;
        }
    }
    Ok(changes)
}
