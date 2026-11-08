# Conventions
Rust edition 2024, dependency-free library. No unsafe code, unwrap, expect,
TODO, filesystem/process/network IO, tests or new dependencies in src/lib.rs.
Use checked byte-size arithmetic and return descriptive errors without panics.
Independent tests/acceptance.rs is read-only and outside every task write list.
CI exists already; invoke the existing scripts through bash when necessary.
The only implementation function is the exact contract signature.
