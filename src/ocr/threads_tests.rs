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
