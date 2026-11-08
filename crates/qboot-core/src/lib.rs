//! qboot domain layer (spec/01 §1). No terminal or UI dependencies.

pub mod assets;
#[cfg(unix)]
pub mod assurance;
pub mod blocks;
pub mod calls;
pub mod capabilities;
pub mod code_loop;
pub mod conduct;
pub mod config;
pub mod context;
pub mod contracts_check;
pub mod docs;
pub mod doctor;
pub mod drafting;
pub mod engine;
pub mod error;
pub mod evidence;
pub mod execution;
pub mod export;
#[cfg(unix)]
pub mod feature_design;
pub mod formats;
pub mod fsio;
pub mod gates;
pub mod hash;
pub mod ids;
pub mod init;
pub mod intake;
pub mod interview;
pub mod knowledge;
pub mod operator_question;
pub mod planning;
pub mod playback;
pub mod project;
pub mod prompts;
pub mod restoration;
pub mod review;
pub mod runner;
pub mod snapshot;
pub mod sprint0;
pub mod state;
pub mod validators;
pub mod workflow;

pub use snapshot::{
    ActivityEntry, ActivityKind, Coverage, Layer, LayerSnapshot, LayerState, NextStep,
    OpenQuestion, ProjectSnapshot, ProjectView,
};
