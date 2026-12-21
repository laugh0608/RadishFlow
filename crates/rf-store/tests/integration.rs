// Cargo.toml sets `autotests = false` to compile all integration tests into one binary.
// Register any new `tests/*.rs` module here so Cargo builds and runs it.

#[path = "fixtures/project_v1_version_gate.rs"]
mod frozen_v1;
mod pr76_package;
mod project_versions;
