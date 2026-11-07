//! File > Export Diagrams: write a separate bundle, never alter source artifacts.
use crate::{engine::Engine, error::CoreError, snapshot::Layer};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DiagramExport {
    pub directory: String,
    pub files: u32,
    pub unavailable: Vec<String>,
}

impl Engine {
    pub fn export_diagrams(&self, destination: &Path) -> Result<DiagramExport, CoreError> {
        let project = self.project().clone();
        let mut diagrams: Vec<_> = Layer::ALL
            .into_iter()
            .flat_map(|layer| {
                crate::playback::diagrams(&project, layer)
                    .into_iter()
                    .map(move |d| (crate::state::layer_key(layer).to_string(), d))
            })
            .collect();
        for story in &project.backlog.stories {
            diagrams.extend(
                crate::playback::diagrams_in(&project, &crate::planning::wireframe_dir(&story.id))
                    .into_iter()
                    .map(|d| (format!("story/{}", story.id), d)),
            );
        }
        if diagrams.is_empty() {
            return Err(CoreError::Refused(
                "this project has no diagrams to export".into(),
            ));
        }
        // Validate all output names before creating anything at the destination.
        if diagrams.iter().any(|(_, d)| {
            d.diagram.name.is_empty()
                || !d
                    .diagram
                    .name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        }) {
            return Err(CoreError::Refused(
                "a diagram has an invalid export name".into(),
            ));
        }
        let directory = destination.join(crate::review::new_run_id("qboot-diagrams"));
        fs::create_dir(&directory).map_err(|e| CoreError::io(&directory, &e))?;
        let mut result = DiagramExport {
            directory: directory.display().to_string(),
            files: 0,
            unavailable: Vec::new(),
        };
        for (scope, envelope) in diagrams {
            let base = directory.join(scope);
            fs::create_dir_all(&base).map_err(|e| CoreError::io(&base, &e))?;
            let diagram = &envelope.diagram;
            let layout = qboot_diagram::layout(diagram, &crate::playback::layout_opts(&project))
                .map_err(|e| CoreError::Refused(e.to_string()))?;
            let text = qboot_diagram::render_text(&layout, crate::playback::charset(&project)).text;
            for (extension, content) in [
                ("txt", Ok(text)),
                ("dot", qboot_diagram::export::to_dot(diagram)),
                ("mmd", qboot_diagram::export::to_mermaid(diagram)),
            ] {
                match content {
                    Ok(text) => {
                        let path = base.join(format!("{}.{extension}", diagram.name));
                        fs::write(&path, text).map_err(|e| CoreError::io(&path, &e))?;
                        result.files += 1;
                    }
                    Err(error) => result.unavailable.push(error.to_string()),
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn diagram_export_is_separate_and_keeps_approved_source_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let root = qboot_testkit::demo::write_demo(&dir.path().join("demo")).unwrap();
        let source = fs::read(root.join("docs/diagrams/vision/context.json")).unwrap();
        let engine = Engine::open(&root, true).unwrap();
        let destination = tempfile::tempdir().unwrap();
        let result = engine.export_diagrams(destination.path()).unwrap();
        assert!(result.files >= 3);
        assert!(
            Path::new(&result.directory)
                .join("vision/context.txt")
                .is_file()
        );
        assert!(
            Path::new(&result.directory)
                .join("vision/context.dot")
                .is_file()
        );
        assert!(
            Path::new(&result.directory)
                .join("vision/context.mmd")
                .is_file()
        );
        assert_eq!(
            fs::read(root.join("docs/diagrams/vision/context.json")).unwrap(),
            source
        );
    }
}
