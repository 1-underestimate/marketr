//! The WinHTTP client against canned answers: the pieces of a request on
//! their own, then whole requests to a listener of the test's own on
//! 127.0.0.1 (nothing leaves the machine).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::*;
use crate::publish::{Address, ApiKey, Postiz, When};

const KEY: &str = "test-key-ab12cd34";

#[test]
fn the_pieces_of_a_request() {
    let key = ApiKey::new(KEY).unwrap();
    assert_eq!(
        header_lines(&key, Some("application/json")),
        format!("Authorization: {KEY}\r\nAccept: application/json\r\nContent-Type: application/json\r\n")
    );
    assert_eq!(redact(&format!("bad key {KEY}!"), &key), "bad key ***!");
    assert_eq!(mime_of(Path::new("a/B.JPG")), Some("image/jpeg"));
    assert_eq!(mime_of(Path::new("clip.mp4")), Some("video/mp4"));
    assert_eq!(mime_of(Path::new("doc.pdf")), None);
    assert_eq!(mime_of(Path::new("noext")), None);
    let (head, tail) = multipart("BOUND", "sun \"set\".png", "image/png");
    assert_eq!(
        String::from_utf8(head).unwrap(),
        "--BOUND\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sun _set_.png\"\r\nContent-Type: image/png\r\n\r\n"
    );
    assert_eq!(String::from_utf8(tail).unwrap(), "\r\n--BOUND--\r\n");
    assert_ne!(boundary(), boundary());
    assert_eq!(path_segment("cm4ean69r0003w8w1"), "cm4ean69r0003w8w1");
    assert_eq!(path_segment("a/b?c d"), "a%2Fb%3Fc%20d");
    assert_eq!(path_segment("2024-12-01T00:00:00.000Z"), "2024-12-01T00:00:00.000Z");
    assert_eq!(host_of("https://evil.example/x?y"), Some("evil.example".into()));
    assert_eq!(host_of("https://user@evil.example:8443/"), Some("evil.example:8443".into()));
    assert_eq!(host_of("/relative"), None);
    assert_eq!(network_words(ERROR_WINHTTP_TIMEOUT), "the request timed out.");
}

/// A request as the listener saw it.
#[derive(Clone, Debug, Default)]
struct Seen {
    head: String,
    body: Vec<u8>,
}

impl Seen {
    fn line(&self) -> &str {
        self.head.lines().next().unwrap_or_default()
    }

    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim().eq_ignore_ascii_case(name).then(|| value.trim().to_string())
        })
    }
}

/// A listener on 127.0.0.1 that answers each connection with the next of
/// `answers` (status, extra header lines, body) and records what came.
struct Listener {
    port: u16,
    seen: Arc<Mutex<Vec<Seen>>>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    fn start(answers: Vec<(u16, &'static str, Vec<u8>)>) -> Listener {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = seen.clone();
        let thread = thread::spawn(move || {
            for (status, headers, body) in answers {
                let Ok((mut stream, _)) = socket.accept() else {
                    return;
                };
                let request = read_request(&mut stream);
                record.lock().unwrap().push(request);
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            }
        });
        Listener {
            port,
            seen,
            thread: Some(thread),
        }
    }

    fn client(&self) -> Client {
        let address = Address::parse(&format!("http://127.0.0.1:{}/api/public/v1", self.port)).unwrap();
        Client::new(address, ApiKey::new(KEY).unwrap())
    }

    fn seen(&mut self) -> Vec<Seen> {
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
        self.seen.lock().unwrap().clone()
    }
}

fn read_request(stream: &mut TcpStream) -> Seen {
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut data = Vec::new();
    let mut buffer = [0u8; 8192];
    let head_end = loop {
        if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        let n = stream.read(&mut buffer).unwrap_or(0);
        if n == 0 {
            break data.len();
        }
        data.extend_from_slice(&buffer[..n]);
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let seen = Seen {
        head: head.clone(),
        body: Vec::new(),
    };
    let length: usize = seen.header("content-length").and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut body = data[head_end..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut buffer).unwrap_or(0);
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buffer[..n]);
    }
    Seen { head, body }
}

#[test]
fn channels_are_listed_with_the_key_in_its_header_only() {
    let answer = br#"[{"id":"c1","name":"Brand","identifier":"x","profile":"brand","disabled":false}]"#.to_vec();
    let mut listener = Listener::start(vec![(200, "", answer)]);
    let channels = listener.client().channels().unwrap();
    assert_eq!(channels.len(), 1);
    assert_eq!((channels[0].id.as_str(), channels[0].platform()), ("c1", Some("x")));
    let seen = listener.seen();
    assert_eq!(seen[0].line(), "GET /api/public/v1/integrations HTTP/1.1");
    assert_eq!(seen[0].header("authorization").as_deref(), Some(KEY));
    assert!(seen[0].header("user-agent").unwrap().starts_with(APP_NAME));
    // The key is in its header and nowhere else.
    assert_eq!(seen[0].head.matches(KEY).count(), 1);
    assert!(seen[0].body.is_empty());
}

#[test]
fn a_post_goes_as_json_and_its_id_comes_back() {
    let answer = br#"[{"postId":"p1","integration":"c1"}]"#.to_vec();
    let mut listener = Listener::start(vec![(200, "", answer)]);
    let request = super::super::api::CreatePost {
        kind: When::Now.post_type(),
        date: "2026-12-03T00:00:00.000Z".into(),
        short_link: false,
        tags: Vec::new(),
        posts: Vec::new(),
    };
    let created = listener.client().create(&request).unwrap();
    assert_eq!(created[0].post_id, "p1");
    let seen = listener.seen();
    assert_eq!(seen[0].line(), "POST /api/public/v1/posts HTTP/1.1");
    assert_eq!(seen[0].header("content-type").as_deref(), Some("application/json"));
    let body: serde_json::Value = serde_json::from_slice(&seen[0].body).unwrap();
    assert_eq!(body, serde_json::to_value(&request).unwrap());
}

#[test]
fn a_file_goes_as_a_form_and_comes_back_as_media() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pic.png");
    std::fs::write(&file, b"\x89PNG fake picture").unwrap();
    let answer = br#"{"id":"m1","path":"https://uploads.example/pic.png","status":"ready"}"#.to_vec();
    let mut listener = Listener::start(vec![(200, "", answer)]);
    let media = listener.client().upload(&file).unwrap();
    assert_eq!((media.id.as_str(), media.path.as_str()), ("m1", "https://uploads.example/pic.png"));
    let seen = listener.seen();
    assert_eq!(seen[0].line(), "POST /api/public/v1/upload HTTP/1.1");
    let content_type = seen[0].header("content-type").unwrap();
    let boundary = content_type.strip_prefix("multipart/form-data; boundary=").unwrap();
    let body = String::from_utf8_lossy(&seen[0].body).into_owned();
    assert!(body.starts_with(&format!("--{boundary}\r\n")));
    assert!(body.contains("filename=\"pic.png\"\r\nContent-Type: image/png\r\n\r\n\u{fffd}PNG fake picture\r\n"));
    assert!(body.ends_with(&format!("--{boundary}--\r\n")));
    // A file Postiz does not take is not sent.
    let pdf = dir.path().join("doc.pdf");
    std::fs::write(&pdf, b"%PDF").unwrap();
    assert!(matches!(listener.client().upload(&pdf), Err(ApiError::File(_))));
}

#[test]
fn errors_are_said_in_words_without_the_key() {
    let echoed = format!(r#"{{"message":"Invalid key {KEY}"}}"#).into_bytes();
    let mut listener = Listener::start(vec![
        (401, "", echoed),
        (404, "", br#"{"message":"Not found"}"#.to_vec()),
        (302, "Location: https://evil.example/steal\r\n", Vec::new()),
        (200, "", vec![b' '; MAX_ANSWER_BYTES + 10]),
        (200, "", b"<html>not json</html>".to_vec()),
    ]);
    let client = listener.client();
    let error = client.channels().unwrap_err();
    assert!(matches!(&error, ApiError::Status { code: 401, message } if !message.contains(KEY)), "{error:?}");
    assert!(!format!("{error} {error:?}").contains(KEY));
    let gone = client.delete("p 1").unwrap_err();
    assert!(gone.is_not_found());
    // A redirect is not followed; it says where it pointed.
    assert_eq!(client.channels().unwrap_err(), ApiError::Redirect("evil.example".into()));
    assert_eq!(client.channels().unwrap_err(), ApiError::TooLarge);
    assert!(matches!(client.channels().unwrap_err(), ApiError::BadAnswer(_)));
    let seen = listener.seen();
    assert_eq!(seen[1].line(), "DELETE /api/public/v1/posts/p%201 HTTP/1.1");
    // Only the five requests were made: the redirect was not followed.
    assert_eq!(seen.len(), 5);
}

#[test]
fn nothing_listening_is_a_connection_error() {
    // A port just freed: nothing listens there.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let address = Address::parse(&format!("http://127.0.0.1:{port}/api/public/v1")).unwrap();
    let error = Client::new(address, ApiKey::new(KEY).unwrap()).channels().unwrap_err();
    assert!(matches!(&error, ApiError::Network(_)), "{error:?}");
    assert!(error.to_string().starts_with("Could not reach Postiz"));
}

#[test]
fn posts_are_read_for_a_range() {
    let answer = br#"{"posts":[{"id":"p1","state":"PUBLISHED"}]}"#.to_vec();
    let mut listener = Listener::start(vec![(200, "", answer)]);
    let posts = listener
        .client()
        .posts("2026-12-04T01:00:00.000Z", "2026-12-06T01:00:00.000Z")
        .unwrap();
    assert_eq!(posts[0].state.as_deref(), Some("PUBLISHED"));
    assert_eq!(
        listener.seen()[0].line(),
        "GET /api/public/v1/posts?startDate=2026-12-04T01:00:00.000Z&endDate=2026-12-06T01:00:00.000Z HTTP/1.1"
    );
}
