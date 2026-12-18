//! The program: read the command line, collect or read a JSON file, write the files, return the exit code.
//! 本体:コマンドラインを読み、集めるか JSON を読み、ファイルを書き、終了コードを返す。
//!
//! Exit codes: 0 = done / 1 = done, but some logins were not found / 2 = bad input / 3 = API or network error (nothing written)
//!
//! 目次: 読み込み / run

use crate::argparse::{self, Args};
use crate::collect::{collect_user, search_users};
use crate::data::{build_data, parse_users, prev_map, validate_data, Data, Row, Utc, MAX_USERS};
use crate::error::{input, io_name, Error, Res};
use crate::http::{Api, Client};
use crate::json::{self, Value};
use crate::output::write_files;
use crate::pytext::{comma, path_key};
use crate::render::{render_html, render_md};
use std::collections::HashSet;
use std::io::Write;

// ── 読み込み ──────────────────────────────────────────
/// open(path, encoding="utf-8-sig").read(): a UTF-8 byte-order mark at the start is fine
fn read_text(path: &str) -> Result<String, &'static str> {
    let bytes = std::fs::read(path).map_err(|e| io_name(&e))?;
    let s = String::from_utf8(bytes).map_err(|_| "UnicodeDecodeError")?;
    Ok(s.strip_prefix('\u{feff}').map(String::from).unwrap_or(s))
}

/// Read a JSON file (a key repeated in one object is an error). The flag says that the file has a text that cannot be written as UTF-8.
fn read_json(path: &str) -> Res<(Value, bool)> {
    let text = match read_text(path) {
        Ok(t) => t,
        Err(name) => return input(format!("cannot read JSON {path}: {name}")),
    };
    json::parse(&text).or_else(|f| input(format!("cannot read JSON {path}: {}", f.name())))
}

/// Is this an existing regular file (links followed)? Anything else (a named pipe, a device, a folder) is never opened to compare it:
/// opening a named pipe that nobody writes to would wait forever.
#[cfg(not(unix))]
fn is_regular(p: &str) -> bool {
    std::fs::metadata(p).map(|m| m.is_file()).unwrap_or(false)
}

/// The same file on disk (hard links included)? Only for two regular files; on Unix by device and inode, without opening anything.
fn same_regular_file(x: &str, y: &str) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::metadata(x), std::fs::metadata(y)) {
            (Ok(a), Ok(b)) => a.is_file() && b.is_file() && (a.dev(), a.ino()) == (b.dev(), b.ino()),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        is_regular(x) && is_regular(y) && same_file::is_same_file(x, y).unwrap_or(false)
    }
}

/// True if two existing paths are the same file (hard links, case).
fn same_file(a: &[String], b: &[String], pairs_only: bool) -> bool {
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            if pairs_only && j <= i {
                continue;
            }
            if same_regular_file(x, y) {
                return true;
            }
        }
    }
    false
}

/// `if a.x` in Python: an empty text counts as not given
fn given(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.is_empty())
}

// ── run ───────────────────────────────────────────────
/// Run the program. `client` and `now` are for the self test (a fake GitHub, a fixed time); `out` is stdout and `err` is stderr.
pub fn run(argv: &[String], client: Option<&mut dyn Api>, now: Option<Utc>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let a = match argparse::parse(argv, out, err) {
        Ok(a) => a,
        Err(code) => return code,
    };
    if a.selftest {
        return crate::selftest::run(out);
    }
    let mut missing: Vec<String> = Vec::new();
    match run_checked(&a, client, now, err, &mut missing) {
        Ok(()) => {}
        Err(Error::Input(e)) => {
            let _ = writeln!(err, "error: {e}");
            return 2;
        }
        Err(Error::Api(e)) => {
            let _ = writeln!(err, "error: {e} (nothing was written)");
            return 3;
        }
    }
    if !missing.is_empty() {
        let _ = writeln!(err, "not found: {}", missing.join(", "));
        return 1;
    }
    0
}

fn run_checked(a: &Args, client: Option<&mut dyn Api>, now: Option<Utc>, err: &mut dyn Write, missing: &mut Vec<String>) -> Res<()> {
    // a file name given as an empty text (an unset shell variable, for example) is refused; the Python version took it as "not given"
    for (opt, v) in [
        ("--users", &a.users),
        ("--from-json", &a.from_json),
        ("--prev", &a.prev),
        ("--json", &a.out_json),
        ("--html", &a.out_html),
        ("--md", &a.out_md),
    ] {
        if v.as_deref() == Some("") {
            return input(format!("{opt} needs a file name, but an empty text was given"));
        }
    }
    let (users, search, from_json, prev_path) = (given(&a.users), given(&a.search), given(&a.from_json), given(&a.prev));
    let (out_json, out_html, out_md) = (given(&a.out_json), given(&a.out_html), given(&a.out_md));
    if users.is_none() && search.is_none() && from_json.is_none() {
        return input("give one of --users, --search or --from-json");
    }
    if out_json.is_none() && out_html.is_none() && out_md.is_none() {
        return input("give at least one of --json, --html or --md");
    }
    if !(1..=50).contains(&a.max_pages) {
        return input("--max-pages must be 1-50");
    }
    if !(a.wait.is_finite() && (0.0..=60.0).contains(&a.wait)) {
        return input("--wait must be 0-60 seconds");
    }
    if a.search.is_some() && !(1..=MAX_USERS as i128).contains(&a.max) {
        return input(format!("--max must be 1-{MAX_USERS}"));
    }
    if from_json.is_some() && prev_path.is_some() {
        return input("--prev works only when collecting (not with --from-json)");
    }
    if a.title.chars().count() > 200 {
        return input("--title is too long (max 200)");
    }
    let outs_paths: Vec<String> = [out_json, out_html, out_md].into_iter().flatten().map(String::from).collect();
    let ins_paths: Vec<String> = [users, from_json, prev_path].into_iter().flatten().map(String::from).collect();
    // compared without case, so that it also holds on case-insensitive disks (macOS, Windows)
    let real_out: Vec<String> = outs_paths.iter().map(|p| path_key(p)).collect();
    if real_out.iter().collect::<HashSet<_>>().len() != real_out.len() || same_file(&outs_paths, &outs_paths, true) {
        return input("--json, --html and --md must be different files");
    }
    let real_in: HashSet<String> = ins_paths.iter().map(|p| path_key(p)).collect();
    if real_out.iter().any(|k| real_in.contains(k)) || same_file(&outs_paths, &ins_paths, false) {
        return input("an output file must not be one of the input files");
    }
    let data: Data;
    let mut lossy = false;
    if let Some(fj) = from_json {
        let (v, l) = read_json(fj)?;
        lossy = l;
        let mut checked = validate_data(&v)?; // the checked copy is what every format is written from
        checked.saved = true; // whatever the file says, it is a saved file: the outputs must not claim a fresh GitHub reading
        data = checked;
    } else {
        let prev = match prev_path {
            Some(p) => Some(read_json(p)?.0),
            None => None,
        };
        if let Some(p) = &prev {
            prev_map(p)?; // check it before any request is spent
        }
        let mut own;
        let client: &mut dyn Api = match client {
            Some(c) => c,
            None => {
                own = Client::new(std::env::var("GITHUB_TOKEN").ok(), a.wait);
                &mut own
            }
        };
        let logins: Vec<String> = if let Some(u) = users {
            match read_text(u) {
                Ok(t) => parse_users(&t)?,
                Err(name) => return input(format!("cannot read {u}: {name}")),
            }
        } else {
            search_users(client, search.unwrap_or(""), a.max, err)?
        };
        if logins.is_empty() {
            return input("no logins to rank");
        }
        let mut rows: Vec<Row> = Vec::new();
        for (i, login) in logins.iter().enumerate() {
            let i = i + 1;
            match collect_user(client, login, a.max_pages)? {
                None => {
                    missing.push(login.clone());
                    let _ = writeln!(err, "[{i}/{}] {login}: not found", logins.len());
                }
                Some(r) if r.id.is_some() && rows.iter().any(|x| x.id == r.id) => {
                    // an account renamed while the list was read, or listed under its old and new name: count it once,
                    // with the later reading (it carries the current name; the earlier one may link to a page that no longer exists)
                    if let Some(pos) = rows.iter().position(|x| x.id == r.id) {
                        rows[pos] = r.clone();
                    }
                    let _ = writeln!(
                        err,
                        "[{i}/{}] {}: same account as an earlier line (renamed?); counted once",
                        logins.len(),
                        r.login
                    );
                }
                Some(r) => {
                    let _ = writeln!(err, "[{i}/{}] {}: {} stars", logins.len(), r.login, comma(r.stars));
                    rows.push(r);
                }
            }
        }
        data = build_data(rows, missing, prev.as_ref(), now)?;
    }
    let dv = data.to_value();
    let mut outs: Vec<(String, String)> = Vec::new();
    if let Some(p) = out_json {
        outs.push((p.to_string(), json::dumps(&dv) + "\n"));
    }
    if let Some(p) = out_html {
        outs.push((p.to_string(), render_html(&dv, &a.title)?));
    }
    if let Some(p) = out_md {
        outs.push((p.to_string(), render_md(&dv, &a.title)?));
    }
    if lossy {
        return input("cannot write: a text cannot be encoded as UTF-8");
    }
    write_files(&outs, &ins_paths)?;
    for (p, _) in &outs {
        let _ = writeln!(err, "wrote {p}");
    }
    Ok(())
}
