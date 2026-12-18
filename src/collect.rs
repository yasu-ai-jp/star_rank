//! Collect the numbers: user search and the repositories of one account (read twice when the list could shift).
//! 数を集める:利用者検索と、1アカウントのリポジトリ(一覧が動き得る時は2回読む)。
//!
//! 目次: search_users / read_repos / collect_user

use crate::data::{check_login, ok_login, ok_login_value, ok_repo, Row, Top, DESC_MAX, MAX_USERS};
use crate::error::{api, input, Res};
use crate::http::Api;
use crate::json::Value;
use crate::pytext::{py_strip, quote, text_of};
use std::collections::HashSet;
use std::io::Write;

fn count(v: Option<&Value>) -> Option<i128> {
    v.and_then(Value::as_count)
}

/// `_int`: a whole number >= 0, else 0
fn int0(v: Option<&Value>) -> i128 {
    count(v).unwrap_or(0)
}

// ── search_users ──────────────────────────────────────
/// GitHub user search (the API returns at most 1000).
pub fn search_users(client: &mut dyn Api, query: &str, max_n: i128, err: &mut dyn Write) -> Res<Vec<String>> {
    if py_strip(query).is_empty() {
        return input("empty --search query");
    }
    if !(1..=MAX_USERS as i128).contains(&max_n) {
        return input(format!("--max must be 1-{MAX_USERS}"));
    }
    let max_n = max_n as usize;
    let mut out: Vec<String> = Vec::new();
    let mut page = 1;
    while out.len() < max_n {
        let params = [("q", query.to_string()), ("per_page", "100".to_string()), ("page", page.to_string())];
        let d = client.get("/search/users", &params)?;
        let items = match d.as_ref().and_then(|d| d.get("items")) {
            Some(Value::Arr(a)) if d.as_ref().is_some_and(Value::is_obj) => a,
            _ => return api("GitHub user search gave an unexpected answer"),
        };
        if d.as_ref().and_then(|d| d.get("incomplete_results")).is_some_and(Value::truthy) {
            return api("GitHub user search returned incomplete results (timeout on GitHub's side). Try again later");
        }
        for it in items {
            if let Some(Value::Str(login)) = it.get("login") {
                if ok_login(login) && !out.iter().any(|x| x.to_lowercase() == login.to_lowercase()) {
                    out.push(login.clone());
                }
            }
        }
        if items.len() < 100 || page >= 10 {
            if let Some(tc) = count(d.as_ref().and_then(|d| d.get("total_count"))) {
                if (out.len() as i128) < (max_n as i128).min(tc).min(MAX_USERS as i128) {
                    let _ = writeln!(
                        err,
                        "note: GitHub search listed {tc} users but only {} different logins were read (repeated across pages)",
                        out.len()
                    );
                }
            }
            break;
        }
        page += 1;
    }
    out.truncate(max_n);
    Ok(out)
}

// ── read_repos ────────────────────────────────────────
#[derive(Debug, PartialEq, Eq, Hash, Clone)]
enum Rid {
    Id(i128),
    Name(String),
}

/// what was read, in order (compared with a second reading)
type Sig = Vec<(Rid, String, bool, i128)>;

struct Read {
    stars: i128,
    counted: i128,
    top: Option<Top>,
    truncated: bool,
    seen: i128,
    full: bool,
    foreign: bool,
    sig: Sig,
}

fn repo_params(page: i128) -> [(&'static str, String); 4] {
    [
        ("type", "owner".into()),
        ("per_page", "100".into()),
        ("page", page.to_string()),
        ("sort", "full_name".into()),
    ]
}

/// Read the repository list once. `None` if the account is gone.
fn read_repos(client: &mut dyn Api, login: &str, max_pages: i128, owner_id: Option<i128>) -> Res<Option<Read>> {
    let (mut stars, mut counted, mut top, mut truncated, mut page, mut first_full, mut foreign) = (0i128, 0i128, None::<Top>, false, 1i128, false, false);
    let mut seen_all: HashSet<Rid> = HashSet::new();
    let mut sig: Sig = Vec::new();
    let base = format!("/users/{}/repos", quote(login));
    loop {
        let repos = match client.get(&base, &repo_params(page))? {
            None => return Ok(None), // the account disappeared between the requests
            Some(Value::Arr(a)) => a,
            Some(_) => return api("GitHub repository list gave an unexpected answer"),
        };
        if page == 1 {
            first_full = repos.len() >= 100;
        }
        for r in &repos {
            if !r.is_obj() {
                continue;
            }
            let name = match r.get("name") {
                Some(Value::Str(n)) if ok_repo(n) => n.as_str(),
                _ => continue,
            };
            let oid = r.get("owner").filter(|o| o.is_obj()).and_then(|o| count(o.get("id")));
            if let (Some(want), Some(got)) = (owner_id, oid) {
                if got != want {
                    foreign = true; // the login now belongs to another account than the profile read a moment ago
                }
            }
            let rid = count(r.get("id")).map_or_else(|| Rid::Name(name.to_lowercase()), Rid::Id);
            if !seen_all.insert(rid.clone()) {
                continue;
            }
            let fork = r.get("fork").is_some_and(Value::truthy);
            let s = int0(r.get("stargazers_count"));
            sig.push((rid, name.to_string(), fork, s));
            if fork {
                continue;
            }
            stars += s;
            counted += 1;
            let better = match &top {
                None => true,
                Some(t) => s > t.stars || (s == t.stars && name.to_lowercase() < t.name.to_lowercase()),
            };
            if better {
                top = Some(Top {
                    name: name.to_string(),
                    stars: s,
                    description: text_of(r.get("description"), DESC_MAX),
                });
            }
        }
        if repos.len() < 100 {
            break;
        }
        if page >= max_pages {
            let more = match client.get(&base, &repo_params(page + 1))? {
                None => return Ok(None),
                Some(Value::Arr(a)) => a,
                Some(_) => return api("GitHub repository list gave an unexpected answer"),
            };
            truncated = !more.is_empty();
            break;
        }
        page += 1;
    }
    Ok(Some(Read {
        stars,
        counted,
        top,
        truncated,
        seen: seen_all.len() as i128,
        full: first_full,
        foreign,
        sig,
    }))
}

// ── collect_user ──────────────────────────────────────
/// Return one row, or `None` if the login does not exist.
/// The list of repositories is read page by page, so it can shift while it is read. Two checks guard the total:
/// (1) the number read must equal the profile's public_repos; (2) when the first page was full (100 repositories or more) or the total is a lower
/// bound, the list is read a second time and both readings must be identical (and both must stop at the same place). On a mismatch it starts
/// over (3 tries), then stops with an API error rather than give a wrong total.
pub fn collect_user(client: &mut dyn Api, login: &str, max_pages: i128) -> Res<Option<Row>> {
    let login = check_login(login)?;
    let mut last: Option<(Value, String, Read, Option<i128>)> = None;
    for attempt in 1..=3 {
        let u = match client.get(&format!("/users/{}", quote(&login)), &[])? {
            Some(u) if u.is_obj() => u,
            _ => return Ok(None),
        };
        let real = if ok_login_value(u.get("login")) {
            u.get("login").and_then(Value::as_str).unwrap_or(&login).to_string()
        } else {
            login.clone()
        };
        let uid = count(u.get("id"));
        let Some(got) = read_repos(client, &real, max_pages, uid)? else {
            return Ok(None);
        };
        let expected = count(u.get("public_repos"));
        let mut count_ok = match expected {
            None => true,
            // a lower bound: there is at least one more repository than were read (that is why it was cut off)
            Some(e) if got.truncated => got.seen < e,
            Some(e) => e == got.seen,
        };
        count_ok = count_ok && !got.foreign;
        let mut stable = count_ok;
        if count_ok && (got.full || got.truncated) {
            // a full first page (100 or more): read twice, also a lower-bound total
            let Some(again) = read_repos(client, &real, max_pages, uid)? else {
                return Ok(None);
            };
            stable = again.sig == got.sig && again.truncated == got.truncated && !again.foreign;
        }
        if stable {
            last = Some((u, real, got, expected));
            break;
        }
        if attempt == 3 {
            let e = expected.map_or("None".to_string(), |e| e.to_string());
            return api(format!(
                "the repository list of {real} kept changing while reading (profile says {e}, read {}). Try again later",
                got.seen
            ));
        }
    }
    let (u, real, got, expected) = last.expect("the loop either breaks with a result or returns");
    Ok(Some(Row {
        login: real,
        id: count(u.get("id")),
        name: text_of(u.get("name"), 100),
        is_org: u.get("type").and_then(Value::as_str) == Some("Organization"),
        public_repos: expected,
        stars: got.stars,
        repos_counted: Some(got.counted),
        top_repo: got.top,
        truncated: got.truncated,
        rank: 0,
        change: None,
    }))
}
