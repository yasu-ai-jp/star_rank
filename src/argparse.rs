//! The command line, read the way Python's argparse reads it (abbreviations of long options, `--opt=value`, negative numbers as
//! values, the same error words and exit code 2).
//! コマンドラインを Python の argparse と同じように読む(長い名前の省略・`--opt=値`・負の数も値・同じ言い回しの誤りと終了コード 2)。
//!
//! 目次: Args / OPTIONS / parse

use crate::pytext::{py_float, py_int, py_repr};
use std::io::Write;

#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    pub users: Option<String>,
    pub search: Option<String>,
    pub from_json: Option<String>,
    pub max: i128,
    pub max_pages: i128,
    pub prev: Option<String>,
    pub out_json: Option<String>,
    pub out_html: Option<String>,
    pub out_md: Option<String>,
    pub title: String,
    pub wait: f64,
    pub selftest: bool,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            users: None,
            search: None,
            from_json: None,
            max: 100,
            max_pages: 10,
            prev: None,
            out_json: None,
            out_html: None,
            out_md: None,
            title: "GitHub star ranking".to_string(),
            wait: 0.0,
            selftest: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Str,
    Int,
    Float,
    Flag,
}

/// (option, kind, member of the "only one of these" group)
const OPTIONS: &[(&str, Kind, bool)] = &[
    ("--users", Kind::Str, true),
    ("--search", Kind::Str, true),
    ("--from-json", Kind::Str, true),
    ("--max", Kind::Int, false),
    ("--max-pages", Kind::Int, false),
    ("--prev", Kind::Str, false),
    ("--json", Kind::Str, false),
    ("--html", Kind::Str, false),
    ("--md", Kind::Str, false),
    ("--title", Kind::Str, false),
    ("--wait", Kind::Float, false),
    ("--selftest", Kind::Flag, false),
];

pub const USAGE: &str = "usage: star_rank [-h]
                 [--users USERS | --search SEARCH | --from-json FROM_JSON]
                 [--max MAX] [--max-pages MAX_PAGES] [--prev PREV]
                 [--json OUT_JSON] [--html OUT_HTML] [--md OUT_MD]
                 [--title TITLE] [--wait WAIT] [--selftest]
";

const HELP: &str = "
Rank GitHub users by total stars of their own public repositories.

options:
  -h, --help            show this help message and exit
  --users USERS         text file, one GitHub login per line ('#' = comment)
  --search SEARCH       GitHub user search query, e.g. 'location:Japan'
  --from-json FROM_JSON
                        render an existing JSON data file (no network)
  --max MAX             max users from --search (1-1000, default 100)
  --max-pages MAX_PAGES
                        max pages of 100 repositories per user (1-50, default
                        10)
  --prev PREV           earlier JSON data file; adds the change in stars
  --json OUT_JSON       write the data as JSON
  --html OUT_HTML       write a standalone HTML page
  --md OUT_MD           write a Markdown table
  --title TITLE         page title
  --wait WAIT           seconds to wait between API requests (default 0)
  --selftest            run the offline self test
";

/// Python's `^-\d+$|^-\d*\.\d+$`: `\d` is a decimal digit of any script, and `$` also matches before a final newline
fn is_negative_number(s: &str) -> bool {
    let s = crate::pytext::ascii_digits(s.strip_suffix('\n').unwrap_or(s));
    let Some(r) = s.strip_prefix('-') else { return false };
    let all = |t: &str| !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit());
    match r.split_once('.') {
        None => all(r),
        Some((a, b)) => (a.is_empty() || all(a)) && all(b),
    }
}

/// Is this word an option (not a value)? / この語は値ではなく、オプションか
/// Same order as Python 3.10 argparse (`_parse_optional`): an option name, with or without `=value` and also abbreviated, is an option
/// even when the text after `=` has a space; `-h...` is the short help option; then a negative number or a text with a space is a value.
fn looks_like_option(s: &str) -> bool {
    if !s.starts_with('-') || s.len() <= 1 {
        return false;
    }
    if s.starts_with("-h") && !s.starts_with("--") {
        return true;
    }
    if s.starts_with("--") {
        let name = s.split_once('=').map_or(s, |(n, _)| n);
        if !matches!(lookup(name), Found::None) {
            return true;
        }
    }
    !is_negative_number(s) && !s.contains(' ')
}

enum Found<'a> {
    One(&'a str, Kind, bool),
    Help,
    None,
    Ambiguous(Vec<&'static str>),
}

fn lookup(name: &str) -> Found<'static> {
    if name == "--help" {
        return Found::Help;
    }
    if let Some(&(n, k, g)) = OPTIONS.iter().find(|o| o.0 == name) {
        return Found::One(n, k, g);
    }
    let mut hits: Vec<&'static str> = OPTIONS.iter().filter(|o| o.0.starts_with(name)).map(|o| o.0).collect();
    if "--help".starts_with(name) {
        hits.push("--help");
    }
    match hits.len() {
        0 => Found::None,
        1 if hits[0] == "--help" => Found::Help,
        1 => OPTIONS.iter().find(|o| o.0 == hits[0]).map_or(Found::None, |&(n, k, g)| Found::One(n, k, g)),
        _ => Found::Ambiguous(hits),
    }
}

/// Read the command line. `Err(code)` means that the help or an error message was already written and the program must end with that code.
pub fn parse(argv: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<Args, i32> {
    let mut fail = |msg: String| -> Result<Args, i32> {
        let _ = writeln!(err, "{USAGE}star_rank: error: {msg}");
        Err(2)
    };
    let mut a = Args::default();
    let mut group_seen: Vec<&str> = Vec::new();
    let mut extras: Vec<String> = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        i += 1;
        if arg == "--" {
            // no positional arguments exist, so the "--" and everything after it are left over
            extras.push(arg.clone());
            extras.extend(argv[i..].iter().cloned());
            break;
        }
        if arg == "-h" {
            let _ = write!(out, "{USAGE}{HELP}");
            return Err(0);
        }
        if arg.starts_with("-h") && !arg.starts_with("--") && arg.len() > 2 {
            // "-h=x" and "-hx": the help flag takes no value
            let v = &arg[2..];
            return fail(format!(
                "argument -h/--help: ignored explicit argument {}",
                py_repr(v.strip_prefix('=').unwrap_or(v))
            ));
        }
        if !arg.starts_with("--") {
            extras.push(arg.clone());
            continue;
        }
        let (name, explicit) = match arg.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (arg.as_str(), None),
        };
        let (opt, kind, grouped) = match lookup(name) {
            Found::Help => {
                if let Some(v) = explicit {
                    return fail(format!("argument -h/--help: ignored explicit argument {}", py_repr(&v)));
                }
                let _ = write!(out, "{USAGE}{HELP}");
                return Err(0);
            }
            Found::None => {
                extras.push(arg.clone());
                continue;
            }
            Found::Ambiguous(h) => return fail(format!("ambiguous option: {name} could match {}", h.join(", "))),
            Found::One(n, k, g) => (n, k, g),
        };
        let mut value = String::new();
        if kind == Kind::Flag {
            if let Some(v) = explicit {
                return fail(format!("argument {opt}: ignored explicit argument {}", py_repr(&v)));
            }
        } else {
            value = match explicit {
                Some(v) => v,
                None => match argv.get(i) {
                    Some(v) if !looks_like_option(v) => {
                        i += 1;
                        v.clone()
                    }
                    _ => return fail(format!("argument {opt}: expected one argument")),
                },
            };
        }
        match kind {
            Kind::Int if py_int(&value).is_none() => return fail(format!("argument {opt}: invalid int value: {}", py_repr(&value))),
            Kind::Float if py_float(&value).is_none() => return fail(format!("argument {opt}: invalid float value: {}", py_repr(&value))),
            _ => {}
        }
        if grouped {
            if let Some(other) = group_seen.iter().find(|o| **o != opt) {
                return fail(format!("argument {opt}: not allowed with argument {other}"));
            }
            group_seen.push(opt);
        }
        match opt {
            "--users" => a.users = Some(value),
            "--search" => a.search = Some(value),
            "--from-json" => a.from_json = Some(value),
            "--max" => a.max = py_int(&value).unwrap_or(0),
            "--max-pages" => a.max_pages = py_int(&value).unwrap_or(0),
            "--prev" => a.prev = Some(value),
            "--json" => a.out_json = Some(value),
            "--html" => a.out_html = Some(value),
            "--md" => a.out_md = Some(value),
            "--title" => a.title = value,
            "--wait" => a.wait = py_float(&value).unwrap_or(0.0),
            _ => a.selftest = true,
        }
    }
    if !extras.is_empty() {
        return fail(format!("unrecognized arguments: {}", extras.join(" ")));
    }
    Ok(a)
}
