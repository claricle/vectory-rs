//! Print v1 coverage counters for the SVG files in a directory.

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use vectory_svg::coverage::directory_counters;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [directory] = args.as_slice() else {
        eprintln!("usage: coverage DIRECTORY");
        return ExitCode::from(2);
    };
    let result = directory_counters(Path::new(directory))
        .and_then(|report| writeln!(io::stdout().lock(), "{report:#}"));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("coverage: {error}");
            ExitCode::FAILURE
        }
    }
}
