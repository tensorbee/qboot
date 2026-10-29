//! Progress events for the UI (spec/01 §3.1). Token events are coalesced to at
//! most one per 33 ms per mode (spec/02 §3).

use std::time::Duration;

use serde::Serialize;
use tokio::sync::mpsc::UnboundedSender;

use crate::client::{CallId, Usage};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ModelEvent {
    Started {
        call_id: CallId,
        role: String,
        est_prompt_tokens: u32,
    },
    Token {
        call_id: CallId,
        text: String,
        in_reasoning: bool,
    },
    Retry {
        call_id: CallId,
        attempt: u8,
        reason: String,
    },
    Finished {
        call_id: CallId,
        usage: Usage,
        elapsed: Duration,
    },
}

/// Where events go; `EventSink::none()` discards them.
#[derive(Debug, Clone, Default)]
pub struct EventSink(Option<UnboundedSender<ModelEvent>>);

impl EventSink {
    pub fn none() -> EventSink {
        EventSink(None)
    }

    pub fn channel(tx: UnboundedSender<ModelEvent>) -> EventSink {
        EventSink(Some(tx))
    }

    pub fn send(&self, event: ModelEvent) {
        if let Some(tx) = &self.0 {
            let _ = tx.send(event);
        }
    }
}
