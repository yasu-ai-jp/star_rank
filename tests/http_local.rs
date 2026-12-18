//! The real HTTP client (ureq) against a small server on this computer. No connection to GitHub is made:
//! the client is pointed at 127.0.0.1 only for these tests.
//! 本物の HTTP の部品(ureq)を、この計算機の中の小さなサーバーで試す。GitHub には繋がない。

use star_rank::http::{Api, Client, UreqTransport};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

/// Serve the given raw responses, one per connection. Returns the base URL and the requests that came in.
fn serve(responses: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://127.0.0.1:{}", listener.local_addr().expect("addr").port());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen2 = seen.clone();
    std::thread::spawn(move || {
        for resp in responses {
            let Ok((mut s, _)) = listener.accept() else { return };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 1024];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            seen2.lock().expect("lock").push(String::from_utf8_lossy(&buf).into_owned());
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
        }
    });
    (base, seen)
}

fn http(status: &str, headers: &[&str], body: &str) -> String {
    let mut r = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for h in headers {
        r.push_str(h);
        r.push_str("\r\n");
    }
    r.push_str("\r\n");
    r.push_str(body);
    r
}

fn client(base: &str, token: Option<&str>) -> Client {
    Client::with_transport(token.map(String::from), 0.0, base, Box::new(UreqTransport::without_proxy()), Box::new(|_| {}))
}

#[test]
fn sends_token_and_headers_and_reads_json() {
    let (base, seen) = serve(vec![http("200 OK", &["Content-Type: application/json"], r#"{"login": "alice"}"#)]);
    let mut c = client(&base, Some("tok-123"));
    let v = c.get("/users/alice", &[("page", "2".to_string())]).expect("ok").expect("found");
    assert_eq!(v.get("login").and_then(|x| x.as_str()), Some("alice"));
    let req = seen.lock().expect("lock")[0].to_lowercase();
    assert!(req.starts_with("get /users/alice?page=2 http/1.1"), "{req}");
    assert!(req.contains("authorization: bearer tok-123"));
    assert!(req.contains("user-agent: star_rank"));
    assert!(req.contains("accept: application/vnd.github+json"));
    assert!(req.contains("x-github-api-version: 2022-11-28"));
}

#[test]
fn no_token_no_authorization_header() {
    let (base, seen) = serve(vec![http("200 OK", &[], "[]")]);
    let mut c = client(&base, None);
    c.get("/x", &[]).expect("ok");
    assert!(!seen.lock().expect("lock")[0].to_lowercase().contains("authorization"));
}

#[test]
fn not_found_is_none_and_errors_are_api_errors() {
    let (base, _) = serve(vec![
        http("404 Not Found", &[], "{}"),
        http("403 Forbidden", &["X-RateLimit-Remaining: 0"], "{}"),
        http("429 Too Many Requests", &["Retry-After: 60", "X-RateLimit-Remaining: 0"], "{}"),
        http("500 Internal Server Error", &[], "x"),
        http("200 OK", &[], "not json"),
    ]);
    let mut c = client(&base, None);
    assert!(c.get("/a", &[]).expect("404 is not an error").is_none());
    let e = c.get("/b", &[]).expect_err("rate limit").to_string();
    assert!(e.contains("rate limit"), "{e}");
    let e = c.get("/c", &[]).expect_err("slow down").to_string();
    assert!(e.contains("Wait 60 seconds") && e.contains("GITHUB_TOKEN"), "{e}");
    let e = c.get("/d", &[]).expect_err("500").to_string();
    assert!(e.contains("HTTP 500 for /d"), "{e}");
    let e = c.get("/e", &[]).expect_err("bad json").to_string();
    assert!(e.contains("network or response error for /e: JSONDecodeError"), "{e}");
}

#[test]
fn redirect_inside_is_followed_and_outside_is_refused() {
    let (base, seen) = serve(vec![
        http("301 Moved Permanently", &["Location: /user/1"], ""),
        http("200 OK", &[], r#"{"ok": true}"#),
        http("302 Found", &["Location: http://localhost:1/steal"], ""),
    ]);
    let mut c = client(&base, Some("tok"));
    assert!(c.get("/users/x", &[]).expect("followed").is_some());
    {
        let s = seen.lock().expect("lock");
        assert!(s[1].starts_with("GET /user/1 "), "{}", s[1]);
        assert!(s[1].to_lowercase().contains("authorization: bearer tok"));
    }
    let e = c.get("/users/y", &[]).expect_err("refused").to_string();
    assert!(e.starts_with("refused a redirect outside"), "{e}");
    assert_eq!(seen.lock().expect("lock").len(), 3, "the other host was never asked");
}

#[test]
fn connection_failure_is_an_api_error() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://127.0.0.1:{}", listener.local_addr().expect("addr").port());
    drop(listener); // nothing listens there now
    let mut c = client(&base, None);
    let e = c.get("/x", &[]).expect_err("refused connection").to_string();
    assert!(e.starts_with("network or response error for /x: "), "{e}");
}

#[test]
fn not_found_stays_not_found_even_if_the_body_does_not_arrive() {
    // the answer says 404 and promises 100 bytes, but only 5 come
    let (base, _) = serve(vec![
        "HTTP/1.1 404 Not Found\r\nContent-Length: 100\r\nConnection: close\r\n\r\nabcde".to_string()
    ]);
    let mut c = client(&base, None);
    assert!(c.get("/users/gone", &[]).expect("a 404 is not an error").is_none());
}
