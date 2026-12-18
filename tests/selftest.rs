//! The self test of `star_rank --selftest`, run under `cargo test`: every check must pass, and none may be missing.
//! `star_rank --selftest` の自己検査を cargo test で走らせる。全部通り、1つも欠けないこと。

use star_rank::selftest::{run_counts, CHECKS_ALL, CHECKS_HERE, CHECKS_UNIX_ONLY};

#[test]
fn selftest_all_checks_pass() {
    let mut out: Vec<u8> = Vec::new();
    let (ok, ng, unix_only) = run_counts(&mut out);
    let text = String::from_utf8_lossy(&out);
    let fails: Vec<&str> = text.lines().filter(|l| l.starts_with("FAIL ")).collect();
    assert_eq!(ng, 0, "failed: {fails:?}");
    // the Python version has 141 checks; the ones that need Unix (links, named pipes, file locks) are skipped on Windows
    assert_eq!(ok, CHECKS_HERE, "the number of checks that ran");
    if cfg!(unix) {
        assert_eq!(ok, CHECKS_ALL);
        assert_eq!(unix_only, CHECKS_UNIX_ONLY, "CHECKS_UNIX_ONLY must match the checks marked with t_unix");
    } else {
        assert_eq!(unix_only, 0);
    }
}
