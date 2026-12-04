//! Opt-in daemon-package E2 fixture executable. Never starts the kernel.
use std::io::Write;
use std::process::ExitCode;

const USAGE: &str = "usage: rikurid-e2-fixture --e2-fixture --socket PATH --task-id ID --run-id ID (EXPERIMENT ONLY; NO KERNEL)";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let first = args.next();
    if matches!(first.as_deref(), Some("--help" | "-h")) {
        let _ = writeln!(std::io::stdout(), "{USAGE}");
        return ExitCode::SUCCESS;
    }
    let result = if first.as_deref() == Some("--e2-fixture") {
        rikurid::e2_fixture::run(args)
    } else {
        Err("E2 fixture executable cannot start the kernel; --e2-fixture required".into())
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "rikurid-e2-fixture: {error}");
            ExitCode::FAILURE
        }
    }
}
