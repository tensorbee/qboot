//! Parsers are linked only into this sidecar, never into the app's core.
pub mod docx;
#[cfg(unix)]
pub mod limits;
pub mod pdf;

mod xml;
