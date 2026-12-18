//! `star_rank --selftest`: the offline self test (no connection to GitHub; a fake takes its place). Every check prints PASS or FAIL;
//! the exit code is 0 when all pass. `tests/selftest.rs` runs the same checks under `cargo test`.
//! 通信しない自己検査。GitHub の代わりに偽物を使う。`cargo test` からも tests/selftest.rs 経由で同じ物が走る。
//!
//! 目次: 道具(T・偽の口) / run / 集計・検査・描画の検査(part_logic)。ファイルと終了コードの検査は selftest_io.rs

use crate::collect::{collect_user, search_users};
use crate::data::{build_data, check_login, parse_users, rank, validate_data, Row, Utc};
use crate::error::{Error, Res};
use crate::http::Api;
use crate::json::{self, Value};
use crate::pytext::py_repr;
use crate::render::{render_html, render_md};
use std::cell::Cell;
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;

// ── 道具 ──────────────────────────────────────────────
/// Counts PASS and FAIL and prints each line
pub struct T<'a> {
    pub ok: u32,
    pub ng: u32,
    /// how many of the checks that ran are Unix-only (links, named pipes, file locks); on Windows they are skipped
    pub unix_only: u32,
    out: &'a mut dyn Write,
}

impl<'a> T<'a> {
    pub fn new(out: &'a mut dyn Write) -> T<'a> {
        T {
            ok: 0,
            ng: 0,
            unix_only: 0,
            out,
        }
    }
    pub fn t(&mut self, label: impl AsRef<str>, cond: bool) {
        if cond {
            self.ok += 1;
        } else {
            self.ng += 1;
        }
        let _ = writeln!(self.out, "{}{}", if cond { "PASS " } else { "FAIL " }, label.as_ref());
    }
    /// A check that needs Unix (links, named pipes, file locks); it is counted apart so that a Windows run can say what it skipped
    pub fn t_unix(&mut self, label: impl AsRef<str>, cond: bool) {
        self.unix_only += 1;
        self.t(label, cond);
    }
    pub fn note(&mut self, line: &str) {
        let _ = writeln!(self.out, "{line}");
    }
}

/// JSON text -> Value (for the cases written as text)
pub fn j(text: &str) -> Value {
    json::parse(text).expect("the self test's own JSON").0
}

pub fn is_input_err<X>(r: &Res<X>) -> bool {
    matches!(r, Err(Error::Input(_)))
}

pub fn is_api_err<X>(r: &Res<X>) -> bool {
    matches!(r, Err(Error::Api(_)))
}

/// `_repo(name, stars, fork, desc)`
pub fn repo(name: &str, stars: i128, fork: bool, desc: &str) -> Value {
    json::obj(vec![
        ("name", json::s(name)),
        ("stargazers_count", json::n(stars)),
        ("fork", Value::Bool(fork)),
        ("description", json::s(desc)),
    ])
}

/// `dict(_repo(...), id=...)` and optionally an owner id
pub fn repo_id(name: &str, stars: i128, id: i128, owner: Option<i128>) -> Value {
    let mut v = repo(name, stars, false, "");
    if let Value::Obj(items) = &mut v {
        items.push(("id".into(), json::n(id)));
        if let Some(o) = owner {
            items.push(("owner".into(), json::obj(vec![("id", json::n(o))])));
        }
    }
    v
}

pub fn page_of(params: &[(&str, String)]) -> usize {
    params.iter().find(|(k, _)| *k == "page").and_then(|(_, v)| v.parse().ok()).unwrap_or(1)
}

/// `allr[(page-1)*100 : page*100]`
pub fn slice_page(all: &[Value], page: usize) -> Value {
    let a = ((page - 1) * 100).min(all.len());
    let b = (page * 100).min(all.len());
    Value::Arr(all[a..b].to_vec())
}

/// A fake GitHub with fixed answers (`_FakeClient`)
pub struct FakeClient {
    pub routes: HashMap<String, Value>,
    pub fail: Option<String>,
    pub calls: Vec<(String, Vec<(String, String)>)>,
}

impl FakeClient {
    pub fn new(routes: HashMap<String, Value>) -> FakeClient {
        FakeClient {
            routes,
            fail: None,
            calls: Vec::new(),
        }
    }
}

impl Api for FakeClient {
    fn get(&mut self, path: &str, params: &[(&str, String)]) -> Res<Option<Value>> {
        self.calls
            .push((path.to_string(), params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()));
        if self.fail.as_deref().is_some_and(|f| path.contains(f)) {
            return Err(Error::Api("GitHub rate limit reached. Set GITHUB_TOKEN or try later.".into()));
        }
        let has_page = params.iter().any(|(k, _)| *k == "page");
        let key = if has_page && path.contains("/repos") {
            format!("{path}#{}", page_of(params))
        } else {
            path.to_string()
        };
        Ok(self.routes.get(&key).or_else(|| self.routes.get(path)).cloned())
    }
}

/// A fake whose answers come from a function (the small classes of the Python self test)
pub struct FnApi<F: FnMut(&str, &[(&str, String)]) -> Res<Option<Value>>>(pub F);

impl<F: FnMut(&str, &[(&str, String)]) -> Res<Option<Value>>> Api for FnApi<F> {
    fn get(&mut self, path: &str, params: &[(&str, String)]) -> Res<Option<Value>> {
        (self.0)(path, params)
    }
}

pub fn routes_main() -> HashMap<String, Value> {
    let big: Vec<Value> = (0..100).map(|i| repo(&format!("r{i:03}"), 1, false, "")).collect();
    let q: Vec<Value> = (0..100).map(|i| repo(&format!("q{i:03}"), 1, false, "")).collect();
    let mut m: HashMap<String, Value> = HashMap::new();
    let mut put = |k: &str, v: Value| {
        m.insert(k.to_string(), v);
    };
    put(
        "/users/alice",
        j(r#"{"login": "alice", "name": "Alice <script>alert(1)</script>", "followers": 10, "public_repos": 3}"#),
    );
    put(
        "/users/alice/repos#1",
        Value::Arr(vec![
            repo("tool", 50, false, "a | b <b>x</b>"),
            repo("forked", 999, true, ""),
            repo("site", 5, false, ""),
        ]),
    );
    put("/users/bob", j(r#"{"login": "Bob", "name": "", "followers": 3, "type": "Organization"}"#));
    put("/users/Bob/repos#1", Value::Arr(big.clone()));
    put("/users/Bob/repos#2", Value::Arr(vec![repo("z", 5, false, "")]));
    put("/users/carol", j(r#"{"login": "carol", "followers": 1}"#));
    put("/users/carol/repos#1", Value::Arr(vec![repo("c", 55, false, "")]));
    put("/users/dave", j(r#"{"login": "dave"}"#));
    put("/users/dave/repos#1", Value::Arr(big.clone()));
    put("/users/dave/repos#2", Value::Arr(q));
    put("/users/dave/repos#3", Value::Arr(vec![repo("x", 1, false, "")]));
    put("/users/erin", j(r#"{"login": "erin"}"#));
    put("/users/erin/repos#1", Value::Arr(big));
    put("/users/erin/repos#2", Value::Arr(vec![]));
    put("/users/gone", j(r#"{"login": "gone"}"#));
    put(
        "/search/users",
        j(r#"{"items": [{"login": "alice"}, {"login": "bad login"}, {"login": "ALICE"}, {"login": "bob"}]}"#),
    );
    m
}

// ── run ───────────────────────────────────────────────
/// Run every check. Returns the exit code (0 = all passed).
pub fn run(out: &mut dyn Write) -> i32 {
    let mut t = T::new(out);
    part_logic(&mut t);
    crate::selftest_io::part_io(&mut t);
    let (ok, mut ng) = (t.ok, t.ng);
    // a check that was left out must not go unnoticed: the number that ran has to be the number there should be
    if ok + ng != CHECKS_HERE {
        let _ = writeln!(out, "FAIL the number of checks that ran is {} but should be {CHECKS_HERE}", ok + ng);
        ng += 1;
    }
    let _ = writeln!(out, "\n{ok} passed, {ng} failed");
    i32::from(ng != 0)
}

/// The number of checks in all (the Python version's 141) and how many of them are Unix-only
pub const CHECKS_ALL: u32 = 141;
pub const CHECKS_UNIX_ONLY: u32 = 10;

/// What a full run must report on this system: all checks on Unix, all but the Unix-only ones elsewhere
pub const CHECKS_HERE: u32 = if cfg!(unix) { CHECKS_ALL } else { CHECKS_ALL - CHECKS_UNIX_ONLY };

/// Same as `run` but returns (passed, failed, Unix-only checks that ran)
pub fn run_counts(out: &mut dyn Write) -> (u32, u32, u32) {
    let mut t = T::new(out);
    part_logic(&mut t);
    crate::selftest_io::part_io(&mut t);
    (t.ok, t.ng, t.unix_only)
}

fn refused(v: &Value) -> bool {
    is_input_err(&validate_data(v))
}

fn users_of(rows: &[Row]) -> Vec<String> {
    rows.iter().map(|r| r.login.clone()).collect()
}

// ── 集計・検査・描画の検査 ────────────────────────────
fn part_logic(t: &mut T) {
    let mut err_sink: Vec<u8> = Vec::new();
    let mut c = FakeClient::new(routes_main());

    let a = collect_user(&mut c, "alice", 10).unwrap().unwrap();
    t.t("forks are excluded from the total", a.stars == 55 && a.repos_counted == Some(2));
    t.t(
        "top repository is the most starred own repo",
        a.top_repo.as_ref().is_some_and(|x| x.name == "tool" && x.stars == 50),
    );
    let b = collect_user(&mut c, "bob", 10).unwrap().unwrap();
    t.t(
        "pagination: 100 + 1 repositories are summed",
        b.stars == 105 && b.repos_counted == Some(101) && !b.truncated,
    );
    t.t("the login is taken from the API answer (case)", b.login == "Bob" && b.is_org);
    let dv = collect_user(&mut c, "dave", 2).unwrap().unwrap();
    t.t("max pages reached -> truncated", dv.truncated && dv.stars == 200);
    t.t("unknown login -> None", collect_user(&mut c, "nobody", 10).unwrap().is_none());
    let mut dup = FakeClient::new(HashMap::from([
        ("/users/f".to_string(), j(r#"{"login": "f"}"#)),
        (
            "/users/f/repos#1".to_string(),
            Value::Arr((0..100).map(|i| repo_id(&format!("r{i:03}"), 1, i, None)).collect()),
        ),
        (
            "/users/f/repos#2".to_string(),
            Value::Arr(vec![repo_id("r099", 1, 99, None), repo_id("s", 1, 500, None)]),
        ),
    ]));
    t.t(
        "a repository seen on two pages is counted once",
        collect_user(&mut dup, "f", 10).unwrap().unwrap().stars == 101,
    );

    // the first read misses one repository (one was deleted while reading), the second read is complete
    let n = Rc::new(Cell::new(0));
    let n2 = n.clone();
    let mut shift = FnApi(move |path: &str, params: &[(&str, String)]| {
        if path == "/users/h" {
            n2.set(n2.get() + 1);
            return Ok(Some(j(r#"{"login": "h", "public_repos": 100}"#)));
        }
        let cnt = if n2.get() == 1 { 99 } else { 100 };
        Ok(Some(if page_of(params) == 1 {
            Value::Arr((0..cnt).map(|i| repo(&format!("r{i:03}"), 1, false, "")).collect())
        } else {
            Value::Arr(vec![])
        }))
    });
    t.t(
        "list changed while reading -> read again, total right",
        collect_user(&mut shift, "h", 10).unwrap().unwrap().stars == 100,
    );

    let mut always = FnApi(|path: &str, _p: &[(&str, String)]| {
        Ok(Some(if path == "/users/h" {
            j(r#"{"login": "h", "public_repos": 100}"#)
        } else {
            Value::Arr(vec![repo("a", 1, false, "")])
        }))
    });
    t.t(
        "list still differs after reading again -> ApiError",
        is_api_err(&collect_user(&mut always, "h", 10)),
    );

    // 101 repositories both times, but the second reading is a different set (one deleted, one added)
    let pass = Rc::new(Cell::new(0));
    let p2 = pass.clone();
    let mut swap = FnApi(move |path: &str, params: &[(&str, String)]| {
        if path == "/users/s" {
            return Ok(Some(j(r#"{"login": "s", "public_repos": 101}"#)));
        }
        if page_of(params) == 1 {
            p2.set(p2.get() + 1);
        }
        let mut all = vec![if p2.get() == 1 {
            repo_id("aaa", 50, 1000, None)
        } else {
            repo_id("bbb", 10, 2000, None)
        }];
        all.extend((1..100).map(|i| repo_id(&format!("r{i:03}"), 1, i, None)));
        all.push(repo_id("zzz", 1, 3000, None));
        Ok(Some(slice_page(&all, page_of(params))))
    });
    t.t(
        "a different set with the same count -> read again, never the mixed total",
        collect_user(&mut swap, "s", 10).unwrap().unwrap().stars == 10 + 99 + 1 && pass.get() == 4,
    );

    // every reading looks different: the first repository has a new id each time
    let pass = Rc::new(Cell::new(0));
    let p2 = pass.clone();
    let mut never = FnApi(move |path: &str, params: &[(&str, String)]| {
        if path == "/users/s" {
            return Ok(Some(j(r#"{"login": "s", "public_repos": 101}"#)));
        }
        if page_of(params) == 1 {
            p2.set(p2.get() + 1);
        }
        let mut all = vec![repo_id("aaa", 50, 1000 + p2.get(), None)];
        all.extend((1..101).map(|i| repo_id(&format!("r{i:03}"), 1, i, None)));
        Ok(Some(slice_page(&all, page_of(params))))
    });
    t.t("a list that never settles -> ApiError", is_api_err(&collect_user(&mut never, "s", 10)));

    // max_pages=1: the first reading stops at 100 repositories, the second reading finds that the 500-star one is gone
    let n = Rc::new(Cell::new(0));
    let n2 = n.clone();
    let mut ts = FnApi(move |path: &str, params: &[(&str, String)]| {
        if path == "/users/t" {
            return Ok(Some(j(r#"{"login": "t", "public_repos": 150}"#)));
        }
        if page_of(params) == 1 {
            n2.set(n2.get() + 1);
        }
        let mut all = if n2.get() == 1 { vec![repo_id("aaa", 500, 900, None)] } else { vec![] };
        all.extend((1..151).map(|i| repo_id(&format!("r{i:03}"), 1, i, None)));
        Ok(Some(slice_page(&all, page_of(params))))
    });
    let r_t = collect_user(&mut ts, "t", 1).unwrap().unwrap();
    t.t(
        "a lower-bound total is also read twice (a change in between starts over)",
        r_t.truncated && r_t.stars == 100 && n.get() == 4,
    );

    // exactly 100 repositories: a 0-star one shows up at the head during the first reading, so the last one slides off page 1
    let zero_blip = || {
        let n = Rc::new(Cell::new(0));
        let n2 = n.clone();
        let api = FnApi(move |path: &str, params: &[(&str, String)]| {
            if path == "/users/z" {
                return Ok(Some(j(r#"{"login": "z", "public_repos": 100}"#)));
            }
            if page_of(params) == 1 {
                n2.set(n2.get() + 1);
            }
            let mut base: Vec<Value> = (1..100).map(|i| repo_id(&format!("r{i:03}"), 1, i, None)).collect();
            base.push(repo_id("r100", 500, 100, None));
            let all = if n2.get() == 1 {
                let mut v = vec![repo_id("000", 0, 999, None)];
                v.extend(base[..99].iter().cloned());
                v
            } else {
                base
            };
            // pass 1: page 2 is empty (the 0-star one is gone by then)
            Ok(Some(if n2.get() > 1 || page_of(params) == 1 {
                slice_page(&all, page_of(params))
            } else {
                Value::Arr(vec![])
            }))
        });
        (api, n)
    };
    let (mut zb, zn) = zero_blip();
    t.t(
        "exactly 100 repositories: a full first page is read twice, so a blip in between cannot hide a repository",
        collect_user(&mut zb, "z", 10).unwrap().unwrap().stars == 99 + 500 && zn.get() >= 3,
    );
    let (mut zb1, zn1) = zero_blip();
    t.t(
        "--max-pages 1 with exactly 100 repositories: still read twice",
        collect_user(&mut zb1, "z", 1).unwrap().unwrap().stars == 99 + 500 && zn1.get() >= 3,
    );

    t.t(
        "edited JSON: the same account id twice -> refused",
        refused(&j(
            r#"{"users": [{"login": "old", "stars": 7, "id": 42}, {"login": "new", "stars": 7, "id": 42}]}"#,
        )),
    );
    let vd = validate_data(&j(r#"{"users": [{"login": "x", "stars": 7}]}"#)).unwrap();
    t.t(
        "edited JSON: counts that are not there are not made up as 0",
        vd.users[0].public_repos.is_none()
            && vd.users[0].repos_counted.is_none()
            && vd
                .to_value()
                .get("users")
                .and_then(Value::as_arr)
                .is_some_and(|u| u[0].get("followers").is_none()),
    );
    for (label, bad) in [
        (
            "repos_counted above public_repos",
            r#"{"login": "x", "stars": 1, "public_repos": 1, "repos_counted": 4}"#,
        ),
        ("stars with repos_counted 0", r#"{"login": "x", "stars": 3, "repos_counted": 0}"#),
    ] {
        t.t(format!("edited JSON: {label} -> refused"), refused(&j(&format!(r#"{{"users": [{bad}]}}"#))));
    }

    // the profile says id 42, but the repository list now belongs to id 99 (the login was taken over in between)
    let n = Rc::new(Cell::new(0));
    let n2 = n.clone();
    let mut owner = FnApi(move |path: &str, params: &[(&str, String)]| {
        if path == "/users/o" {
            n2.set(n2.get() + 1);
            return Ok(Some(j(r#"{"login": "o", "id": 42, "public_repos": 1}"#)));
        }
        Ok(Some(if page_of(params) == 1 {
            Value::Arr(vec![repo_id("big", 500, 7, Some(if n2.get() == 1 { 99 } else { 42 }))])
        } else {
            Value::Arr(vec![])
        }))
    });
    t.t(
        "repositories that belong to another account id than the profile -> read again, not mixed",
        collect_user(&mut owner, "o", 10).unwrap().unwrap().stars == 500 && n.get() == 2,
    );
    let mut foreign = FnApi(|path: &str, params: &[(&str, String)]| {
        if path == "/users/o" {
            return Ok(Some(j(r#"{"login": "o", "id": 42, "public_repos": 1}"#)));
        }
        Ok(Some(if page_of(params) == 1 {
            Value::Arr(vec![repo_id("big", 500, 7, Some(99))])
        } else {
            Value::Arr(vec![])
        }))
    });
    t.t(
        "repositories that always belong to another account -> ApiError",
        is_api_err(&collect_user(&mut foreign, "o", 10)),
    );
    for (label, bad) in [
        ("public_repos 0 with stars", r#"{"login": "x", "stars": 7, "public_repos": 0}"#),
        (
            "one counted repository with fewer stars than the total",
            r#"{"login": "x", "stars": 7, "repos_counted": 1, "top_repo": {"name": "r", "stars": 2}}"#,
        ),
        (
            "more stars than repos_counted x top",
            r#"{"login": "x", "stars": 7, "repos_counted": 2, "top_repo": {"name": "r", "stars": 2}}"#,
        ),
    ] {
        t.t(format!("edited JSON: {label} -> refused"), refused(&j(&format!(r#"{{"users": [{bad}]}}"#))));
    }
    let md1 = render_md(&j(r#"{"users": [{"login": "x", "stars": 1, "followers": 42}]}"#), "GitHub star ranking").unwrap();
    let js1 = json::dumps(
        &validate_data(&j(r#"{"users": [{"login": "x", "stars": 1, "followers": 42}]}"#))
            .unwrap()
            .to_value(),
    );
    t.t(
        "no followers column (a private profile's count must not leak with the owner's token)",
        !md1.contains("ollowers") && !js1.contains("\"followers\""),
    );
    let md2 = render_md(
        &j(r#"{"users": [{"login": "x", "stars": 1, "name": "(https://example.invalid/a)"}]}"#),
        "GitHub star ranking",
    )
    .unwrap();
    t.t("Markdown: ) is not escaped (it would become part of an autolinked URL)", !md2.contains("\\)"));

    // the profile says 99 repositories, then 101 exist: a lower-bound total must not be taken with the old count
    let grow = |first: i128, upto_first: i128| {
        let n = Rc::new(Cell::new(0));
        let n2 = n.clone();
        let api = FnApi(move |path: &str, params: &[(&str, String)]| {
            if path == "/users/g" {
                n2.set(n2.get() + 1);
                let pr = if n2.get() == 1 { first } else { 101 };
                return Ok(Some(j(&format!(r#"{{"login": "g", "public_repos": {pr}}}"#))));
            }
            let upto = if n2.get() > 1 { 102 } else { upto_first };
            let all: Vec<Value> = (1..upto).map(|i| repo_id(&format!("r{i:03}"), 1, i, None)).collect();
            Ok(Some(slice_page(&all, page_of(params))))
        });
        (api, n)
    };
    let (mut gr, gn) = grow(99, 101);
    let r_g = collect_user(&mut gr, "g", 1).unwrap().unwrap();
    t.t(
        "a lower-bound total with a profile count below what was read -> start over",
        r_g.public_repos == Some(101) && gn.get() == 2,
    );
    // the profile says 100, then 101: with --max-pages 1 the cut-off total must not be taken with public_repos 100
    let (mut g100, g100n) = grow(100, 102);
    let r_g100 = collect_user(&mut g100, "g", 1).unwrap().unwrap();
    t.t(
        "a cut-off total needs a profile count above what was read",
        r_g100.public_repos == Some(101) && g100n.get() == 2,
    );
    t.t(
        "edited JSON: a lower-bound total whose counted repositories equal public_repos -> refused",
        refused(&j(
            r#"{"users": [{"login": "x", "stars": 7, "truncated": true, "public_repos": 100, "repos_counted": 100}]}"#,
        )),
    );
    t.t(
        "edited JSON: stars above public_repos x the top repository -> refused",
        refused(&j(
            r#"{"users": [{"login": "x", "stars": 7, "public_repos": 1, "top_repo": {"name": "r", "stars": 2}}]}"#,
        )),
    );
    let secret = format!("ghp_{}", "x".repeat(36));
    t.t(
        "an invalid login does not echo its text",
        check_login(&secret)
            .err()
            .is_some_and(|e| !e.to_string().contains("ghp_") && !e.to_string().contains("xxxx")),
    );
    let at = "@";
    let mdt = render_md(
        &j(&format!(
            r#"{{"users": [{{"login": "x", "stars": 1, "name": "see https://a.invalid/?a=1&b=2 www.a.invalid me{at}a.invalid"}}]}}"#
        )),
        "GitHub star ranking",
    )
    .unwrap();
    t.t(
        "Markdown: URLs and e-mail addresses are kept from becoming links without a backslash inside the URL",
        mdt.contains("https\\://a.invalid/?a=1\\&b=2") && mdt.contains("www\\.a.invalid") && mdt.contains("me\\@"),
    );
    let items: Vec<Value> = (0..100).map(|i| json::obj(vec![("login", json::s(&format!("u{i}")))])).collect();
    let mut pages = FakeClient::new(HashMap::from([(
        "/search/users".to_string(),
        json::obj(vec![("items", Value::Arr(items)), ("total_count", json::n(1000))]),
    )]));
    let got_users = search_users(&mut pages, "q", 1000, &mut err_sink).unwrap();
    t.t(
        "search: repeated logins across pages are noted on stderr",
        got_users.len() == 100 && String::from_utf8_lossy(&err_sink).contains("note:"),
    );
    for (label, bad) in [
        (
            "string total next to a top repo",
            r#"[{"login": "x", "stars": "7", "top_repo": {"name": "r", "stars": 3}}]"#,
        ),
        (
            "no total next to a top repo",
            r#"[{"login": "x", "stars": null, "top_repo": {"name": "r", "stars": 3}}]"#,
        ),
        ("change larger than the total", r#"[{"login": "x", "stars": 2, "change": 5}]"#),
    ] {
        t.t(format!("edited JSON: {label} -> InputError"), refused(&j(&format!(r#"{{"users": {bad}}}"#))));
    }
    for (label, bad) in [
        ("duplicate login", r#"[{"login": "x", "stars": 1}, {"login": "X", "stars": 2}]"#),
        (
            "top repo above the total",
            r#"[{"login": "x", "stars": 2, "top_repo": {"name": "r", "stars": 8}}]"#,
        ),
        (
            "change on a lower-bound total",
            r#"[{"login": "x", "stars": 2, "truncated": true, "change": 5}]"#,
        ),
    ] {
        t.t(format!("edited JSON: {label} -> refused"), refused(&j(&format!(r#"{{"users": {bad}}}"#))));
    }
    let mut moved_row = a.clone();
    moved_row.id = Some(20);
    let moved = rank(vec![moved_row], Some(&j(r#"{"users": [{"login": "alice", "stars": 7, "id": 10}]}"#))).unwrap();
    t.t("login taken over by another id -> no change", moved[0].change.is_none());
    let reorder = validate_data(&j(
        r#"{"users": [{"login": "x", "stars": 2, "rank": 1}, {"login": "y", "stars": 6, "rank": 2}]}"#,
    ))
    .unwrap();
    t.t(
        "--from-json recomputes the rank from the stars",
        reorder.users.iter().map(|r| (r.login.as_str(), r.rank)).collect::<Vec<_>>() == vec![("y", 1), ("x", 2)],
    );
    let mut gone2 = FakeClient::new(HashMap::from([
        ("/users/g".to_string(), j(r#"{"login": "g"}"#)),
        ("/users/g/repos#1".to_string(), routes_main()["/users/Bob/repos#1"].clone()),
    ]));
    t.t(
        "404 on the page after max pages -> not found",
        collect_user(&mut gone2, "g", 1).unwrap().is_none(),
    );
    for bad_prev in [
        r#"{"users": null}"#,
        r#"{"users": [{"login": "alice", "stars": 5}, {"login": "ALICE", "stars": 9}]}"#,
    ] {
        t.t(
            "--prev without a list or with duplicates is refused",
            is_input_err(&rank(vec![a.clone()], Some(&j(bad_prev)))),
        );
    }
    let er = collect_user(&mut c, "erin", 1).unwrap().unwrap();
    t.t("exactly max pages of repositories -> not truncated", !er.truncated && er.stars == 100);
    t.t(
        "repository list 404 after the profile -> treated as not found",
        collect_user(&mut c, "gone", 10).unwrap().is_none(),
    );
    let mut inc = FakeClient::new(HashMap::from([(
        "/search/users".to_string(),
        j(r#"{"incomplete_results": true, "items": [{"login": "alice"}]}"#),
    )]));
    t.t(
        "incomplete search results -> ApiError",
        is_api_err(&search_users(&mut inc, "q", 10, &mut err_sink)),
    );
    let tr_rows = rank(
        vec![dv.clone(), a.clone()],
        Some(&j(
            r#"{"users": [{"login": "dave", "stars": 100}, {"login": "alice", "stars": 40, "truncated": true}]}"#,
        )),
    )
    .unwrap();
    t.t("no change when either total is truncated", tr_rows.iter().all(|r| r.change.is_none()));
    for bad_prev in [
        r#"{"users": [{"login": "alice", "stars": "40"}]}"#,
        r#"{"users": [{"login": "alice", "stars": 1, "truncated": "no"}]}"#,
    ] {
        t.t("--prev with a wrong type is refused", is_input_err(&rank(vec![a.clone()], Some(&j(bad_prev)))));
    }

    let carol = collect_user(&mut c, "carol", 10).unwrap().unwrap();
    let rows = rank(
        vec![a.clone(), b.clone(), carol],
        Some(&j(r#"{"users": [{"login": "alice", "stars": 40}, {"login": "bob", "stars": 105}]}"#)),
    )
    .unwrap();
    t.t("sorted by stars desc", users_of(&rows) == ["Bob", "alice", "carol"]);
    t.t("equal stars share a rank", rows.iter().map(|r| r.rank).collect::<Vec<_>>() == [1, 2, 2]);
    t.t(
        "change since prev (case-insensitive login)",
        rows[0].change == Some(0) && rows[1].change == Some(15) && rows[2].change.is_none(),
    );

    t.t("login check accepts a valid login", check_login("a-b1").ok().as_deref() == Some("a-b1"));
    let long = "a".repeat(40);
    for bad in ["", "-a", "a-", "a--b", "a b", "../x", long.as_str(), "<x>", "a/b", "ab\nc"] {
        t.t(format!("login check rejects {}", py_repr(bad)), is_input_err(&check_login(bad)));
    }
    t.t(
        "users file: comments, blanks and duplicates",
        parse_users("# list\nalice  # note\n\nALICE\nbob\n").ok().as_deref() == Some(&["alice".to_string(), "bob".to_string()][..]),
    );
    t.t(
        "users file: a bad line stops with its number",
        parse_users("alice\nbad login\n").err().is_some_and(|e| e.to_string().contains("line 2")),
    );
    t.t(
        "search: invalid and duplicate logins dropped",
        search_users(&mut c, "location:x", 10, &mut err_sink).ok().as_deref() == Some(&["alice".to_string(), "bob".to_string()][..]),
    );

    let now = Utc::new(2026, 1, 2, 3, 4, 5);
    let data = build_data(vec![a.clone(), b.clone()], &["ghost".to_string()], None, Some(now)).unwrap();
    let h = render_html(&data.to_value(), "T <i>").unwrap();
    t.t(
        "HTML escapes names, descriptions and title",
        !h.contains("<script>") && h.contains("&lt;script&gt;") && !h.contains("<b>x</b>") && h.contains("T &lt;i&gt;"),
    );
    t.t(
        "HTML has a strict Content-Security-Policy",
        h.contains("default-src 'none'") && !h.contains("<script"),
    );
    let hosts: std::collections::BTreeSet<String> = h
        .match_indices("href=\"http")
        .map(|(i, _)| {
            let rest = &h[i + 6..];
            let after = rest.find("://").map_or(0, |k| k + 3);
            let end = rest[after..].find(['/', '"']).map_or(rest.len(), |k| after + k);
            rest[..end].to_string()
        })
        .collect();
    t.t("HTML links only to github.com", hosts.len() == 1 && hosts.contains("https://github.com"));
    let m = render_md(&data.to_value(), "GitHub star ranking").unwrap();
    t.t(
        "Markdown escapes | and < in cells",
        m.contains("a \\| b") && m.contains("\\<b\\>") && m.matches("\n| ").count() == 3,
    );
    t.t(
        "data records missing logins and time",
        data.missing == ["ghost"] && data.generated_at == "2026-01-02T03:04:05Z",
    );

    t.t(
        "edited JSON with a bad login is refused",
        is_input_err(&render_html(&j(r#"{"users": [{"login": "x\"><script>", "stars": 1}]}"#), "GitHub star ranking")),
    );
    t.t(
        "edited JSON with a bad repo name is refused",
        is_input_err(&render_html(
            &j(r#"{"users": [{"login": "ok", "top_repo": {"name": "javascript:alert(1)"}}]}"#),
            "GitHub star ranking",
        )),
    );
    for (label, bad) in [
        ("stars as text", r#"{"stars": "120"}"#),
        ("truncated as text", r#"{"stars": 1, "truncated": "false"}"#),
        ("repo '..'", r#"{"stars": 1, "top_repo": {"name": "..", "stars": 1}}"#),
        ("repo with a newline", r#"{"stars": 1, "top_repo": {"name": "x\n", "stars": 1}}"#),
        ("negative public_repos", r#"{"stars": 1, "public_repos": -1}"#),
    ] {
        let mut v = j(bad);
        if let Value::Obj(items) = &mut v {
            items.insert(0, ("login".into(), json::s("ok")));
        }
        t.t(
            format!("edited JSON with {label} is refused"),
            is_input_err(&render_html(&json::obj(vec![("users", Value::Arr(vec![v]))]), "GitHub star ranking")),
        );
    }
    let rt = json::parse(&json::dumps(&data.to_value())).unwrap().0;
    t.t(
        "--from-json renders the same HTML",
        render_html(&rt, "T <i>").ok().as_deref() == Some(h.as_str()),
    );
}
