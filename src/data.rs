//! The ranking data: one row per account, the checks of a JSON data file, ranks and change.
//! 順位表のデータ:1アカウント1行・JSON データの検査・順位・前回との差。
//!
//! 目次: ログイン名・リポジトリ名 / Row・Data / Utc / prev_map・rank・build_data / validate_data

use crate::error::{input, Res};
use crate::json::{self, Value};
use crate::pytext::{py_strip, text_of};
use std::collections::{HashMap, HashSet};

pub const MAX_USERS: usize = 1000;
pub const DESC_MAX: usize = 200;
pub const SOURCE: &str = "GitHub REST API (public data)";
/// what `source` says when the values were read back from a saved JSON file (they may have been edited; nothing is checked against GitHub)
pub const SOURCE_SAVED: &str = "saved JSON file, re-rendered by star_rank --from-json (values not checked against GitHub)";
pub const METRIC: &str = "total stars of own public repositories, forks excluded";

// ── ログイン名・リポジトリ名 ──────────────────────────
/// `^[A-Za-z0-9](?:[A-Za-z0-9]|-(?=[A-Za-z0-9])){0,38}$`
pub fn ok_login(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 39 || !b[0].is_ascii_alphanumeric() {
        return false;
    }
    for (i, &c) in b.iter().enumerate().skip(1) {
        let good = c.is_ascii_alphanumeric() || (c == b'-' && b.get(i + 1).is_some_and(|d| d.is_ascii_alphanumeric()));
        if !good {
            return false;
        }
    }
    true
}

/// `^[A-Za-z0-9._-]{1,100}$` and not "." or ".."
pub fn ok_repo(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s != "." && s != ".." && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

pub fn ok_login_value(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(ok_login)
}

/// A login that is not valid is never printed (it may be a secret pasted by mistake): only its length is.
pub fn check_login(s: &str) -> Res<String> {
    let t = py_strip(s);
    if !ok_login(t) {
        return input(format!(
            "not a valid GitHub login ({} characters; the text is not shown, in case it is a secret pasted by mistake)",
            t.chars().count()
        ));
    }
    Ok(t.to_string())
}

/// One login per line. '#' starts a comment. Duplicates (any case) are dropped.
pub fn parse_users(text: &str) -> Res<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (n, line) in py_splitlines(text).iter().enumerate() {
        let s = py_strip(line.split('#').next().unwrap_or(""));
        if s.is_empty() {
            continue;
        }
        let s = match check_login(s) {
            Ok(s) => s,
            Err(e) => return input(format!("line {}: {}", n + 1, e)),
        };
        if !seen.insert(s.to_lowercase()) {
            continue;
        }
        out.push(s);
    }
    if out.len() > MAX_USERS {
        return input(format!("too many logins ({} > {})", out.len(), MAX_USERS));
    }
    Ok(out)
}

/// str.splitlines(): \n \r \r\n \v \f \x1c-\x1e \x85
fn py_splitlines(t: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                lines.push(std::mem::take(&mut cur));
            }
            '\n' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}' => lines.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

// ── Row・Data ─────────────────────────────────────────
#[derive(Debug, Clone, PartialEq)]
pub struct Top {
    pub name: String,
    pub stars: i128,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub login: String,
    pub id: Option<i128>,
    pub name: String,
    pub is_org: bool,
    pub public_repos: Option<i128>,
    pub stars: i128,
    pub repos_counted: Option<i128>,
    pub top_repo: Option<Top>,
    pub truncated: bool,
    pub rank: i128,
    pub change: Option<i128>,
}

fn opt(v: Option<i128>) -> Value {
    v.map_or(Value::Null, Value::Int)
}

impl Row {
    /// the row as JSON. The two orders are the original's: a collected row has "rank" before "change",
    /// a row that went through the data-file check has "change" before "rank".
    pub fn to_value(&self, rank_first: bool) -> Value {
        let top = match &self.top_repo {
            None => Value::Null,
            Some(t) => json::obj(vec![
                ("name", json::s(&t.name)),
                ("stars", json::n(t.stars)),
                ("description", json::s(&t.description)),
            ]),
        };
        let mut items = vec![
            ("login", json::s(&self.login)),
            ("id", opt(self.id)),
            ("name", json::s(&self.name)),
            ("type", json::s(if self.is_org { "Organization" } else { "User" })),
            ("public_repos", opt(self.public_repos)),
            ("stars", json::n(self.stars)),
            ("repos_counted", opt(self.repos_counted)),
            ("top_repo", top),
            ("truncated", Value::Bool(self.truncated)),
        ];
        let rank = ("rank", json::n(self.rank));
        let change = ("change", opt(self.change));
        if rank_first {
            items.push(rank);
            items.push(change);
        } else {
            items.push(change);
            items.push(rank);
        }
        json::obj(items)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Data {
    pub generated_at: String,
    pub users: Vec<Row>,
    pub missing: Vec<String>,
    pub rank_first: bool,
    /// true when the values come from a saved JSON file instead of a fresh collection (the output then says so)
    pub saved: bool,
}

impl Data {
    pub fn to_value(&self) -> Value {
        json::obj(vec![
            ("generated_at", json::s(&self.generated_at)),
            ("source", json::s(if self.saved { SOURCE_SAVED } else { SOURCE })),
            ("metric", json::s(METRIC)),
            ("users", Value::Arr(self.users.iter().map(|r| r.to_value(self.rank_first)).collect())),
            ("missing", Value::Arr(self.missing.iter().map(|m| json::s(m)).collect())),
        ])
    }
}

// ── Utc ───────────────────────────────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utc {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub min: u32,
    pub sec: u32,
}

impl Utc {
    pub fn new(year: i64, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> Utc {
        Utc {
            year,
            month,
            day,
            hour,
            min,
            sec,
        }
    }
    pub fn now() -> Utc {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let days = secs.div_euclid(86400);
        let rem = secs.rem_euclid(86400);
        // civil from days (Howard Hinnant)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        Utc {
            year: if m <= 2 { y + 1 } else { y },
            month: m,
            day: d,
            hour: (rem / 3600) as u32,
            min: (rem % 3600 / 60) as u32,
            sec: (rem % 60) as u32,
        }
    }
    /// `%Y-%m-%dT%H:%M:%SZ`
    pub fn format(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            self.year, self.month, self.day, self.hour, self.min, self.sec
        )
    }
}

fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

/// Does `ga` look like 2026-01-02T03:04:05Z and is it a date and time that exists (as datetime.strptime decides)?
fn real_timestamp(ga: &str) -> Option<bool> {
    // Python's `$` also matches before a final newline, but such a text is then not a date
    if let Some(head) = ga.strip_suffix('\n') {
        return real_timestamp(head).map(|_| false);
    }
    let b = ga.as_bytes();
    let shape = b.len() == 20
        && b.iter().enumerate().all(|(i, &c)| match i {
            4 | 7 => c == b'-',
            10 => c == b'T',
            13 | 16 => c == b':',
            19 => c == b'Z',
            _ => c.is_ascii_digit(),
        });
    if !shape {
        return None;
    }
    let num = |a: usize, z: usize| ga[a..z].parse::<i64>().unwrap_or(-1);
    let (y, mo, d, h, mi, s) = (num(0, 4), num(5, 7), num(8, 10), num(11, 13), num(14, 16), num(17, 19));
    let dim = match mo {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    };
    Some(y >= 1 && (1..=dim).contains(&d) && h <= 23 && mi <= 59 && s <= 59)
}

// ── prev_map・rank・build_data ────────────────────────
/// Check an earlier data file (--prev) and return {login.lower(): (stars, truncated, id)}.
/// login (lower case) -> (stars, truncated, account id)
pub type PrevMap = HashMap<String, (i128, bool, Option<i128>)>;

pub fn prev_map(prev: &Value) -> Res<PrevMap> {
    let users = match (prev.is_obj(), prev.get("users").and_then(Value::as_arr)) {
        (true, Some(u)) => u,
        _ => return input("--prev: not a star_rank JSON data file ('users' list is missing)"),
    };
    let mut before = HashMap::new();
    for p in users {
        if !(p.is_obj() && ok_login_value(p.get("login"))) {
            return input("--prev: each user needs a valid 'login'");
        }
        let login = p.get("login").and_then(Value::as_str).unwrap_or("");
        let st = p.get("stars").and_then(Value::as_count);
        let tr = match p.get("truncated") {
            None => Some(false),
            Some(Value::Bool(b)) => Some(*b),
            _ => None,
        };
        let pid = match p.get("id") {
            None | Some(Value::Null) => Some(None),
            Some(v) => v.as_count().map(Some),
        };
        let (Some(st), Some(tr), Some(pid)) = (st, tr, pid) else {
            return input(format!("--prev: invalid 'stars', 'truncated' or 'id' for {login}"));
        };
        if before.contains_key(&login.to_lowercase()) {
            return input(format!("--prev: {login} appears more than once"));
        }
        before.insert(login.to_lowercase(), (st, tr, pid));
    }
    if let Err(e) = validate_data(prev) {
        return input(format!("--prev: {e}"));
    }
    Ok(before)
}

/// Give the shared ranks to rows that are already sorted
fn assign_ranks(rows: &mut [Row]) {
    let (mut last, mut shown) = (None, 0i128);
    for (i, r) in rows.iter_mut().enumerate() {
        if last != Some(r.stars) {
            shown = i as i128 + 1;
            last = Some(r.stars);
        }
        r.rank = shown;
    }
}

fn sort_rows(rows: &mut [Row]) {
    rows.sort_by(|a, b| b.stars.cmp(&a.stars).then_with(|| a.login.to_lowercase().cmp(&b.login.to_lowercase())));
}

/// Sort by stars (desc), then login. Add rank and the change since prev.
pub fn rank(mut rows: Vec<Row>, prev: Option<&Value>) -> Res<Vec<Row>> {
    sort_rows(&mut rows);
    let before = match prev {
        Some(p) => prev_map(p)?,
        None => HashMap::new(),
    };
    assign_ranks(&mut rows);
    for r in rows.iter_mut() {
        let k = r.login.to_lowercase();
        let found = before.get(&k);
        // a login taken over by another account (different id) is not compared; no change when either total is a lower bound
        let same = found.is_some_and(|b| b.2.is_none() || r.id.is_none() || b.2 == r.id);
        r.change = match found {
            Some(b) if same && !b.1 && !r.truncated => Some(r.stars - b.0),
            _ => None,
        };
    }
    Ok(rows)
}

pub fn build_data(rows: Vec<Row>, missing: &[String], prev: Option<&Value>, now: Option<Utc>) -> Res<Data> {
    let now = now.unwrap_or_else(Utc::now);
    Ok(Data {
        generated_at: now.format(),
        users: rank(rows, prev)?,
        missing: uniq_sorted(missing),
        rank_first: true,
        saved: false,
    })
}

/// sorted(set(missing), key=str.lower)
fn uniq_sorted(missing: &[String]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for m in missing {
        if !v.contains(m) {
            v.push(m.clone());
        }
    }
    v.sort_by_key(|x| x.to_lowercase());
    v
}

// ── validate_data ─────────────────────────────────────
fn bad<T>(msg: String) -> Res<T> {
    input(format!("data file: {msg}"))
}

/// Check a JSON data file before rendering it (it may have been edited), recompute the ranks and return the checked copy.
pub fn validate_data(d: &Value) -> Res<Data> {
    let users = match (d.is_obj(), d.get("users").and_then(Value::as_arr)) {
        (true, Some(u)) => u,
        _ => return bad("'users' list is missing".into()),
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut logins_seen: HashSet<String> = HashSet::new();
    let mut ids_seen: HashSet<i128> = HashSet::new();
    for (idx, r) in users.iter().enumerate() {
        let i = idx + 1;
        if !r.is_obj() {
            return bad(format!("users[{i}] is not an object"));
        }
        let login = check_login(r.get("login").and_then(Value::as_str).unwrap_or(""))?;
        let mut top: Option<Top> = None;
        if let Some(t) = r.get("top_repo").filter(|t| **t != Value::Null) {
            let tname = t.get("name").and_then(Value::as_str).filter(|n| ok_repo(n));
            let (true, Some(tname)) = (t.is_obj(), tname) else {
                return bad(format!("users[{i}].top_repo is invalid"));
            };
            let desc_ok = matches!(t.get("description"), None | Some(Value::Null) | Some(Value::Str(_)));
            let tstars = t.get("stars").and_then(Value::as_count);
            let (Some(tstars), true) = (tstars, desc_ok) else {
                return bad(format!("users[{i}].top_repo has an invalid value"));
            };
            top = Some(Top {
                name: tname.to_string(),
                stars: tstars,
                description: text_of(t.get("description"), DESC_MAX),
            });
        }
        for k in ["public_repos", "repos_counted", "rank", "id"] {
            if let Some(v) = r.get(k) {
                if v.as_count().is_none() && *v != Value::Null {
                    return bad(format!("users[{i}].{k} must be a whole number >= 0"));
                }
            }
        }
        let Some(stars) = r.get("stars").and_then(Value::as_count) else {
            return bad(format!("users[{i}].stars must be a whole number >= 0"));
        };
        if top.as_ref().is_some_and(|t| t.stars > stars) {
            return bad(format!("users[{i}].top_repo has more stars than the total"));
        }
        let ch_ok = matches!(r.get("change"), None | Some(Value::Null) | Some(Value::Int(_)));
        let tr = match r.get("truncated") {
            None => Some(false),
            Some(Value::Bool(b)) => Some(*b),
            _ => None,
        };
        let (true, Some(tr)) = (ch_ok, tr) else {
            return bad(format!("users[{i}].change or truncated has an invalid value"));
        };
        let ch = r.get("change").and_then(Value::as_int);
        if ch.is_some_and(|c| c > stars) {
            return bad(format!("users[{i}].change is larger than the total (the earlier total would be below 0)"));
        }
        if tr && ch.is_some() {
            return bad(format!("users[{i}] has a change but its total is a lower bound (truncated)"));
        }
        if !logins_seen.insert(login.to_lowercase()) {
            return bad(format!("{login} appears more than once"));
        }
        let id = r.get("id").and_then(Value::as_count);
        if let Some(id) = id {
            if !ids_seen.insert(id) {
                return bad(format!(
                    "users[{i}] has the same account id as an earlier row (an account listed under its old and new name?)"
                ));
            }
        }
        let pr = r.get("public_repos").and_then(Value::as_count);
        let rc = r.get("repos_counted").and_then(Value::as_count);
        if let (Some(p), Some(c)) = (pr, rc) {
            if c > p || (tr && c >= p) {
                return bad(format!("users[{i}].repos_counted is larger than public_repos"));
            }
        }
        let known_min = [pr, rc].into_iter().flatten().min();
        if known_min == Some(0) && (stars > 0 || top.is_some()) {
            return bad(format!("users[{i}] has stars or a top repository but public_repos or repos_counted is 0"));
        }
        if rc == Some(1) && top.as_ref().is_some_and(|t| t.stars != stars) {
            return bad(format!("users[{i}] counts one repository, so its top repository must have all the stars"));
        }
        if tr && pr == Some(0) {
            return bad(format!("users[{i}] is a lower bound (truncated) but public_repos is 0"));
        }
        let cap = match (rc, pr) {
            (Some(c), _) => Some(c),
            (None, Some(p)) if tr => Some(p - 1),
            (None, p) => p,
        };
        if cap == Some(0) && (stars > 0 || top.is_some()) {
            return bad(format!("users[{i}] has stars or a top repository but no repository can have been counted"));
        }
        if top.as_ref().is_some_and(|t| t.stars == 0) && stars > 0 {
            return bad(format!("users[{i}] has stars, but its top repository has none"));
        }
        if let (Some(c), Some(t)) = (cap, &top) {
            if stars > c.saturating_mul(t.stars) {
                return bad(format!("users[{i}].stars is more than the number of repositories x the top repository's stars"));
            }
        }
        if !matches!(r.get("name"), None | Some(Value::Null) | Some(Value::Str(_))) {
            return bad(format!("users[{i}].name must be text"));
        }
        rows.push(Row {
            login,
            id,
            name: text_of(r.get("name"), 100),
            is_org: r.get("type").and_then(Value::as_str) == Some("Organization"),
            public_repos: pr,
            stars,
            repos_counted: rc,
            top_repo: top,
            truncated: tr,
            rank: 0,
            change: ch,
        });
    }
    // the rank is always recomputed from the stars (a hand-edited total cannot keep an old rank)
    sort_rows(&mut rows);
    assign_ranks(&mut rows);
    let ga = match d.get("generated_at") {
        Some(Value::Str(s)) if !s.is_empty() => match real_timestamp(s) {
            Some(true) => s.clone(),
            Some(false) => return input("data file: generated_at is not a real date and time"),
            None => return input("data file: generated_at must look like 2026-01-02T03:04:05Z"),
        },
        None | Some(Value::Null) | Some(Value::Str(_)) => String::new(),
        Some(_) => return input("data file: generated_at must look like 2026-01-02T03:04:05Z"),
    };
    let missing: Vec<String> = match d.get("missing") {
        None => Vec::new(),
        Some(Value::Arr(a)) if a.iter().all(|m| ok_login_value(Some(m))) => a.iter().filter_map(|m| m.as_str().map(String::from)).collect(),
        _ => return input("data file: 'missing' must be a list of logins"),
    };
    if missing.iter().any(|m| logins_seen.contains(&m.to_lowercase())) {
        return input("data file: an account is both in 'users' and in 'missing'");
    }
    let mut seen_m: HashSet<String> = HashSet::new();
    let uniq: Vec<String> = missing.into_iter().filter(|m| seen_m.insert(m.to_lowercase())).collect();
    Ok(Data {
        generated_at: ga,
        users: rows,
        missing: uniq_sorted(&uniq),
        rank_first: false,
        // a file that does not carry the exact fresh-collection text is treated as saved (nothing here can check where its numbers came from)
        saved: d.get("source").and_then(Value::as_str) != Some(SOURCE),
    })
}
