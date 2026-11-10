//! A second actual call checks evidence support; it never rewrites a primary verdict.
use super::*;
const RULE: &str = "guard-evidence-support-v3/engine-claim-v1/engine-prose-v1";

#[derive(Clone, Copy)]
pub(super) struct Subject<'a> {
    pub field: &'a str,
    pub primary_call: &'a str,
    pub primary: &'a Value,
    pub artifact: &'a Value,
    pub inputs: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EvidenceSupportRecord {
    pub field: String,
    pub call_id: String,
    pub primary_call_id: String,
    pub primary_response_hash: String,
    /// Exact Engine copy from the bound primary, never a model-selected excerpt.
    pub reviewed_claim: String,
    pub artifact_hash: String,
    pub inputs_hash: String,
    pub schema_hash: String,
    pub response_hash: String,
    pub response_json: String,
    #[cfg_attr(
        feature = "ts",
        ts(
            type = "Array<{ path: string; sha256: string; basis: 'approved' | 'observed'; quote: string }>"
        )
    )]
    pub source_evidence: Vec<Value>,
    pub rule: String,
}

struct SupportAdmission<'cfg, 'data, 'a> {
    config: &'cfg Config<'a>,
    subject: &'cfg Subject<'data>,
}
impl SemanticValidator<Value> for SupportAdmission<'_, '_, '_> {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        let mut issues: Vec<_> = (self.config.check)(value)
            .into_iter()
            .map(|i| Issue::new(i.path, i.message))
            .collect();
        if value["field"].as_str() != Some(self.subject.field) {
            issues.push(Issue::new(
                "/field",
                "Retain the one exact field requested by the engine.",
            ));
        }
        issues
    }
}

impl EvidenceSupportRecord {
    pub(super) fn capture(
        subject: Subject<'_>,
        call: &str,
        response: &Value,
        config: &Config<'_>,
    ) -> Result<Self, CoreError> {
        if config.stage != Stage::Guard
            || call.is_empty()
            || call.len() > 160
            || subject.primary_call.is_empty()
            || subject.primary_call.len() > 160
            || call == subject.primary_call
            || schemas()?
                .validate(EVIDENCE_SCHEMA, response)
                .is_none_or(|v| !v.is_empty())
            || !(SupportAdmission {
                subject: &subject,
                config,
            })
            .validate(response)
            .is_empty()
        {
            return Err(refused(
                "invalid independent evidence support or claim binding",
            ));
        }
        let evidence =
            config
                .source_evidence
                .as_ref()
                .ok_or_else(|| refused("original evidence resolver missing"))?(response)
            .map_err(refused)?;
        Ok(Self {
            field: subject.field.into(),
            call_id: call.into(),
            primary_call_id: subject.primary_call.into(),
            primary_response_hash: artifact_hash(subject.primary),
            reviewed_claim: subject.primary["explanation"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| refused("complete original primary explanation missing"))?
                .into(),
            artifact_hash: artifact_hash(subject.artifact),
            inputs_hash: artifact_hash(&Value::String(subject.inputs.into())),
            schema_hash: artifact_hash(
                schemas()?
                    .bundled(EVIDENCE_SCHEMA)
                    .ok_or_else(|| refused("evidence support schema absent"))?,
            ),
            response_hash: artifact_hash(response),
            response_json: response.to_string(),
            source_evidence: evidence,
            rule: RULE.into(),
        })
    }
    pub(super) fn response(&self) -> Result<Value, CoreError> {
        serde_json::from_str(&self.response_json)
            .map_err(|_| refused("invalid retained support JSON"))
    }
    pub(super) fn supported(&self) -> Result<bool, CoreError> {
        Ok(self.response()?["ruling"] == "supported")
    }
    /// Engine wording for the actual verdict, never a model-authored source claim.
    pub(super) fn explanation(&self) -> Result<String, CoreError> {
        match self.response()?["ruling"].as_str() {
            Some("supported") => Ok(
                "The cited evidence supports the complete primary explanation and judgment.".into(),
            ),
            Some("unsupported") => {
                Ok("The primary review has a demonstrated evidence-support defect.".into())
            }
            Some("uncertain") => Ok(
                "The evidence does not establish support for the complete primary review.".into(),
            ),
            _ => Err(refused("invalid retained support verdict")),
        }
    }
    pub(super) fn require_admitted(
        &self,
        subject: Subject<'_>,
        config: &Config<'_>,
    ) -> Result<(), CoreError> {
        if &Self::capture(subject, &self.call_id, &self.response()?, config)? != self {
            return Err(refused("independent evidence support bindings changed"));
        }
        Ok(())
    }
}

pub(super) async fn run(
    client: &Client,
    spec: &Spec<'_>,
    ledger: &Ledger,
    config: &Config<'_>,
    subject: Subject<'_>,
    events: &EventSink,
    cancel: CancellationToken,
) -> Result<EvidenceSupportRecord, CoreError> {
    crate::execution::require_current(ledger, &spec.project.root)?;
    let mut prompt = config
        .evidence_prompt
        .as_ref()
        .ok_or_else(|| refused("evidence support actor missing"))?
        .clone();
    if config.stage != Stage::Guard
        || prompt.role != EVIDENCE_ROLE
        || prompt.schema.as_deref() != Some(EVIDENCE_SCHEMA)
    {
        return Err(refused(
            "fixed independent evidence support protocol differs",
        ));
    }
    prompt.system.push_str("\nCheck all primary.explanation facts and judgment using its selected sources in full context. The Engine binds the complete original claim; do not copy or replace it. Literal text may be irrelevant; other citations cannot rescue bad primary evidence. Preserve numbers, negation, conditions and limits. Parsed observations are not file quotes; no established proof does not mean no execution. For /applicability check assessed_scope, not the proposed enum; otherwise check candidate.selected_value and primary.ruling. Return supported only for complete support, unsupported for a demonstrated evidence defect, else uncertain. Return only field, ruling and original source_refs. The Engine supplies explanatory wording; add no explanation, new facts or derived values. Do not choose owner answers or policy or grant approval, coverage or execution.");
    let params = Params {
        values: vec![
            ("layer", spec.scope.clone()),
            (
                "story_id",
                spec.scope
                    .strip_prefix(Stage::Guard.scope_prefix())
                    .and_then(|s| s.split('/').next())
                    .unwrap_or("")
                    .into(),
            ),
            ("lens", subject.field.into()),
            (
                "artifact_kind",
                "one actual guard meaning assessment".into(),
            ),
        ],
    }
    .with_project(spec.project);
    let slots = ReviewSlots {
        inputs: subject.inputs.into(),
        artifact: serde_json::json!({
            "candidate":guard_view::render(subject.artifact, subject.field).map_err(refused)?,
            "primary":subject.primary,
        })
        .to_string(),
        ..Default::default()
    };
    let assembled = crate::context::assemble(
        spec.project,
        &prompt,
        &params,
        Some(&slots),
        client.config().prompt_budget(prompt.max_tokens),
    )?;
    crate::context::require_inputs(
        spec.project,
        &spec.metadata_inputs,
        &assembled.metadata_inputs,
    )?;
    let result = client
        .chat_json_with_limits::<Value>(
            ChatRequest {
                role: EVIDENCE_ROLE.into(),
                system: assembled.system,
                user: assembled.user,
                schema: Some(EVIDENCE_SCHEMA.into()),
                temperature: prompt.temperature,
                max_tokens: prompt.max_tokens,
            },
            &SupportAdmission {
                subject: &subject,
                config,
            },
            events,
            cancel,
            CallLimits {
                scope: Some(&spec.scope),
                input_tokens: Some(spec.input_limit.unwrap_or(6000).min(6000)),
            },
        )
        .await
        .map_err(|e| CoreError::Model(e.to_string(), e.code()))?;
    crate::execution::require_current(ledger, &spec.project.root)?;
    EvidenceSupportRecord::capture(subject, &result.call_id.0, &result.value, config)
}
