//! The built program, run as a user would run it (no network: only options that never reach GitHub).
//! 組み上がったプログラムを使う人と同じように動かす(通信しない物だけ)。

use std::process::Command;

fn bin() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_star_rank"));
    // make sure a request could never leave this computer
    for k in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
        c.env(k, "http://127.0.0.1:9");
    }
    c.env_remove("GITHUB_TOKEN");
    c
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("star_rank_cli_{}_{}", std::process::id(), name));
    std::fs::create_dir_all(&d).expect("tmp dir");
    d
}

#[test]
fn from_json_writes_three_files_and_exit_0() {
    let d = tmp("three");
    std::fs::write(
        d.join("in.json"),
        r#"{"generated_at": "2026-01-02T03:04:05Z", "users": [{"login": "a", "stars": 2}, {"login": "b", "stars": 9}]}"#,
    )
    .expect("write");
    let out = bin()
        .current_dir(&d)
        .args(["--from-json", "in.json", "--json", "o.json", "--html", "o.html", "--md", "o.md"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(0));
    let md = std::fs::read_to_string(d.join("o.md")).expect("md");
    assert!(md.find("[b]").expect("b") < md.find("[a]").expect("a"));
    assert!(std::fs::read_to_string(d.join("o.html")).expect("html").contains("Content-Security-Policy"));
    assert!(std::fs::read_to_string(d.join("o.json"))
        .expect("json")
        .starts_with("{\n \"generated_at\": \"2026-01-02T03:04:05Z\""));
    let _ = std::fs::remove_dir_all(&d);
}

/// A file rendered again from saved JSON must not claim that GitHub was just read (the values may have been edited by hand).
#[test]
fn from_json_outputs_say_the_values_come_from_a_saved_file() {
    let d = tmp("saved");
    std::fs::write(
        d.join("in.json"),
        r#"{"generated_at": "2026-01-02T03:04:05Z", "source": "GitHub REST API (public data)", "users": [{"login": "a", "stars": 2}]}"#,
    )
    .expect("write");
    let out = bin()
        .current_dir(&d)
        .args(["--from-json", "in.json", "--json", "o.json", "--html", "o.html", "--md", "o.md"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(0));
    let json = std::fs::read_to_string(d.join("o.json")).expect("json");
    assert!(json.contains("\"source\": \"saved JSON file, re-rendered by star_rank --from-json"), "{json}");
    assert!(!json.contains("GitHub REST API (public data)"), "{json}");
    let html = std::fs::read_to_string(d.join("o.html")).expect("html");
    assert!(
        html.contains("Source: a saved JSON file, re-rendered") && !html.contains("Source: GitHub REST API"),
        "{html}"
    );
    let md = std::fs::read_to_string(d.join("o.md")).expect("md");
    assert!(md.contains("Re-rendered from a saved JSON file"), "{md}");
    // rendering that output again keeps the same statement
    let out = bin()
        .current_dir(&d)
        .args(["--from-json", "o.json", "--json", "o2.json"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(0));
    assert!(std::fs::read_to_string(d.join("o2.json"))
        .expect("json")
        .contains("saved JSON file, re-rendered"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn bad_input_is_exit_2_and_nothing_written() {
    let d = tmp("bad");
    std::fs::write(d.join("in.json"), "{").expect("write");
    let out = bin().current_dir(&d).args(["--from-json", "in.json", "--md", "o.md"]).output().expect("run");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot read JSON in.json: JSONDecodeError"));
    assert!(!d.join("o.md").exists());
    let out = bin().current_dir(&d).output().expect("run");
    assert_eq!(out.status.code(), Some(2)); // nothing to do: the options are missing
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn selftest_option_runs_the_checks() {
    let out = bin().arg("--selftest").output().expect("run");
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    // 141 checks (the Python version's count); on Windows the Unix-only ones (links, named pipes, file locks) are skipped
    let want = format!("{} passed, 0 failed", star_rank::selftest::CHECKS_HERE);
    assert!(text.trim_end().ends_with(&want), "{}", text.lines().last().unwrap_or(""));
}

#[test]
fn help_and_usage_errors() {
    let out = bin().arg("--help").output().expect("run");
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("usage: star_rank"));
    let out = bin().args(["--users", "a", "--search", "b"]).output().expect("run");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not allowed with argument --users"));
}

#[test]
fn empty_file_name_is_refused_and_nothing_is_written() {
    let d = tmp("empty");
    std::fs::write(d.join("in.json"), r#"{"users": [{"login": "a", "stars": 1}]}"#).expect("write");
    for (opt, args) in [("--html", ["--json", "o.json", "--html", ""]), ("--md", ["--json", "o.json", "--md", ""])] {
        let out = bin().current_dir(&d).args(["--from-json", "in.json"]).args(args).output().expect("run");
        assert_eq!(out.status.code(), Some(2), "{opt}");
        assert!(String::from_utf8_lossy(&out.stderr).contains(&format!("{opt} needs a file name")));
        assert!(!d.join("o.json").exists(), "nothing is written when an output name is empty");
    }
    let out = bin().current_dir(&d).args(["--from-json", "", "--json", "o.json"]).output().expect("run");
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn renamed_account_is_counted_once_with_the_later_reading() {
    use star_rank::json::parse;
    use star_rank::selftest::{repo, FakeClient};
    let d = tmp("rename");
    let route = |k: &str, v: &str| (k.to_string(), parse(v).expect("json").0);
    let routes = std::collections::HashMap::from([
        route("/users/old", r#"{"login": "old", "id": 42, "public_repos": 1}"#),
        ("/users/old/repos#1".to_string(), star_rank::json::Value::Arr(vec![repo("a", 7, false, "")])),
        route("/users/new", r#"{"login": "new", "id": 42, "public_repos": 1}"#),
        ("/users/new/repos#1".to_string(), star_rank::json::Value::Arr(vec![repo("a", 9, false, "")])),
    ]);
    let mut fake = FakeClient::new(routes);
    std::fs::write(d.join("u.txt"), "old\nnew\n").expect("write");
    let argv: Vec<String> = [
        "--users",
        d.join("u.txt").to_str().expect("utf8"),
        "--json",
        d.join("o.json").to_str().expect("utf8"),
    ]
    .map(String::from)
    .to_vec();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let rc = star_rank::cli::run(&argv, Some(&mut fake), None, &mut out, &mut err);
    assert_eq!(rc, 0);
    let j = std::fs::read_to_string(d.join("o.json")).expect("json");
    assert!(j.contains("\"login\": \"new\"") && !j.contains("\"login\": \"old\""), "{j}");
    assert!(j.contains("\"stars\": 9"));
    assert!(
        j.contains("\"source\": \"GitHub REST API (public data)\""),
        "a fresh collection keeps the GitHub source text: {j}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// A named pipe that nobody writes to must be refused at once, not opened (opening it would wait for ever).
#[cfg(unix)]
#[test]
fn named_pipe_as_output_is_refused_without_waiting() {
    let d = tmp("fifo");
    std::fs::write(d.join("in.json"), r#"{"users": [{"login": "a", "stars": 1}]}"#).expect("write");
    let fifo = d.join("pipe.md");
    let c = std::ffi::CString::new(fifo.to_str().expect("utf8")).expect("no NUL");
    // SAFETY: a valid C string
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
    let mut child = bin()
        .current_dir(&d)
        .args(["--from-json", "in.json", "--json", "o.json", "--md", "pipe.md"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn");
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().expect("wait") {
            break s;
        }
        if start.elapsed().as_secs() > 20 {
            let _ = child.kill();
            panic!("the program waited on the named pipe");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(status.code(), Some(2));
    let mut err = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().expect("stderr"), &mut err).expect("read");
    assert!(err.contains("not a regular file"), "{err}");
    // a new file that was already created stays empty, and the message names it
    assert_eq!(std::fs::metadata(d.join("o.json")).map(|m| m.len()).ok(), Some(0));
    assert!(err.contains("stay empty: o.json"), "{err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// `--json` without its value, followed by another option written with `=` and a space in the value: the second one is an option (as in
/// Python's argparse), so `--json` lacks its value and nothing is written.
#[test]
fn a_missing_value_is_not_filled_by_the_next_option_with_a_space() {
    let d = tmp("missing_value");
    std::fs::write(d.join("in.json"), r#"{"users": [{"login": "a", "stars": 2}]}"#).expect("write");
    let out = bin()
        .current_dir(&d)
        .args(["--from-json", "in.json", "--json", "--md=rank report.md"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--json: expected one argument"));
    let names: Vec<String> = std::fs::read_dir(&d)
        .expect("dir")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["in.json".to_string()]);
    let _ = std::fs::remove_dir_all(&d);
}

/// A negative number written with full-width digits is a value, not an option (Python's `\d` matches them too).
#[test]
fn a_negative_number_in_full_width_digits_is_a_value() {
    let d = tmp("fullwidth");
    std::fs::write(d.join("in.json"), r#"{"users": [{"login": "a", "stars": 2}]}"#).expect("write");
    let out = bin()
        .current_dir(&d)
        .args(["--from-json", "in.json", "--md", "o.md", "--title", "-\u{ff12}\u{ff10}\u{ff12}\u{ff16}"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(std::fs::read_to_string(d.join("o.md"))
        .expect("md")
        .contains("-\u{ff12}\u{ff10}\u{ff12}\u{ff16}"));
    let _ = std::fs::remove_dir_all(&d);
}

/// A proxy variable in any spelling of its name is read (as Python's urllib does): a value this program cannot use stops the run
/// before anything is sent, never a direct connection (the miss was `Https_Proxy`, which went direct).
#[test]
fn proxy_variable_in_mixed_case_is_used_and_a_bad_one_stops_the_run() {
    let d = tmp("proxyname");
    for name in ["Https_Proxy", "HTTPS_PROXY", "https_proxy"] {
        let mut c = Command::new(env!("CARGO_BIN_EXE_star_rank"));
        for k in [
            "HTTPS_PROXY",
            "https_proxy",
            "HTTP_PROXY",
            "http_proxy",
            "ALL_PROXY",
            "all_proxy",
            "Https_Proxy",
            "GITHUB_TOKEN",
        ] {
            c.env_remove(k);
        }
        c.env(name, "socks5://127.0.0.1:9");
        let out = c.args(["--search", "alice", "--json"]).arg(d.join("o.json")).output().expect("run");
        assert_eq!(out.status.code(), Some(3), "{name}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("ProxyError"),
            "{name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!d.join("o.json").exists(), "{name}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A proxy port that is written but cannot be used (above 65535, or 0) stops the run with `ProxyError` before anything is sent:
/// it must not be read as "no port" and sent to port 80.
#[test]
fn proxy_with_an_unusable_port_stops_the_run() {
    let d = tmp("proxyport");
    for bad in [
        "http://127.0.0.1:99999",
        "127.0.0.1:65536",
        "http://user:pw@127.0.0.1:70000",
        "http://127.0.0.1:0",
    ] {
        let mut c = Command::new(env!("CARGO_BIN_EXE_star_rank"));
        for k in [
            "HTTPS_PROXY",
            "https_proxy",
            "HTTP_PROXY",
            "http_proxy",
            "ALL_PROXY",
            "all_proxy",
            "Https_Proxy",
            "GITHUB_TOKEN",
        ] {
            c.env_remove(k);
        }
        c.env("https_proxy", bad);
        let out = c.args(["--search", "alice", "--json"]).arg(d.join("o.json")).output().expect("run");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{bad}: {err}");
        assert!(err.contains("ProxyError"), "{bad}: {err}");
        assert!(!d.join("o.json").exists(), "{bad}");
    }
    let _ = std::fs::remove_dir_all(&d);
}
