#[cfg(feature = "desktop")]
mod studio_gui_preferences_store;
#[cfg(feature = "desktop")]
mod studio_gui_shell;

fn headless_args() -> Option<Vec<std::ffi::OsString>> {
    let mut args = std::env::args_os().skip(1);
    (args.next().as_deref() == Some(std::ffi::OsStr::new("--headless"))).then(|| args.collect())
}

fn run_headless(args: &[std::ffi::OsString]) -> ! {
    let code = radishflow_studio::headless::run_cli(
        args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    );
    std::process::exit(code)
}

#[cfg(feature = "desktop")]
fn main() -> eframe::Result<()> {
    if let Some(args) = headless_args() {
        run_headless(&args);
    }
    studio_gui_shell::run()
}

#[cfg(not(feature = "desktop"))]
fn main() {
    // Missing the prefix is the same protocol error as a missing subcommand.
    run_headless(&headless_args().unwrap_or_default())
}
