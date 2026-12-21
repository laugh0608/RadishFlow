// Cargo.toml sets `autotests = false` to compile all integration tests into one binary.
// Register any new `tests/*.rs` module here so Cargo builds and runs it.

mod golden;
mod pr76_c2a_same_model;
mod pr76_ph_flash;
mod pr76_saturation;
mod pr76_tp_flash;
