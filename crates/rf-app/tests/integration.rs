// Cargo.toml sets `autotests = false` to compile all integration tests into one binary.
// Register any new `tests/*.rs` module here so Cargo builds and runs it.

mod command_history;
mod document;
mod document_session;
mod flow_objects;
mod flow_run;
mod result_query;
mod solve_session;
mod specification_check;
mod stream_input;
mod unit_input;
mod variable_reference;
