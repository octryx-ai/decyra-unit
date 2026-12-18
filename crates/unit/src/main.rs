//! `decyra-unit`: the calculation-unit workbench core. Every command prints
//! one JSON value on stdout; a problem the unit reports is in that JSON, not
//! a non-zero exit (exit is non-zero only for wrong arguments).

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (answer, code) = decyra_unit::workbench::command(&args);
    // The stdio mode prints each answer itself and returns null.
    if !answer.is_null() {
        println!("{answer}");
    }
    ExitCode::from(u8::try_from(code).unwrap_or(2))
}
