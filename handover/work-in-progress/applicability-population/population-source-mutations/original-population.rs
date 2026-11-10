//! Engine-derived metadata only; not a model context, review, proof or plan.
use super::*;
#[cfg(test)]
mod index_tests;
mod indexes;
mod packet;

/// A JSON copy cannot recreate this borrowed original-source capability.
pub struct ApplicabilityPopulation<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>
{
    parent:
        &'classified RetainedClassifications<'inputs, 'tasks, 'design, 'packet, 'story, 'project>,
    body: Value,
    unit_count: u32,
    unit_limit: u32,
}
impl<'inputs, 'tasks, 'design, 'packet, 'story, 'project>
    RetainedClassifications<'inputs, 'tasks, 'design, 'packet, 'story, 'project>
{
    pub fn applicability_population<'classified>(
        &'classified self,
        unit_limit: u32,
    ) -> Result<
        ApplicabilityPopulation<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>,
        CoreError,
    > {
        self.require_current()?;
        let original = &self.proposal().inputs;
        let limit = unit_limit.min(4096);
        let indices = indexes::enumerate(
            array(original, "planned_surfaces").len(),
            array(original, "skills").len(),
            array(original, "guards").len(),
            usize::try_from(limit).map_err(|_| fail("population limit is unsupported"))?,
        )
        .map_err(|e| {
            fail(format!(
                "Cannot build the full applicability population: {e}"
            ))
        })?;
        let count =
            u32::try_from(indices.len()).map_err(|_| fail("population count is unsupported"))?;
        let body = packet::materialize(self, &indices, limit)?;
        self.require_current()?;
        Ok(ApplicabilityPopulation {
            parent: self,
            body,
            unit_count: count,
            unit_limit: limit,
        })
    }
}
impl ApplicabilityPopulation<'_, '_, '_, '_, '_, '_, '_> {
    /// Metadata pointers resolve against source_record(), never a model-selected subset.
    pub fn body(&self) -> &Value {
        &self.body
    }
    pub fn unit_count(&self) -> u32 {
        self.unit_count
    }
    pub fn unit_limit(&self) -> u32 {
        self.unit_limit
    }
    /// All original normative data stays in this exact retained source record.
    pub fn source_record(&self) -> &AssuranceClassificationProposal {
        self.parent.proposal()
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.parent.require_current()
    }
}
