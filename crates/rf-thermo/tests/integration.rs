// Cargo.toml sets `autotests = false` to compile all integration tests into one binary.
// Register any new `tests/*.rs` module here so Cargo builds and runs it.

mod golden;
mod pr76_enthalpy;
mod pr76_eos;
mod pr76_parameters;
