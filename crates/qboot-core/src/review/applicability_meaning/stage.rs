//! Fixed engine-selected meaning protocols; saved data cannot choose one.
use super::{CoreError, FIELDS, ROLE, RULE, SCHEMA, refused};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Skill,
    Guard,
}
impl Stage {
    pub const fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Skill => FIELDS,
            Self::Guard => &["/applicability", "/traces", "/reason", "/citations"],
        }
    }
    pub const fn role(self) -> &'static str {
        match self {
            Self::Skill => ROLE,
            Self::Guard => "assurance-guard-meaning-reviewer",
        }
    }
    pub const fn schema(self) -> &'static str {
        match self {
            Self::Skill => SCHEMA,
            Self::Guard => "feature_guard_meaning_refs",
        }
    }
    pub fn role_for(self, field: &str) -> &'static str {
        if self == Self::Guard && field == "/applicability" {
            "assurance-guard-scope-reviewer"
        } else {
            self.role()
        }
    }
    pub fn schema_for(self, field: &str) -> &'static str {
        if self == Self::Guard && field == "/applicability" {
            "feature_guard_scope_assessment"
        } else {
            self.schema()
        }
    }
    pub const fn kind(self) -> &'static str {
        match self {
            Self::Skill => "feature_skill_applicability",
            Self::Guard => "feature_guard_applicability",
        }
    }
    pub const fn rule(self) -> &'static str {
        match self {
            Self::Skill => RULE,
            Self::Guard => {
                "guard-applicability-meaning-v10/scope-comparison-v1/source-ids-v3/evidence-support-v3"
            }
        }
    }
    pub const fn scope_prefix(self) -> &'static str {
        match self {
            Self::Skill => "feature-skill-applicability:",
            Self::Guard => "feature-guard-applicability:",
        }
    }
    pub(super) fn criterion(self, field: &str) -> Result<&'static str, CoreError> {
        if self == Self::Skill {
            return Ok(match field {
                "/applicability" => {
                    "Decide whether the selected applicability status itself follows the whole task and actual skill scope. Evaluate that status independently: a defective reason or citation does not make an otherwise matching skill irrelevant. Do not reject this status merely because another field needs repair. An appropriately uncertain candidate status may be faithful when it asks the unresolved owner question; never choose that answer."
                }
                "/clauses" => {
                    "Check these selected clauses for relevance, literal completeness and preservation of qualifications, numbers, negation and exceptions. Do not fail an otherwise faithful clause merely because another candidate field has a defect."
                }
                "/reason" => {
                    "Check whether this reason follows the original sources and whole task. Reject invented facts, permissions, approvals or changed obligations. The observed skill cannot authorize behaviour forbidden by the approved contract. Check every factual file reference against the original source identity. A damaged or clipped reference is unsupported factual content, not merely a wording preference; cite the exact original source that disproves it."
                }
                "/citations" => {
                    "Check citation identity, source version/basis, literal quotations and support for the actual candidate claims. An observed source does not by itself approve a policy change."
                }
                _ => return Err(refused("unknown engine-selected field")),
            });
        }
        Ok(match field {
            "/applicability" => {
                "Infer actual relevance from guard purpose, subjects and triggers for the whole task/path, independently of the proposed enum. Reason/citation/proof defects cannot make clear scope uncertain. Return uncertain only for genuine scope ambiguity; never answer an owner question. A declaration is not runtime proof or a duty waiver."
            }
            "/traces" => {
                "Check that selected requirements are relevant and complete for this guard/path. Membership is already mechanically checked. The whole task and approved sources define obligations; selected labels cannot narrow them. Not-applicable or uncertain status needs no selected traces. Relevance is not coverage or proof."
            }
            "/reason" => {
                "Check all facts against original sources and the whole task. Declarations establish no execution proof, approval or duty waiver. Unestablished proof does not establish nonexecution. Reject clipped/damaged factual paths; cite the exact original that disproves them. Preserve numbers, negation, conditions and exceptions."
            }
            "/citations" => {
                "Check citation identity, source version/basis, literal quotations and support for the actual candidate claims. An observed source does not by itself approve a policy change."
            }
            _ => return Err(refused("unknown engine-selected guard field")),
        })
    }
}
