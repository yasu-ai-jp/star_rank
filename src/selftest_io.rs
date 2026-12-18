//! The self test, second part: files, locks, exit codes, the token. (First part: selftest.rs.)
//! 自己検査の後半:ファイル・ロック・終了コード・トークン。
//!
//! 目次: 道具 / part_io(token → main と終了コード → 書き出し → ロック)

use crate::cli::run;
use crate::data::Utc;
use crate::error::Res;
use crate::http::{Api, Client, RawResponse, Transport, API};
use crate::json::{self, Value};
use crate::output::{write_file, write_files, HOOKS};
use crate::selftest::{is_api_err, is_input_err, j, routes_main, FakeClient, T};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::rc::Rc;

// ── 道具 ──────────────────────────────────────────────
type Seen = Rc<RefCell<Vec<(String, Vec<(String, String)>)>>>;

/// A fake network: records each request and answers from a list
struct FakeNet {
    seen: Seen,
    replies: VecDeque<RawResponse>,
}

impl Transport for FakeNet {
    fn get(&mut self, url: &str, headers: &[(String, String)]) -> Result<RawResponse, String> {
        self.seen.borrow_mut().push((url.to_string(), headers.to_vec()));
        self.replies.pop_front().ok_or_else(|| "URLError".to_string())
    }
}

fn reply(status: u16, headers: &[(&str, &str)], body: &str) -> RawResponse {
    RawResponse {
        status,
        headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        body: body.as_bytes().to_vec(),
    }
}

type Slept = Rc<RefCell<Vec<f64>>>;

fn client_with(token: Option<&str>, wait: f64, replies: Vec<RawResponse>) -> (Client, Seen, Slept) {
    let seen: Seen = Rc::new(RefCell::new(Vec::new()));
    let slept: Slept = Rc::new(RefCell::new(Vec::new()));
    let s2 = slept.clone();
    let c = Client::with_transport(
        token.map(String::from),
        wait,
        API,
        Box::new(FakeNet {
            seen: seen.clone(),
            replies: replies.into(),
        }),
        Box::new(move |x| s2.borrow_mut().push(x)),
    );
    (c, seen, slept)
}

fn rc_of(args: &[&str], client: Option<&mut dyn Api>, now: Option<Utc>) -> i32 {
    let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    run(&argv, client, now, &mut out, &mut err)
}

/// A folder that only the user can use (mode 0700 on Unix, like Python's mkdtemp); created exclusively, no parent is made
fn make_private_dir(d: &std::path::Path) -> std::io::Result<()> {
    let mut b = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(d)
}

/// A new folder just for this run, made (exclusively) inside the system's temporary folder, which must already exist as a folder.
/// No parent folder is created: a missing or unusable temporary folder is an error of the self test, not a reason to make one.
fn tmp_dir() -> Result<std::path::PathBuf, String> {
    use std::hash::{BuildHasher, Hasher};
    let base = std::env::temp_dir();
    if !base.is_dir() {
        return Err(format!(
            "the temporary folder {} does not exist or is not a folder (on Unix the folder named by TMPDIR; on Windows TMP, else TEMP)",
            base.display()
        ));
    }
    let r = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let d = base.join(format!("star_rank_test_{}_{:x}", std::process::id(), r));
    make_private_dir(&d).map_err(|e| format!("cannot make a folder in {}: {}", base.display(), crate::error::io_name(&e)))?;
    Ok(d)
}

fn set_hooks(f: impl FnOnce(&mut crate::output::Hooks)) {
    HOOKS.with(|h| f(&mut h.borrow_mut()));
}

fn clear_hooks() {
    set_hooks(|h| *h = Default::default());
}

fn read(p: &str) -> String {
    fs::read_to_string(p).unwrap_or_default()
}

fn exists(p: &str) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// no temporary file of this program is left in the folder; a folder that cannot be read counts as "left something" (never as clean)
fn no_leftovers(dir: &str) -> bool {
    match fs::read_dir(dir) {
        Ok(d) => !d.flatten().any(|e| e.file_name().to_string_lossy().starts_with(".star_rank_")),
        Err(_) => false,
    }
}

fn outcome<X>(r: Res<X>) -> (bool, String) {
    match r {
        Ok(_) => (false, String::new()),
        Err(e) => (is_input_err::<X>(&Err(e.clone())), e.to_string()),
    }
}

#[cfg(unix)]
mod unix_only {
    use std::fs::File;
    use std::os::unix::io::AsRawFd;

    /// take the lock as "another run" would (this file stays locked while the File is alive);
    /// `None` when the file cannot be opened or the folder cannot lock (some network volumes): the check then counts as failed, the run goes on
    pub fn hold_lock(path: &str) -> Option<File> {
        let f = std::fs::OpenOptions::new().write(true).open(path).ok()?;
        // SAFETY: flock on a file descriptor owned by `f`
        let rc = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) };
        (rc == 0).then_some(f)
    }

    pub fn mkfifo(path: &str) -> bool {
        let c = std::ffi::CString::new(path).expect("no NUL in the path");
        // SAFETY: a valid C string
        unsafe { libc::mkfifo(c.as_ptr(), 0o644) == 0 }
    }
}

// ── part_io ───────────────────────────────────────────
pub fn part_io(t: &mut T) {
    let routes = routes_main;
    let now = Some(Utc::new(2026, 1, 2, 3, 4, 5));
    clear_hooks();

    // token handling / トークンの扱い
    let limited = || vec![reply(403, &[("X-RateLimit-Remaining", "0")], "")];
    let (mut cl, seen, _) = client_with(Some("dummy-1"), 0.0, limited());
    let msg = cl
        .get("/users/alice", &[("page", "1".to_string())])
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    let s0 = seen.borrow()[0].clone();
    let auth = |h: &[(String, String)]| h.iter().find(|(k, _)| k == "Authorization").map(|(_, v)| v.clone());
    t.t(
        "token goes only in the Authorization header to api.github.com",
        auth(&s0.1).as_deref() == Some("Bearer dummy-1") && s0.0.starts_with(&format!("{API}/")),
    );
    t.t(
        "rate limit -> ApiError without the token in the message",
        msg.contains("rate limit") && !msg.contains("dummy-1"),
    );
    let (mut cl2, seen2, _) = client_with(None, 0.0, limited());
    let _ = cl2.get("/users/alice", &[]);
    t.t("no token -> no Authorization header", auth(&seen2.borrow()[0].1).is_none());
    let redirect_to = |loc: &str| {
        let (mut c, seen, _) = client_with(None, 0.0, vec![reply(301, &[("Location", loc)], ""), reply(200, &[], "{}")]);
        let r = c.get("/users/x", &[]);
        let n = seen.borrow().len();
        let second = seen.borrow().get(1).map(|s| s.0.clone());
        (r, n, second)
    };
    let (r, n, _) = redirect_to("https://example.com/steal");
    t.t("redirect to another host is refused", is_api_err(&r) && n == 1);
    let (r, _, second) = redirect_to(&format!("{API}/user/1"));
    t.t(
        "redirect inside api.github.com is followed",
        r.is_ok() && second.as_deref() == Some(&format!("{API}/user/1")),
    );
    let (r, n, _) = redirect_to("https://api.github.com.example.com/x");
    t.t("look-alike host is refused", is_api_err(&r) && n == 1);

    // main: files, exit codes / 本体:ファイルと終了コード
    let tmp = match tmp_dir() {
        Ok(d) => d,
        Err(m) => {
            t.t(format!("a temporary folder for the self test: {m}"), false);
            return;
        }
    };
    let tp = |n: &str| tmp.join(n).to_string_lossy().into_owned();
    let tmp_s = tmp.to_string_lossy().into_owned();
    let uf = tp("users.txt");
    fs::write(&uf, "alice\nbob\nghost\n").ok();
    let (outj, outh, outm) = (tp("r.json"), tp("r.html"), tp("r.md"));
    let rc = rc_of(
        &["--users", &uf, "--json", &outj, "--html", &outh, "--md", &outm],
        Some(&mut FakeClient::new(routes())),
        now,
    );
    t.t(
        "main: exit 1 when a login is not found, files still written",
        rc == 1 && [&outj, &outh, &outm].iter().all(|p| exists(p)),
    );
    let jd = json::parse(&read(&outj)).map(|x| x.0).unwrap_or(Value::Null);
    let logins: Vec<String> = jd
        .get("users")
        .and_then(Value::as_arr)
        .map(|u| u.iter().filter_map(|r| r.get("login").and_then(Value::as_str).map(String::from)).collect())
        .unwrap_or_default();
    let miss: Vec<&str> = jd
        .get("missing")
        .and_then(Value::as_arr)
        .map(|u| u.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    t.t("main: JSON has 2 ranked users and 1 missing", logins == ["Bob", "alice"] && miss == ["ghost"]);
    let o2 = tp("r2.html");
    let rc = rc_of(&["--from-json", &outj, "--html", &o2], None, None);
    // the page is the same except for the source sentence, which says that the values come from a saved file (the Python version did not)
    let again = read(&o2).replace(
        "Source: a saved JSON file, re-rendered (the values are not checked against GitHub).",
        "Source: GitHub REST API.",
    );
    t.t(
        "main: --from-json gives exit 0 and the same page (except the source sentence, which names the saved file)",
        rc == 0 && again == read(&outh) && read(&o2).contains("a saved JSON file, re-rendered"),
    );
    let o3 = tp("r3.json");
    let mut failing = FakeClient::new(routes());
    failing.fail = Some("/users/bob".into());
    let rc = rc_of(&["--users", &uf, "--json", &o3], Some(&mut failing), now);
    t.t("main: API error -> exit 3 and nothing written", rc == 3 && !exists(&o3));
    let rc = rc_of(&["--users", &uf], Some(&mut FakeClient::new(routes())), None);
    t.t("main: no output option -> exit 2", rc == 2);
    let nodir = tp("no_such_dir");
    let rc = rc_of(
        &["--users", &uf, "--json", &format!("{nodir}/x.json")],
        Some(&mut FakeClient::new(routes())),
        None,
    );
    t.t("main: missing output folder -> exit 2 (no folder is made)", rc == 2 && !exists(&nodir));
    let target = tp("target.txt");
    fs::write(&target, "keep").ok();
    let link = tp("link.json");
    #[cfg(unix)]
    {
        if std::os::unix::fs::symlink(&target, &link).is_ok() {
            let rc = rc_of(&["--from-json", &outj, "--json", &link], None, None);
            t.t_unix("main: refuses to write through a symbolic link", rc == 2 && read(&target) == "keep");
        } else {
            // a check that cannot run is not a pass: the temporary folder must be able to hold links (set TMPDIR / TEMP to one that can)
            t.t_unix(
                "main: refuses to write through a symbolic link (the temporary folder cannot hold symbolic links)",
                false,
            );
        }
    }
    #[cfg(not(unix))]
    {
        let _ = &link;
        t.note("SKIP symbolic link test (cannot create links here)");
    }
    let rc = rc_of(&["--from-json", &outj, "--json", &outh, "--html", &outh], None, None);
    t.t("main: the same output twice -> exit 2", rc == 2);
    let rc = rc_of(&["--from-json", &outj, "--html", &outj], None, None);
    t.t(
        "main: output = input -> exit 2, input kept",
        rc == 2
            && json::parse(&read(&outj))
                .ok()
                .and_then(|x| x.0.get("users").and_then(Value::as_arr).map(|u| !u.is_empty()))
                == Some(true),
    );
    let bf = tp("bad.txt");
    fs::write(&bf, b"\xff\xfe\x00bad").ok();
    let rc = rc_of(&["--users", &bf, "--json", &tp("b.json")], Some(&mut FakeClient::new(routes())), None);
    t.t("main: unreadable users file -> exit 2", rc == 2);
    let mj = tp("m.json");
    for extra in [["--max", "0"], ["--max", "1001"], ["--wait", "nan"], ["--wait", "inf"], ["--wait", "-1"]] {
        let mut args = vec!["--search", "q", "--json", mj.as_str()];
        args.extend(extra);
        let rc = rc_of(&args, Some(&mut FakeClient::new(routes())), None);
        t.t(format!("main: {} -> exit 2", extra.join(" ")), rc == 2 && !exists(&mj));
    }
    let rc = rc_of(&["--from-json", &outj, "--json", &tp("case.json"), "--html", &tp("CASE.json")], None, None);
    t.t("main: outputs that differ only in case -> exit 2", rc == 2);
    let base = std::path::Path::new(&outj)
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let upper = if base.to_uppercase() != base { outj.to_uppercase() } else { outj.clone() };
    let rc = rc_of(&["--from-json", &outj, "--html", &upper], None, None);
    t.t("main: output = input with other case -> exit 2", rc == 2);
    let rc = rc_of(&["--from-json", &outj, "--prev", &outj, "--html", &tp("p.html")], None, None);
    t.t("main: --prev with --from-json -> exit 2", rc == 2);
    let nj = tp("null.json");
    fs::write(&nj, "null").ok();
    let rc = rc_of(
        &["--users", &uf, "--prev", &nj, "--json", &tp("n2.json")],
        Some(&mut FakeClient::new(routes())),
        None,
    );
    t.t("main: --prev with a JSON null -> exit 2", rc == 2);
    let rc = rc_of(
        &["--from-json", &outj, "--json", &tp("\u{304c}.out"), "--html", &tp("\u{304b}\u{3099}.out")],
        None,
        None,
    );
    t.t("main: the same name in two Unicode forms -> exit 2", rc == 2);
    let sj = tp("sur.json");
    fs::write(&sj, r#"{"users": [{"login": "ok", "stars": 1, "name": "\ud800"}]}"#).ok();
    let rc = rc_of(&["--from-json", &sj, "--html", &tp("sur.html")], None, None);
    t.t("main: text that cannot be UTF-8 -> exit 2", rc == 2);
    let wj = tp("w.json");
    let _ = write_file(&wj, "x", &[]);
    let w2 = tp("w2.json");
    set_hooks(|h| h.fail_write = true);
    let (ok_kind, m) = outcome(write_file(&w2, "y", &[]));
    clear_hooks();
    t.t(
        "write error on a new file -> InputError that names the incomplete file",
        ok_kind && m.contains("incomplete file may remain") && m.contains(&w2),
    );
    let _ = fs::remove_file(&w2);
    fs::write(&w2, "someone else's").ok();
    set_hooks(|h| h.hide_lstat = Some(w2.clone()));
    let r = write_file(&w2, "mine", &[]);
    clear_hooks();
    t.t(
        "a file that appears while writing is not replaced",
        is_input_err(&r) && read(&w2) == "someone else's",
    );
    #[cfg(unix)]
    let ino = |p: &str| std::os::unix::fs::MetadataExt::ino(&fs::metadata(p).expect("metadata"));
    #[cfg(unix)]
    let ino0 = ino(&wj);
    let _ = write_file(&wj, "yy", &[]);
    #[cfg(unix)]
    let same_inode = ino(&wj) == ino0;
    #[cfg(not(unix))]
    let same_inode = true;
    t.t(
        "an existing file is overwritten in place (same file: permissions, owner, ACL, links stay)",
        read(&wj) == "yy" && same_inode,
    );
    // Python cannot encode a lone surrogate; here it can only come in through a JSON file, and the run must stop before anything is cut
    let rc = rc_of(&["--from-json", &sj, "--json", &wj], None, None);
    t.t("text that cannot be UTF-8 -> InputError, old file kept", rc == 2 && read(&wj) == "yy");
    #[cfg(unix)]
    {
        let fifo = tp("pipe.html");
        if unix_only::mkfifo(&fifo) {
            let r = write_file(&fifo, "x", &[]);
            let still = fs::symlink_metadata(&fifo)
                .map(|m| std::os::unix::fs::FileTypeExt::is_fifo(&m.file_type()))
                .unwrap_or(false);
            t.t_unix("a named pipe as the output -> refused", is_input_err(&r) && still);
        } else {
            t.t_unix("a named pipe as the output -> refused (the temporary folder cannot hold named pipes)", false);
        }
        let (real_sub, real_out) = (tp("real/sub"), tp("real/out"));
        let linked = fs::create_dir_all(&real_sub).is_ok() && std::os::unix::fs::symlink(&real_sub, tp("lnk")).is_ok() && fs::create_dir_all(&real_out).is_ok();
        if linked {
            let _ = write_file(&format!("{}/lnk/../out/r.html", tmp_s), "x", &[]);
            t.t_unix(
                "'link/..' in the output path is resolved by the operating system",
                std::path::Path::new(&tp("real/out/r.html")).is_file(),
            );
        } else {
            t.t_unix(
                "'link/..' in the output path is resolved by the operating system (the temporary folder cannot hold links)",
                false,
            );
        }
    }
    // a hand-edited total: the three formats must show the same ranks (they are all written from the checked data)
    let ej = tp("edit.json");
    fs::write(
        &ej,
        r#"{"users": [{"login": "x", "stars": 2, "rank": 1}, {"login": "y", "stars": 6, "rank": 2}]}"#,
    )
    .ok();
    let (ej2, eh, em) = (tp("edit2.json"), tp("edit.html"), tp("edit.md"));
    let rc = rc_of(&["--from-json", &ej, "--json", &ej2, "--html", &eh, "--md", &em], None, None);
    let order: Vec<(String, i128)> = json::parse(&read(&ej2))
        .ok()
        .and_then(|x| {
            x.0.get("users").and_then(Value::as_arr).map(|u| {
                u.iter()
                    .map(|r| {
                        (
                            r.get("login").and_then(Value::as_str).unwrap_or("").to_string(),
                            r.get("rank").and_then(Value::as_int).unwrap_or(-1),
                        )
                    })
                    .collect()
            })
        })
        .unwrap_or_default();
    let md_text = read(&em);
    t.t(
        "main: --from-json writes the same ranks in JSON and Markdown",
        rc == 0 && order == [("y".to_string(), 1), ("x".to_string(), 2)] && md_text.find("[y]") < md_text.find("[x]") && md_text.contains("[y]"),
    );
    let (bomj, bomu) = (tp("bom.json"), tp("bom.txt"));
    fs::write(&bomj, b"\xef\xbb\xbf{\"users\": [{\"login\": \"ok\", \"stars\": 1}]}").ok();
    fs::write(&bomu, b"\xef\xbb\xbfalice\r\n").ok();
    let rc1 = rc_of(&["--from-json", &bomj, "--md", &tp("bom.md")], None, None);
    let rc2 = rc_of(&["--users", &bomu, "--json", &tp("bom2.json")], Some(&mut FakeClient::new(routes())), None);
    t.t("main: a UTF-8 BOM in the JSON and in the logins file is fine", rc1 == 0 && rc2 == 0);
    let deep = tp("deep.json");
    fs::write(&deep, "[".repeat(5000) + &"]".repeat(5000)).ok();
    let rc = rc_of(&["--from-json", &deep, "--md", &tp("deep.md")], None, None);
    t.t("main: a very deeply nested JSON -> exit 2", rc == 2);
    let badp = tp("badprev.json");
    fs::write(&badp, r#"{"users": [{"login": "alice", "stars": "x"}]}"#).ok();
    let mut spy = FakeClient::new(routes());
    let rc = rc_of(&["--users", &uf, "--prev", &badp, "--json", &tp("bp.json")], Some(&mut spy), None);
    t.t("main: an invalid --prev is refused before any request", rc == 2 && spy.calls.is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let pf = tp("perm.html");
        let _ = write_file(&pf, "a", &[]);
        let _ = fs::set_permissions(&pf, fs::Permissions::from_mode(0o644));
        let _ = write_file(&pf, "b", &[]);
        t.t_unix(
            "write: an overwritten file keeps its permission bits",
            fs::metadata(&pf).ok().map(|m| m.permissions().mode() & 0o7777) == Some(0o644),
        );

        let lk = tp("locked.json");
        let _ = write_file(&lk, "x", &[]);
        let held = unix_only::hold_lock(&lk);
        let (ok_kind, m) = outcome(write_file(&lk, "y", &[]));
        let locked = held.is_some();
        drop(held);
        t.t_unix(
            "another run writing the same file at once -> InputError, file untouched",
            locked && ok_kind && m.contains("another process") && read(&lk) == "x",
        );
    }
    let (mut cl3, _, _) = client_with(None, 0.0, vec![reply(429, &[("X-RateLimit-Remaining", "57"), ("Retry-After", "60")], "")]);
    t.t(
        "HTTP 429 with Retry-After -> ApiError that says how long to wait",
        cl3.get("/users/x", &[]).err().is_some_and(|e| e.to_string().contains("60 seconds")),
    );
    #[cfg(unix)]
    {
        set_hooks(|h| h.flock = Some(Box::new(|_| Some(Err(io::Error::from_raw_os_error(libc::EAGAIN))))));
        let (ok_kind, m) = outcome(write_file(&tp("newlocked.json"), "x", &[]));
        clear_hooks();
        t.t_unix(
            "a new file whose lock another run holds -> InputError",
            ok_kind && m.contains("another process"),
        );

        let (m1, m2) = (tp("m1.json"), tp("m2.json"));
        let _ = write_file(&m1, "one", &[]);
        let _ = write_file(&m2, "two", &[]);
        let held = unix_only::hold_lock(&m2);
        let r = write_files(&[(m1.clone(), "ONE".to_string()), (m2.clone(), "TWO".to_string())], &[]);
        let locked = held.is_some();
        drop(held);
        t.t_unix(
            "several outputs: one of them locked by another run -> nothing is cut or written",
            locked && is_input_err(&r) && read(&m1) == "one" && read(&m2) == "two",
        );
    }
    let pj = tp("prevbad.json");
    fs::write(
        &pj,
        r#"{"users": [{"login": "alice", "stars": 70, "repos_counted": 1, "top_repo": {"name": "r", "stars": 7}}]}"#,
    )
    .ok();
    let rc = rc_of(
        &["--users", &uf, "--prev", &pj, "--json", &tp("pb.json")],
        Some(&mut FakeClient::new(routes())),
        None,
    );
    t.t("main: a --prev whose rows contradict themselves -> exit 2", rc == 2);
    for (label, bad) in [
        (
            "lower bound with public_repos 0",
            r#"{"login": "x", "stars": 0, "truncated": true, "public_repos": 0}"#,
        ),
        (
            "lower bound that counts all public repositories",
            r#"{"login": "x", "stars": 14, "truncated": true, "public_repos": 2, "top_repo": {"name": "r", "stars": 7}}"#,
        ),
    ] {
        t.t(
            format!("edited JSON: {label} -> refused"),
            is_input_err(&crate::data::validate_data(&j(&format!(r#"{{"users": [{bad}]}}"#)))),
        );
    }
    let (mut cl4, _, slept) = client_with(
        Some("t"),
        2.0,
        vec![reply(301, &[("Location", &format!("{API}/b"))], ""), reply(200, &[], "{}")],
    );
    let _ = cl4.get("/a", &[]);
    t.t("--wait also holds back the request after a redirect", *slept.borrow() == [2.0]);
    #[cfg(unix)]
    {
        let nf = tp("newfile_race.json");
        let nf2 = nf.clone();
        // another run wrote into the file between the create and the lock
        set_hooks(|h| {
            h.flock = Some(Box::new(move |_| {
                use io::Write;
                if let Ok(mut other) = fs::OpenOptions::new().append(true).open(&nf2) {
                    let _ = other.write_all("LONG TEXT FROM ANOTHER RUN ".repeat(5).as_bytes());
                }
                None
            }))
        });
        let _ = write_file(&nf, "short", &[]);
        clear_hooks();
        t.t_unix(
            "a new file: what another run wrote between create and lock is cut off first",
            read(&nf) == "short",
        );
        set_hooks(|h| h.flock = Some(Box::new(|_| Some(Err(io::Error::from_raw_os_error(libc::ENOLCK))))));
        let _ = write_file(&tp("nolock.json"), "ok", &[]);
        clear_hooks();
        t.t_unix(
            "a file system without locks: written anyway",
            std::path::Path::new(&tp("nolock.json")).is_file(),
        );
    }
    t.t(
        "edited JSON: positive stars but nothing could have been counted -> refused",
        is_input_err(&crate::data::validate_data(&j(
            r#"{"users": [{"login": "x", "stars": 7, "truncated": true, "public_repos": 1}]}"#,
        ))),
    );
    #[cfg(unix)]
    {
        let nlk = tp("nolock_existing.json");
        let _ = write_file(&nlk, "before", &[]);
        set_hooks(|h| h.flock = Some(Box::new(|_| Some(Err(io::Error::from_raw_os_error(libc::ENOTSUP))))));
        let (ok_kind, _) = outcome(write_file(&nlk, "after", &[]));
        clear_hooks();
        t.t_unix(
            "no locks on the file system: an existing file is not touched (input error, old text kept, nothing left over)",
            ok_kind && read(&nlk) == "before" && no_leftovers(&tmp_s),
        );
    }
    for (label, bad) in [
        (
            "top repository with a count that cannot hold one",
            r#"{"login": "x", "stars": 0, "truncated": true, "public_repos": 1, "top_repo": {"name": "r", "stars": 0}}"#,
        ),
        (
            "stars but a top repository without stars",
            r#"{"login": "x", "stars": 7, "top_repo": {"name": "r", "stars": 0}}"#,
        ),
    ] {
        t.t(
            format!("edited JSON: {label} -> refused"),
            is_input_err(&crate::data::validate_data(&j(&format!(r#"{{"users": [{bad}]}}"#)))),
        );
    }
    t.t(
        "edited JSON: an account both in users and in missing -> refused",
        is_input_err(&crate::data::validate_data(&j(
            r#"{"users": [{"login": "alice", "stars": 1}], "missing": ["ALICE"]}"#,
        ))),
    );
    t.t(
        "edited JSON: missing logins in another case are one",
        crate::data::validate_data(&j(r#"{"users": [{"login": "alice", "stars": 1}], "missing": ["Bob", "bob"]}"#))
            .map(|d| d.missing)
            .ok()
            .as_deref()
            == Some(&["Bob".to_string()][..]),
    );
    t.t(
        "edited JSON: a date in a wrong form is refused, not dropped",
        is_input_err(&crate::data::validate_data(&j(
            r#"{"generated_at": "2026-2-30T12:00:00Z", "users": [{"login": "x", "stars": 1}]}"#,
        ))),
    );
    t.t(
        "edited JSON: a date that does not exist -> refused",
        is_input_err(&crate::data::validate_data(&j(
            r#"{"generated_at": "2026-02-30T12:00:00Z", "users": [{"login": "x", "stars": 1}]}"#,
        ))),
    );
    let inp = tp("inp.json");
    fs::write(&inp, r#"{"users": []}"#).ok();
    let hl = tp("hl.html");
    let _ = write_file(&hl, "x", &[]);
    let _ = fs::remove_file(&hl);
    if fs::hard_link(&inp, &hl).is_ok() {
        let r = write_file(&hl, "overwritten", std::slice::from_ref(&inp));
        t.t(
            "an output that is a hard link of an input is never written",
            is_input_err(&r) && read(&inp) == r#"{"users": []}"#,
        );
    } else {
        t.t(
            "an output that is a hard link of an input is never written (the temporary folder cannot hold hard links)",
            false,
        );
    }
    let (mut cl5, _, _) = client_with(None, 0.0, vec![reply(429, &[("X-RateLimit-Remaining", "0"), ("Retry-After", "31")], "")]);
    t.t(
        "HTTP 429 with remaining 0 and Retry-After -> the wait is shown",
        cl5.get("/users/x", &[]).err().is_some_and(|e| e.to_string().contains("31 seconds")),
    );
    let dk = tp("dupkey.json");
    fs::write(&dk, r#"{"users": [{"login": "x", "stars": 5, "stars": 9}]}"#).ok();
    let rc = rc_of(&["--from-json", &dk, "--md", &tp("dk.md")], None, None);
    t.t("main: a key repeated in the JSON -> exit 2", rc == 2);
    let rn = HashMap::from([
        ("/users/old".to_string(), j(r#"{"login": "new", "id": 42, "public_repos": 1}"#)),
        ("/users/old/repos#1".to_string(), Value::Arr(vec![crate::selftest::repo("a", 7, false, "")])),
        ("/users/new".to_string(), j(r#"{"login": "new", "id": 42, "public_repos": 1}"#)),
        ("/users/new/repos#1".to_string(), Value::Arr(vec![crate::selftest::repo("a", 7, false, "")])),
    ]);
    let rf = tp("rn.txt");
    fs::write(&rf, "old\nnew\n").ok();
    let rnj = tp("rn.json");
    let rc = rc_of(&["--users", &rf, "--json", &rnj], Some(&mut FakeClient::new(rn)), None);
    let n_users = json::parse(&read(&rnj))
        .ok()
        .and_then(|x| x.0.get("users").and_then(Value::as_arr).map(Vec::len));
    t.t("main: one account under its old and new name is counted once", rc == 0 && n_users == Some(1));
    let amp = crate::render::render_md(&j(r#"{"users": [{"login": "x", "stars": 1, "name": "&copy;"}]}"#), "GitHub star ranking").unwrap_or_default();
    t.t("Markdown: & is escaped (so &copy; stays text)", amp.contains("\\&copy;"));
    t.t("main: no temporary files left", no_leftovers(&tmp_s));
    clear_hooks();
    if let Err(e) = fs::remove_dir_all(&tmp) {
        // not a failed check, but never silent: the user is told where the data of the self test stayed
        t.note(&format!(
            "note: the folder of the self test could not be removed ({}): {}",
            crate::error::io_name(&e),
            tmp.display()
        ));
    }
}

use std::collections::HashMap;

#[cfg(all(test, unix))]
mod lock_tests {
    use super::unix_only::hold_lock;

    /// a lock that cannot be taken is `None` (the self test then counts the check as failed and goes on), never a panic
    #[test]
    fn hold_lock_gives_none_when_it_cannot_lock() {
        let d = std::env::temp_dir().join(format!("star_rank_lock_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let f = d.join("f");
        std::fs::write(&f, "x").expect("write");
        assert!(hold_lock(&f.to_string_lossy()).is_some());
        // a folder cannot be opened for writing, and a missing file cannot be opened at all
        assert!(hold_lock(&d.to_string_lossy()).is_none());
        assert!(hold_lock(&d.join("nothing").to_string_lossy()).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
