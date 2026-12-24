//! One thread for each Tesseract.

use std::os::unix::process::CommandExt;
use std::process::Command;

const LIMIT: &str = "OMP_THREAD_LIMIT";

/// Starts the program again, as the same process, with OpenMP held to one thread, unless
/// `OMP_THREAD_LIMIT` says something else.
///
/// Tesseract's threads wait for each other without sleeping. On a busy machine a picture with
/// many specks, such as the lights of a town at night, then takes minutes instead of a second.
/// OpenMP reads the variable when its library is loaded, before `main`: setting it here is too
/// late.
pub fn hold_to_one() {
    if std::env::var_os(LIMIT).is_some() {
        return;
    }
    let started = std::env::current_exe().map(|program| {
        let arguments = std::env::args_os().skip(1);
        Command::new(program).args(arguments).env(LIMIT, "1").exec()
    });
    let (Ok(error) | Err(error)) = started;
    eprintln!("Tesseract may be slow: {LIMIT} could not be set ({error})");
}

#[cfg(test)]
#[path = "threads_tests.rs"]
mod tests;
