//! A new command must not make every composed Engine operation consume its
//! largest stage inline. Check the future layout without constructing/polling it.
#![allow(clippy::unwrap_used)]
use qboot_core::engine::{Command, Engine};
use std::future::Future;

fn inline_bytes<F: Future>(_: impl FnOnce() -> F) -> usize {
    std::mem::size_of::<F>()
}

#[test]
fn engine_dispatch_keeps_command_futures_within_the_stack_budget() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let engine = Engine::open(dir.path(), true).unwrap();
    let bytes = inline_bytes(|| engine.run(Command::Reload));
    // The public dispatcher is a thin composition boundary. Keep stage-sized
    // state out of callers so repeated operations fit ordinary thread stacks.
    assert!(
        bytes <= 8 * 1024,
        "Engine command future occupies {bytes} inline bytes"
    );
}
