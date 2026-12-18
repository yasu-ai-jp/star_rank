//! Read-only GET client for the GitHub REST API.
//! 読むだけの GitHub API の口。
//!
//! The token goes only in the Authorization header of a request to https://api.github.com; a redirect to any other host is
//! refused. The network part (`Transport`) is a small trait so that the self test can run without any connection.
//! トークンは api.github.com への要求の Authorization にだけ付ける。ほかのホストへのリダイレクトは断る。
//! 通信の部分(Transport)は差し替えられる形で、自己検査は本物の通信をしない。
//!
//! 目次: Api / Transport・RawResponse / UreqTransport / Client

use crate::error::{api, Res};
use crate::json::{self, Value};
use crate::pytext::urlencode;
use std::collections::HashMap;
use std::time::Duration;

pub const API: &str = "https://api.github.com";

/// What the rest of the program asks of GitHub (the self test gives it a fake)
/// 残りの部分が GitHub に頼む事(自己検査では偽物を渡す)
pub trait Api {
    /// `Ok(None)` is HTTP 404
    fn get(&mut self, path: &str, params: &[(&str, String)]) -> Res<Option<Value>>;
}

pub struct RawResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl RawResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// One request, no redirect followed. `Err` carries the name of the error class (as shown in "network or response error ...").
pub trait Transport {
    fn get(&mut self, url: &str, headers: &[(String, String)]) -> Result<RawResponse, String>;
}

// ── UreqTransport ─────────────────────────────────────
pub struct UreqTransport {
    agent: ureq::Agent,
    /// set when the proxy named in the environment cannot be used: every request then fails before anything is sent
    proxy_error: bool,
}

/// The proxy for HTTPS requests, as Python's urllib picks it (see `proxy_value_from_vars`: the name is matched in any case, a small-letter
/// `https_proxy` wins, and an empty small-letter one means "no proxy"). `ALL_PROXY`, `HTTP_PROXY` and `NO_PROXY` are not read.
/// `Err(())` when the value cannot be read as text or is not a plain `http://` proxy that this program can use (for example `socks5://`):
/// the run must then stop before any request, never connect directly.
fn proxy_of(value: Option<&std::ffi::OsStr>) -> Result<Option<ureq::Proxy>, ()> {
    let Some(v) = value else { return Ok(None) };
    let v = v.to_str().ok_or(())?;
    if v.is_empty() {
        return Ok(None);
    }
    if let Some((scheme, _)) = v.split_once("://") {
        if !scheme.eq_ignore_ascii_case("http") {
            return Err(());
        }
    }
    let proxy = ureq::Proxy::new(v).map_err(|_| ())?;
    // a port that is written but cannot be used (65536 and up, or 0) must stop the run: ureq reads it as "no port" and would connect to port 80
    // (a port left empty, `host:`, is "no port" and stays valid, as in Python)
    if let Some(a) = proxy.uri().authority() {
        if !written_port_is_usable(a.as_str()) {
            return Err(());
        }
    }
    Ok(Some(proxy))
}

/// `authority` is `[user:password@]host[:port]` (the host may be `[::1]`). A port that is written must be 1 to 65535 and digits only;
/// no port, or an empty one (`host:`), is fine (the default port is used).
fn written_port_is_usable(authority: &str) -> bool {
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let port = if host_port.starts_with('[') {
        match host_port.split_once(']') {
            Some((_, rest)) => rest.strip_prefix(':'),
            None => return false,
        }
    } else {
        host_port.rsplit_once(':').map(|(_, p)| p)
    };
    match port {
        None | Some("") => true,
        Some(p) => p.bytes().all(|c| c.is_ascii_digit()) && matches!(p.parse::<u16>(), Ok(1..)),
    }
}

/// The HTTPS proxy value out of a list of environment variables, as Python's `urllib.request.getproxies_environment()` picks it.
/// Pass 1: every variable whose name is `<anything in any case>_proxy` with the part before `_proxy` equal to `https` in any case
/// (`https_proxy`, `HTTPS_PROXY`, `Https_Proxy`, ...) and whose value is not empty sets the proxy (a later one in the list wins).
/// Pass 2: among them, a variable whose `_proxy` part is in small letters (`https_proxy`, `HTTPS_proxy`) sets the proxy when not empty
/// and removes it when empty, so an empty small-letter variable means "no proxy" and hides every other spelling.
/// On Windows Python sees all names in capitals, so only pass 1 applies (`windows` = true).
/// `None` = no proxy.
fn proxy_value_from_vars(vars: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>, windows: bool) -> Option<std::ffi::OsString> {
    let mut found: Vec<(bool, std::ffi::OsString)> = Vec::new(); // (small-letter `_proxy`, value)
    for (name, value) in vars {
        let Some(name) = name.to_str() else { continue };
        let chars: Vec<char> = name.chars().collect();
        if chars.len() <= 5 || chars[chars.len() - 6] != '_' {
            continue;
        }
        let tail: String = chars[chars.len() - 5..].iter().collect();
        let head: String = chars[..chars.len() - 6].iter().collect();
        if !tail.eq_ignore_ascii_case("proxy") || !head.eq_ignore_ascii_case("https") {
            continue;
        }
        let small = !windows && tail == "proxy";
        found.push((small, value));
    }
    let mut proxy: Option<std::ffi::OsString> = None;
    for (_, v) in &found {
        if !v.is_empty() {
            proxy = Some(v.clone());
        }
    }
    for (small, v) in &found {
        if *small {
            proxy = if v.is_empty() { None } else { Some(v.clone()) };
        }
    }
    proxy
}

fn proxy_value_from_env() -> Option<std::ffi::OsString> {
    proxy_value_from_vars(std::env::vars_os(), cfg!(windows))
}

impl Default for UreqTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl UreqTransport {
    pub fn new() -> Self {
        Self::build(proxy_of(proxy_value_from_env().as_deref()))
    }

    /// No proxy at all, whatever the environment says (for the tests that talk to this computer only)
    pub fn without_proxy() -> Self {
        Self::build(Ok(None))
    }

    #[allow(deprecated)] // the ring provider has no post-quantum key exchange; GitHub's API does not need it
    fn build(proxy: Result<Option<ureq::Proxy>, ()>) -> Self {
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(provider)
            .build();
        let (proxy, proxy_error) = match proxy {
            Ok(p) => (p, false),
            Err(()) => (None, true),
        };
        let config = ureq::Agent::config_builder()
            .proxy(proxy) // always set, so that ureq's own reading of ALL_PROXY / HTTP_PROXY / NO_PROXY never applies
            .tls_config(tls)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build();
        UreqTransport {
            agent: config.into(),
            proxy_error,
        }
    }
}

impl Transport for UreqTransport {
    fn get(&mut self, url: &str, headers: &[(String, String)]) -> Result<RawResponse, String> {
        if self.proxy_error {
            return Err("ProxyError".to_string());
        }
        let mut req = self.agent.get(url);
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let resp = req.call().map_err(|e| ureq_name(&e))?;
        let status = resp.status().as_u16();
        let hdrs = resp
            .headers()
            .iter()
            .map(|(k, v)| (k.as_str().to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
            .collect();
        // Only an answer that is a success has its body read. Any other status is judged by its status and headers alone (as the Python
        // version does), so a 404 stays "not found" even if the body would not arrive.
        let body = if (200..=299).contains(&status) {
            resp.into_body()
                .with_config()
                .limit(256 * 1024 * 1024)
                .read_to_vec()
                .map_err(|e| ureq_name(&e))?
        } else {
            Vec::new()
        };
        Ok(RawResponse { status, headers: hdrs, body })
    }
}

fn ureq_name(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => "TimeoutError",
        ureq::Error::Io(_) => "OSError",
        ureq::Error::BodyExceedsLimit(_) => "ValueError",
        _ => "URLError",
    }
    .to_string()
}

// ── Client ────────────────────────────────────────────
pub struct Client {
    token: String,
    pub wait: f64,
    pub requests: u32,
    base: String,
    transport: Box<dyn Transport>,
    sleeper: Box<dyn FnMut(f64)>,
}

const MAX_REPEATS: u32 = 4;
const MAX_REDIRECTIONS: usize = 10;

/// Join a Location header to the URL it came with, as urllib.parse.urljoin does (a fragment is dropped: it is never sent)
fn urljoin(base: &str, loc: &str) -> String {
    let split_scheme = |s: &str| -> Option<usize> {
        s.find("://")
            .filter(|&i| i > 0 && s[..i].chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)))
    };
    let no_frag = |s: &str| s.split('#').next().unwrap_or("").to_string();
    if loc.is_empty() {
        return no_frag(base);
    }
    if split_scheme(loc).is_some() {
        return no_frag(loc);
    }
    let sch_i = base.find("://").unwrap_or(0);
    let (scheme, rest) = (&base[..sch_i], &base[(sch_i + 3).min(base.len())..]);
    if let Some(r) = loc.strip_prefix("//") {
        return no_frag(&format!("{scheme}://{r}"));
    }
    let rest = rest.split('#').next().unwrap_or("");
    let host_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, tail) = (&rest[..host_end], &rest[host_end..]);
    let (base_path, base_query) = match tail.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (tail, None),
    };
    let loc = loc.split('#').next().unwrap_or("");
    let (loc_path, loc_query) = match loc.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (loc, None),
    };
    let (path, query) = if loc_path.is_empty() {
        (base_path.to_string(), if loc.starts_with('?') { loc_query } else { base_query })
    } else if loc_path.starts_with('/') {
        (loc_path.to_string(), loc_query)
    } else {
        let dir = &base_path[..base_path.rfind('/').map_or(0, |i| i + 1)];
        (format!("{}{loc_path}", if dir.is_empty() { "/" } else { dir }), loc_query)
    };
    let mut segs: Vec<&str> = Vec::new();
    let parts: Vec<&str> = path.split('/').collect();
    for (i, seg) in parts.iter().enumerate() {
        match *seg {
            "." => {
                if i + 1 == parts.len() {
                    segs.push("");
                }
            }
            ".." => {
                if segs.len() > 1 {
                    segs.pop();
                }
                if i + 1 == parts.len() {
                    segs.push("");
                }
            }
            x => segs.push(x),
        }
    }
    let path = segs.join("/");
    let path = if path.is_empty() { "/".to_string() } else { path };
    format!("{scheme}://{host}{path}{}", query.map(|q| format!("?{q}")).unwrap_or_default())
}

impl Client {
    pub fn new(token: Option<String>, wait: f64) -> Client {
        Client::with_transport(
            token,
            wait,
            API,
            Box::new(UreqTransport::new()),
            Box::new(|s| std::thread::sleep(Duration::from_secs_f64(s))),
        )
    }

    /// For the self test and for tests with a local server: another transport, another sleeping function, another base URL
    pub fn with_transport(token: Option<String>, wait: f64, base: &str, transport: Box<dyn Transport>, sleeper: Box<dyn FnMut(f64)>) -> Client {
        Client {
            token: token.unwrap_or_default(),
            wait,
            requests: 0,
            base: base.to_string(),
            transport,
            sleeper,
        }
    }

    fn inside(&self, url: &str) -> bool {
        url == self.base || url.strip_prefix(&self.base).is_some_and(|r| r.starts_with('/'))
    }
}

impl Api for Client {
    fn get(&mut self, path: &str, params: &[(&str, String)]) -> Res<Option<Value>> {
        if !path.starts_with('/') {
            return api("internal: path must start with /");
        }
        let mut url = format!("{}{}", self.base, path);
        if !params.is_empty() {
            url = format!("{url}?{}", urlencode(params));
        }
        let mut headers = vec![
            ("Accept".to_string(), "application/vnd.github+json".to_string()),
            ("X-GitHub-Api-Version".to_string(), "2022-11-28".to_string()),
            ("User-Agent".to_string(), "star_rank".to_string()),
        ];
        if !self.token.is_empty() {
            headers.push(("Authorization".to_string(), format!("Bearer {}", self.token)));
        }
        if self.requests > 0 && self.wait > 0.0 {
            (self.sleeper)(self.wait);
        }
        self.requests += 1;
        let mut visited: HashMap<String, u32> = HashMap::new();
        loop {
            let resp = match self.transport.get(&url, &headers) {
                Ok(r) => r,
                Err(name) => return api(format!("network or response error for {path}: {name}")),
            };
            let code = resp.status;
            match code {
                200..=299 => {
                    let Ok(text) = String::from_utf8(resp.body) else {
                        return api(format!("network or response error for {path}: UnicodeDecodeError"));
                    };
                    return match json::parse(&text) {
                        Ok((v, _)) => Ok(Some(v)),
                        Err(f) => api(format!("network or response error for {path}: {}", f.name())),
                    };
                }
                301 | 302 | 303 | 307 | 308 if resp.header("location").is_some() => {
                    let newurl = urljoin(&url, resp.header("location").unwrap_or(""));
                    let scheme_ok = newurl.starts_with("http://") || newurl.starts_with("https://") || newurl.starts_with("ftp://");
                    if scheme_ok && !self.inside(&newurl) {
                        return api(format!("refused a redirect outside {} (HTTP {code})", self.base));
                    }
                    if !scheme_ok || visited.get(&newurl).copied().unwrap_or(0) >= MAX_REPEATS || visited.len() >= MAX_REDIRECTIONS {
                        return api(format!("GitHub API answered HTTP {code} for {path}"));
                    }
                    if self.wait > 0.0 {
                        (self.sleeper)(self.wait); // --wait also holds back the request that follows a redirect
                    }
                    *visited.entry(newurl.clone()).or_insert(0) += 1;
                    url = newurl;
                }
                404 => return Ok(None),
                _ => {
                    let remaining = resp.header("X-RateLimit-Remaining");
                    let retry = resp.header("Retry-After");
                    if code == 403 || code == 429 {
                        if let Some(r) = retry.filter(|r| !r.is_empty() && r.bytes().all(|c| c.is_ascii_digit())) {
                            let hint = if remaining == Some("0") {
                                " (set GITHUB_TOKEN for a higher limit)"
                            } else {
                                ""
                            };
                            return api(format!("GitHub asked to slow down (HTTP {code}). Wait {r} seconds and try again{hint}"));
                        }
                        if remaining == Some("0") {
                            return api("GitHub rate limit reached. Set GITHUB_TOKEN or try later.");
                        }
                    }
                    return api(format!("GitHub API answered HTTP {code} for {path}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_values() {
        assert!(matches!(proxy_of(None), Ok(None)));
        assert!(matches!(proxy_of(Some("".as_ref())), Ok(None)));
        assert!(matches!(proxy_of(Some("http://127.0.0.1:8080".as_ref())), Ok(Some(_))));
        assert!(matches!(proxy_of(Some("HTTP://127.0.0.1:8080".as_ref())), Ok(Some(_))));
        assert!(matches!(proxy_of(Some("127.0.0.1:8080".as_ref())), Ok(Some(_))));
        assert!(matches!(proxy_of(Some("http://127.0.0.1:65535".as_ref())), Ok(Some(_))));
        assert!(matches!(proxy_of(Some("http://127.0.0.1:1".as_ref())), Ok(Some(_))));
        assert!(matches!(proxy_of(Some("http://[::1]:8080".as_ref())), Ok(Some(_))));
        assert!(matches!(proxy_of(Some("http://u:p@h:8080/".as_ref())), Ok(Some(_))));
        assert!(matches!(proxy_of(Some("http://h".as_ref())), Ok(Some(_))));
        assert!(matches!(proxy_of(Some("http://h:".as_ref())), Ok(Some(_))));
        // anything this program cannot use stops the run: it must never fall back to a direct connection
        for bad in [
            "socks5://127.0.0.1:1080",
            "socks5h://h:1",
            "https://h:1",
            "ftp://h",
            "http://",
            // a port that is written but cannot be used must not become "port 80"
            "http://127.0.0.1:99999",
            "127.0.0.1:65536",
            "http://u:p@h:70000",
            "http://h:0",
            "http://[::1]:65536",
            "http://h:abc",
        ] {
            assert!(proxy_of(Some(bad.as_ref())).is_err(), "{bad}");
        }
        let mut t = UreqTransport {
            agent: ureq::Agent::new_with_defaults(),
            proxy_error: true,
        };
        assert_eq!(t.get("https://api.github.com/", &[]).err().as_deref(), Some("ProxyError"));
    }

    #[test]
    fn proxy_variable_choice() {
        use std::ffi::OsString;
        let pick = |v: &[(&str, &str)], windows: bool| {
            proxy_value_from_vars(v.iter().map(|(k, x)| (OsString::from(k), OsString::from(x))), windows).map(|o| o.to_string_lossy().into_owned())
        };
        let some = |s: &str| Some(s.to_string());
        assert_eq!(pick(&[], false), None);
        assert_eq!(pick(&[("https_proxy", "a")], false), some("a"));
        assert_eq!(pick(&[("HTTPS_PROXY", "a")], false), some("a"));
        // any other spelling counts too, as in Python (this was the miss: `Https_Proxy` went direct)
        assert_eq!(pick(&[("Https_Proxy", "a")], false), some("a"));
        assert_eq!(pick(&[("https_Proxy", "a")], false), some("a"));
        assert_eq!(pick(&[("HTTPS_proxy", "a")], false), some("a"));
        // small letters win over capitals, whichever comes first
        assert_eq!(pick(&[("HTTPS_PROXY", "up"), ("https_proxy", "low")], false), some("low"));
        assert_eq!(pick(&[("https_proxy", "low"), ("HTTPS_PROXY", "up")], false), some("low"));
        assert_eq!(pick(&[("https_proxy", "low"), ("Https_Proxy", "mixed")], false), some("low"));
        // an empty small-letter variable means "no proxy" and hides every other spelling
        assert_eq!(pick(&[("https_proxy", ""), ("HTTPS_PROXY", "up")], false), None);
        assert_eq!(pick(&[("HTTPS_PROXY", "up"), ("https_proxy", "")], false), None);
        assert_eq!(pick(&[("https_proxy", ""), ("Https_Proxy", "m")], false), None);
        // an empty capital variable hides nothing
        assert_eq!(pick(&[("HTTPS_PROXY", ""), ("https_proxy", "low")], false), some("low"));
        assert_eq!(pick(&[("https_proxy", "low"), ("HTTPS_PROXY", "")], false), some("low"));
        assert_eq!(pick(&[("HTTPS_PROXY", "")], false), None);
        // other proxies are not read
        assert_eq!(
            pick(
                &[
                    ("HTTP_PROXY", "a"),
                    ("ALL_PROXY", "b"),
                    ("no_proxy", "c"),
                    ("xhttps_proxy", "d"),
                    ("HTTPS_PROXYX", "e")
                ],
                false
            ),
            None
        );
        // Windows: Python sees only capitals, so there is no small-letter rule
        assert_eq!(pick(&[("HTTPS_PROXY", "a"), ("https_proxy", "")], true), some("a"));
    }

    #[test]
    fn join() {
        assert_eq!(urljoin("https://api.github.com/users/x", "/user/1"), "https://api.github.com/user/1");
        assert_eq!(urljoin("https://api.github.com/users/x", "y"), "https://api.github.com/users/y");
        assert_eq!(urljoin("https://api.github.com/a", "https://example.com/z"), "https://example.com/z");
        assert_eq!(urljoin("https://api.github.com/a", "//example.com/z"), "https://example.com/z");
        // the same answers as Python's urllib.parse.urljoin
        assert_eq!(
            urljoin("https://api.github.com/users/x/repos?page=1&per_page=100", "?page=2"),
            "https://api.github.com/users/x/repos?page=2"
        );
        assert_eq!(urljoin("https://api.github.com/users/x?a=1", "y"), "https://api.github.com/users/y");
        assert_eq!(urljoin("https://api.github.com/a/b/c", "../d?x=1"), "https://api.github.com/a/d?x=1");
        assert_eq!(urljoin("https://api.github.com/a/b/", "./d/../e"), "https://api.github.com/a/b/e");
        assert_eq!(urljoin("https://api.github.com/a?q=1", "#f"), "https://api.github.com/a?q=1");
        assert_eq!(urljoin("https://api.github.com/a", "/b/./c"), "https://api.github.com/b/c");
    }
}
