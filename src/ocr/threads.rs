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
mod tests {
    use super::*;

    const HERE: &str = "ocr::threads::tests::the_program_goes_on_with_one_thread";
    const RESTARTED: &str = "READUR_TEST_RESTARTED";

    /// Runs itself without the variable, and there checks that it has it again.
    #[test]
    fn the_program_goes_on_with_one_thread() {
        if std::env::var_os(RESTARTED).is_some() {
            hold_to_one();
            assert_eq!(std::env::var(LIMIT).as_deref(), Ok("1"));
            return;
        }
        let run = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", HERE])
            .env_remove(LIMIT)
            .env(RESTARTED, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success() && said.contains("1 passed"), "{said}");
    }
}
