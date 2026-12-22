// Cargo.toml sets `autotests = false` to compile all integration tests into one binary.
// Register any new `tests/*.rs` module here so Cargo builds and runs it.

mod flowsheet_examples;
mod flowsheet_synthetic_flash_inlet_boundary;
mod studio_solver_bridge;
mod studio_solver_bridge_flash_inlet_boundary;
mod studio_workspace_control;
mod studio_workspace_control_flash_inlet_boundary;
