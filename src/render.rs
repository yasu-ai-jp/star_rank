//! Write the ranking as a standalone HTML page and as a Markdown table.
//! 順位表を HTML 1枚と Markdown の表に書き出す。
//!
//! 目次: 共通 / render_html / Markdown のエスケープ / render_md

use crate::data::{validate_data, Row};
use crate::error::Res;
use crate::json::Value;
use crate::pytext::{comma, html_escape as e, quote, squash};

// ── 共通 ──────────────────────────────────────────────
fn gh(login: &str, repo: Option<&str>) -> String {
    let p = format!("https://github.com/{}", quote(login));
    match repo {
        Some(r) => format!("{p}/{}", quote(r)),
        None => p,
    }
}

fn change_text(c: Option<i128>) -> String {
    match c {
        None => String::new(),
        Some(c) if c > 0 => format!("+{}", comma(c)),
        Some(0) => "±0".to_string(),
        Some(c) => comma(c),
    }
}

// ── render_html ───────────────────────────────────────
fn html_row(r: &Row) -> String {
    let top_html = match &r.top_repo {
        None => String::new(),
        Some(t) => {
            let desc = if t.description.is_empty() {
                String::new()
            } else {
                format!("<div class=\"d\">{}</div>", e(&t.description))
            };
            format!(
                "<a href=\"{}\" rel=\"noopener noreferrer\">{}</a> <span class=\"n\">★{}</span>{}",
                e(&gh(&r.login, Some(&t.name))),
                e(&t.name),
                comma(t.stars),
                desc
            )
        }
    };
    let name = if r.name.is_empty() {
        String::new()
    } else {
        format!("<div class=\"d\">{}</div>", e(&r.name))
    };
    format!(
        "<tr><td class=\"r\">{}</td><td><a href=\"{}\" rel=\"noopener noreferrer\">{}</a>{}</td><td class=\"r\">{}{}</td><td class=\"r\">{}</td><td>{}</td></tr>",
        r.rank,
        e(&gh(&r.login, None)),
        e(&r.login),
        name,
        comma(r.stars),
        if r.truncated { " *" } else { "" },
        e(&change_text(r.change)),
        top_html
    )
}

const HTML_HEAD: &str = "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">
<meta name=\"referrer\" content=\"no-referrer\">
<title>";

const HTML_STYLE: &str = "</title>
<style>
body{font-family:system-ui,-apple-system,\"Hiragino Sans\",\"Noto Sans JP\",sans-serif;margin:16px;color:#1b1b1b;background:#fff}
h1{font-size:1.3rem;margin:0 0 4px} p.m{color:#555;font-size:.85rem;margin:0 0 12px}
.w{overflow-x:auto} table{border-collapse:collapse;width:100%;font-size:.9rem}
th,td{border-bottom:1px solid #e3e3e3;padding:6px 8px;text-align:left;vertical-align:top}
th{background:#f6f6f6;font-weight:600} td.r,th.r{text-align:right;white-space:nowrap}
.d{color:#666;font-size:.8rem} .n{color:#666} a{color:#0a58ca;text-decoration:none}
</style>
</head>
<body>
<h1>";

/// The HTML page. The data is checked first (it may be an edited file).
pub fn render_html(d: &Value, title: &str) -> Res<String> {
    let d = validate_data(d)?;
    let rows: Vec<String> = d.users.iter().map(html_row).collect();
    let note = if d.users.iter().any(|r| r.truncated) {
        " * = more than the counted pages of repositories; the total is a lower bound."
    } else {
        ""
    };
    let when = if d.generated_at.is_empty() { "unknown" } else { d.generated_at.as_str() };
    let mut o = String::new();
    o.push_str(HTML_HEAD);
    o.push_str(&e(title));
    o.push_str(HTML_STYLE);
    o.push_str(&e(title));
    o.push_str("</h1>\n<p class=\"m\">Total stars of each account's own public repositories (forks excluded). ");
    o.push_str(if d.saved {
        "Source: a saved JSON file, re-rendered (the values are not checked against GitHub). Updated "
    } else {
        "Source: GitHub REST API. Updated "
    });
    o.push_str(&e(when));
    o.push_str(" (UTC).");
    o.push_str(&e(note));
    o.push_str("</p>\n<div class=\"w\"><table>\n<thead><tr><th class=\"r\">#</th><th>Account</th><th class=\"r\">Stars</th><th class=\"r\">Change</th><th>Top repository</th></tr></thead>\n<tbody>\n");
    o.push_str(&rows.join("\n"));
    o.push_str("\n</tbody>\n</table></div>\n</body>\n</html>\n");
    Ok(o)
}

// ── Markdown のエスケープ ─────────────────────────────
// ( ) are not escaped: a backslash before ) would become part of an autolinked URL
fn md_special(c: char) -> bool {
    matches!(
        c,
        '\\' | '`' | '*' | '_' | '{' | '}' | '[' | ']' | '<' | '>' | '#' | '+' | '!' | '|' | '~' | '&'
    )
}

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Does `lit` (lower case ASCII) match the characters at `i`, ignoring case?
fn at(t: &[char], i: usize, lit: &str) -> bool {
    let l: Vec<char> = lit.chars().collect();
    i + l.len() <= t.len() && t[i..i + l.len()].iter().zip(&l).all(|(a, b)| a.to_ascii_lowercase() == *b)
}

/// Escape Markdown. Text that a Markdown viewer would turn into a link (a URL or an e-mail address) is broken on purpose by
/// escaping the ':' of 'https://', the '.' after 'www' and the '@' (escaping every symbol inside a URL would instead put a backslash
/// into the link). Some viewers still make a mailto link of an address.
pub fn md_escape(s: &str) -> String {
    let mut esc = String::new();
    for c in squash(s).chars() {
        if md_special(c) {
            esc.push('\\');
        }
        esc.push(c);
    }
    let t: Vec<char> = esc.chars().collect();
    let mut o = String::new();
    let mut i = 0;
    while i < t.len() {
        let behind_ok = i == 0 || !word_char(t[i - 1]);
        if behind_ok {
            // (https?|ftp) ':' followed by '//'
            let scheme = if at(&t, i, "https") && at(&t, i + 5, "://") {
                Some(5)
            } else if at(&t, i, "http") && at(&t, i + 4, "://") {
                Some(4)
            } else if at(&t, i, "ftp") && at(&t, i + 3, "://") {
                Some(3)
            } else {
                None
            };
            if let Some(n) = scheme {
                o.extend(&t[i..i + n]);
                o.push_str("\\:");
                i += n + 1;
                continue;
            }
            if at(&t, i, "www") && at(&t, i + 3, ".") {
                o.extend(&t[i..i + 3]);
                o.push('\\');
                i += 3;
                continue;
            }
        }
        if t[i] == '@' {
            o.push_str("\\@");
        } else {
            o.push(t[i]);
        }
        i += 1;
    }
    o
}

// ── render_md ─────────────────────────────────────────
/// The Markdown table. The data is checked first (it may be an edited file).
pub fn render_md(d: &Value, title: &str) -> Res<String> {
    let d = validate_data(d)?;
    let when = if d.generated_at.is_empty() { "unknown" } else { d.generated_at.as_str() };
    let mut out = vec![
        format!("# {}", md_escape(title)),
        String::new(),
        format!(
            "Total stars of own public repositories (forks excluded). Updated {} (UTC).{}",
            md_escape(when),
            if d.saved {
                " Re-rendered from a saved JSON file (the values are not checked against GitHub)."
            } else {
                ""
            }
        ),
        String::new(),
        "| # | Account | Stars | Change | Top repository |".to_string(),
        "|---:|---|---:|---:|---|".to_string(),
    ];
    for r in &d.users {
        let mut t = String::new();
        if let Some(top) = &r.top_repo {
            t = format!("[{}]({}) ★{}", md_escape(&top.name), gh(&r.login, Some(&top.name)), comma(top.stars));
            if !top.description.is_empty() {
                t.push_str(" — ");
                t.push_str(&md_escape(&top.description));
            }
        }
        let mut acc = format!("[{}]({})", md_escape(&r.login), gh(&r.login, None));
        if !r.name.is_empty() {
            acc.push(' ');
            acc.push_str(&md_escape(&r.name));
        }
        let mark = if r.truncated { " \\*" } else { "" };
        out.push(format!(
            "| {} | {} | {}{} | {} | {} |",
            r.rank,
            acc,
            comma(r.stars),
            mark,
            md_escape(&change_text(r.change)),
            t
        ));
    }
    Ok(out.join("\n") + "\n")
}
