//! Small text helpers that behave like the Python functions the original used
//! (str.split, str.strip, "{:,}", html.escape, urllib.parse.quote, int(), float() ...).
//! 元の Python が使っていた関数と同じ動きにする小さな部品。
//!
//! 目次: 空白 / 数の書式 / エスケープ・URL / 数と文字列の読み取り / パス

use crate::json::Value;
use caseless::default_case_fold_str;
use std::path::{Component, Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

// ── 空白 ──────────────────────────────────────────────
/// Python's str.isspace(): the Unicode White_Space characters plus U+001C-U+001F.
pub fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// str.strip()
pub fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

/// " ".join(s.split())
pub fn squash(s: &str) -> String {
    s.split(is_py_space).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The original's `_text`: a value that is not text becomes "", whitespace is squashed, and a long text is cut with "…".
pub fn text_of(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        Some(Value::Str(s)) => squash(s),
        _ => String::new(),
    };
    if s.chars().count() <= n {
        s
    } else {
        let mut t: String = s.chars().take(n - 1).collect();
        t.push('…');
        t
    }
}

// ── 数の書式 ──────────────────────────────────────────
/// f"{n:,}"
pub fn comma(n: i128) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

// ── エスケープ・URL ───────────────────────────────────
/// html.escape(s, quote=True)
pub fn html_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#x27;"),
            _ => o.push(c),
        }
    }
    o
}

fn pct(s: &str, safe_slash: bool, plus: bool) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~') || (safe_slash && b == b'/');
        if keep {
            o.push(b as char);
        } else if plus && b == b' ' {
            o.push('+');
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// urllib.parse.quote(s)  (safe="/")
pub fn quote(s: &str) -> String {
    pct(s, true, false)
}

/// urllib.parse.urlencode(params)
pub fn urlencode(params: &[(&str, String)]) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{}={}", pct(k, false, true), pct(v, false, true)))
        .collect::<Vec<_>>()
        .join("&")
}

/// repr() of a str, for labels of the self test
pub fn py_repr(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut o = String::new();
    o.push(q);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if c == q => {
                o.push('\\');
                o.push(c)
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push(q);
    o
}

// ── 数と文字列の読み取り ──────────────────────────────
/// The first character (the zero) of each block of ten decimal digits (Unicode category Nd, Unicode 13).
/// Python's int() and float() read all of them (for example full-width digits typed with a Japanese keyboard).
const DIGIT_ZEROS: &[u32] = &[
    0x30, 0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xDE6, 0xE50, 0xED0, 0xF20, 0x1040, 0x1090, 0x17E0, 0x1810,
    0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10, 0x104A0, 0x10D30, 0x11066,
    0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450, 0x114D0, 0x11650, 0x116C0, 0x11730, 0x118E0, 0x11950, 0x11C50, 0x11D50, 0x11DA0, 0x16A60, 0x16B50, 0x1D7CE,
    0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E950, 0x1FBF0,
];

/// Turn decimal digits of any script into ASCII digits (what int() and float() do before they read a number)
pub fn ascii_digits(s: &str) -> String {
    s.chars()
        .map(|c| {
            let cp = c as u32;
            DIGIT_ZEROS
                .iter()
                .find(|&&z| cp >= z && cp < z + 10)
                .and_then(|&z| char::from_digit(cp - z, 10))
                .unwrap_or(c)
        })
        .collect()
}

fn underscores_ok(body: &str) -> bool {
    // Python allows a single "_" between digits only
    let b: Vec<char> = body.chars().collect();
    for (i, &c) in b.iter().enumerate() {
        if c == '_' && !(i > 0 && i + 1 < b.len() && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit()) {
            return false;
        }
    }
    true
}

/// int(s) for argparse
pub fn py_int(s: &str) -> Option<i128> {
    let t = ascii_digits(py_strip(s));
    let t = t.as_str();
    let (neg, body) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if body.is_empty() || !body.chars().all(|c| c.is_ascii_digit() || c == '_') || !underscores_ok(body) {
        return None;
    }
    let n: i128 = body.replace('_', "").parse().ok()?;
    Some(if neg { -n } else { n })
}

/// float(s) for argparse
pub fn py_float(s: &str) -> Option<f64> {
    let t = ascii_digits(py_strip(s));
    let t = t.as_str();
    if !underscores_ok(t) {
        return None;
    }
    let u = t.replace('_', "");
    if u.is_empty() || u.contains(char::is_whitespace) {
        return None;
    }
    // Rust accepts the same words as Python (inf, infinity, nan, with a sign, any case); reject what Python rejects
    u.parse::<f64>().ok()
}

// ── パス ──────────────────────────────────────────────
/// os.path.realpath (not strict: the part of the path that does not exist is kept as written)
pub fn realpath(p: &str) -> PathBuf {
    let mut todo: Vec<std::ffi::OsString> = Vec::new();
    let mut out = PathBuf::new();
    let path = Path::new(p);
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let comps: Vec<Component> = abs.components().collect();
    for c in comps.iter().rev() {
        todo.push(c.as_os_str().to_os_string());
    }
    let mut hops = 0;
    while let Some(c) = todo.pop() {
        let cp = Path::new(&c);
        match cp.components().next() {
            Some(Component::Prefix(_)) | Some(Component::RootDir) => {
                out.push(&c);
                continue;
            }
            Some(Component::CurDir) | None => continue,
            Some(Component::ParentDir) => {
                out.pop();
                continue;
            }
            _ => {}
        }
        let cand = out.join(&c);
        match std::fs::symlink_metadata(&cand) {
            Ok(m) if m.file_type().is_symlink() => {
                hops += 1;
                if hops > 40 {
                    out = cand;
                    continue;
                }
                if let Ok(t) = std::fs::read_link(&cand) {
                    if t.is_absolute() {
                        out = PathBuf::new();
                    }
                    for tc in t.components().rev() {
                        todo.push(tc.as_os_str().to_os_string());
                    }
                } else {
                    out = cand;
                }
            }
            _ => out = cand,
        }
    }
    out
}

/// unicodedata.normalize("NFC", os.path.normcase(os.path.realpath(p))).casefold()
pub fn path_key(p: &str) -> String {
    let rp = realpath(p).to_string_lossy().into_owned();
    let rp = if cfg!(windows) { windows_name(&rp) } else { rp.as_str() };
    let nfc: String = rp.nfc().collect();
    default_case_fold_str(&nfc)
}

/// Windows drops the periods and spaces at the end of a file name ("rank.json." is "rank.json"): compare names the same way
pub fn windows_name(p: &str) -> &str {
    p.trim_end_matches(['.', ' '])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(comma(1234567), "1,234,567");
        assert_eq!(comma(-1234), "-1,234");
        assert_eq!(comma(0), "0");
        assert_eq!(squash(" a \u{a0} b\n"), "a b");
        assert_eq!(windows_name("D:\\x\\rank.json. ."), "D:\\x\\rank.json");
        assert_eq!(py_int("+5"), Some(5));
        assert_eq!(py_int("1_0"), Some(10));
        assert_eq!(py_int("1__0"), None);
        assert_eq!(py_float("nan").map(|x| x.is_nan()), Some(true));
        assert_eq!(py_int("\u{ff11}\u{ff10}"), Some(10));
        assert_eq!(py_float("\u{ff10}.\u{ff15}"), Some(0.5));
        assert_eq!(py_int("\u{0661}\u{0662}"), Some(12));
        assert_eq!(urlencode(&[("q", "a b/c".to_string()), ("page", "1".to_string())]), "q=a+b%2Fc&page=1");
    }
}
