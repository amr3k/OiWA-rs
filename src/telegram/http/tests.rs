//! Integration-style tests for the HTTP client.
//!
//! A tiny in-process HTTP/1.1 server (standard library only) returns canned
//! Bot API responses, so the real `ureq` + serde path is exercised without
//! any external network access.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use super::*;
use crate::telegram::api::{InlineKeyboardButton, InlineKeyboardMarkup};

/// A server that accepts exactly one request and answers with `body`.
struct TestServer {
    base_url: String,
    handle: thread::JoinHandle<Vec<u8>>,
}

impl TestServer {
    fn respond(body: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let address = listener.local_addr().expect("listener address");
        let body = body.to_owned();

        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept connection");
            let request = read_request(&mut stream);
            write_response(&mut stream, &body);
            request
        });

        Self {
            base_url: format!("http://{address}"),
            handle,
        }
    }

    fn request(self) -> String {
        String::from_utf8_lossy(&self.handle.join().expect("server thread")).into_owned()
    }
}

/// Read one HTTP request, including its body.
fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set read timeout");

    let mut request = Vec::new();
    let mut chunk = [0_u8; 1024];

    loop {
        let read = stream.read(&mut chunk).expect("read request");
        if read == 0 {
            return request;
        }
        request.extend_from_slice(&chunk[..read]);

        let Some(header_end) = find(&request, b"\r\n\r\n") else {
            continue;
        };
        let headers = String::from_utf8_lossy(&request[..header_end]).to_lowercase();
        let content_length = headers
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(0);

        if request.len() >= header_end + 4 + content_length {
            return request;
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn write_response(stream: &mut TcpStream, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(response.as_bytes())
        .expect("write response");
    stream.flush().expect("flush response");
}

/// Parse the JSON body of a captured HTTP request.
fn request_body(request: &str) -> serde_json::Value {
    let (_, body) = request.split_once("\r\n\r\n").expect("request has a body");
    serde_json::from_str(body).expect("request body is JSON")
}

fn bot(server: &TestServer) -> HttpBot {
    HttpBot::with_base_url("123:secret", &server.base_url)
}

#[test]
fn get_me_posts_to_the_bot_url_and_decodes_the_user() {
    let server = TestServer::respond(
        r#"{"ok":true,"result":{"id":1,"is_bot":true,"first_name":"OiWA","username":"OiWA_bot"}}"#,
    );
    let user = bot(&server).get_me().expect("getMe succeeds");
    let request = server.request();

    assert!(request.starts_with("POST /bot123:secret/getMe HTTP/1.1\r\n"));
    assert!(request.ends_with("{}"));
    assert_eq!(user.first_name, "OiWA");
    assert_eq!(user.username.as_deref(), Some("OiWA_bot"));
}

#[test]
fn delete_webhook_posts_to_the_expected_endpoint() {
    let server = TestServer::respond(r#"{"ok":true,"result":true}"#);
    bot(&server)
        .delete_webhook()
        .expect("deleteWebhook succeeds");
    let request = server.request();

    assert!(request.starts_with("POST /bot123:secret/deleteWebhook HTTP/1.1"));
    assert!(request.ends_with("{}"));
}

#[test]
fn delete_webhook_rejects_false() {
    let server = TestServer::respond(r#"{"ok":true,"result":false}"#);
    let error = bot(&server)
        .delete_webhook()
        .expect_err("false is not success");

    assert_eq!(
        error,
        ApiError::Protocol("deleteWebhook returned false".to_owned())
    );
}

#[test]
fn get_updates_serializes_the_offset_and_timeout() {
    let server = TestServer::respond(
        r#"{"ok":true,"result":[{"update_id":7,"message":{"message_id":3,"chat":{"id":2},"text":"hi"}}]}"#,
    );
    let updates = bot(&server)
        .get_updates(Some(5), Duration::from_secs(10))
        .expect("getUpdates succeeds");
    let request = server.request();

    let json = request_body(&request);
    assert_eq!(json["offset"], 5);
    assert_eq!(json["timeout"], 10);
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].update_id, 7);
    assert_eq!(updates[0].effective_message().unwrap().chat.id, 2);
}

#[test]
fn get_updates_omits_a_missing_offset() {
    let server = TestServer::respond(r#"{"ok":true,"result":[]}"#);
    let updates = bot(&server)
        .get_updates(None, Duration::from_secs(10))
        .expect("getUpdates succeeds");
    let request = server.request();

    assert!(!request.contains("offset"));
    assert!(updates.is_empty());
}

#[test]
fn send_message_posts_the_text_and_markup() {
    let server = TestServer::respond(
        r#"{"ok":true,"result":{"message_id":9,"chat":{"id":5},"text":"hello"}}"#,
    );
    let markup =
        InlineKeyboardMarkup::single(InlineKeyboardButton::url("open", "https://example.com"));
    let request = SendMessage::new(5, "hello").reply_markup(markup);
    let message = bot(&server).send_message(&request).expect("sendMessage");
    let http = server.request();

    let json = request_body(&http);
    assert_eq!(json["chat_id"], 5);
    assert_eq!(json["text"], "hello");
    assert!(json["reply_markup"]["inline_keyboard"].is_array());
    assert_eq!(message.message_id, 9);
    assert_eq!(message.chat.id, 5);
}

#[test]
fn send_chat_action_accepts_true() {
    let server = TestServer::respond(r#"{"ok":true,"result":true}"#);
    bot(&server)
        .send_chat_action(5, ChatAction::Typing)
        .expect("sendChatAction succeeds");
    let request = server.request();

    let json = request_body(&request);
    assert_eq!(json["action"], "typing");
    assert_eq!(json["chat_id"], 5);
}

#[test]
fn send_chat_action_rejects_false() {
    let server = TestServer::respond(r#"{"ok":true,"result":false}"#);
    let error = bot(&server)
        .send_chat_action(5, ChatAction::Typing)
        .expect_err("false is not success");

    assert_eq!(
        error,
        ApiError::Protocol("sendChatAction returned false".to_owned())
    );
}

#[test]
fn telegram_error_envelopes_are_surfaced() {
    let server = TestServer::respond(
        r#"{"ok":false,"error_code":400,"description":"Bad Request: chat not found"}"#,
    );
    let error = bot(&server).get_me().expect_err("error envelope");

    assert_eq!(
        error,
        ApiError::Telegram {
            code: 400,
            description: "Bad Request: chat not found".to_owned()
        }
    );
    assert_eq!(error.to_string(), "Bad Request: chat not found");
}

#[test]
fn non_json_bodies_are_protocol_errors() {
    let server = TestServer::respond("<html>bad gateway</html>");
    let error = bot(&server).get_me().expect_err("not JSON");

    assert!(matches!(error, ApiError::Protocol(_)));
}

#[test]
fn connection_failures_are_transport_errors() {
    // Bind and immediately drop a listener to obtain a port that refuses
    // connections.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address");
    drop(listener);

    let bot = HttpBot::with_base_url("123:secret", &format!("http://{address}"));
    let error = bot.get_me().expect_err("connection refused");

    assert!(matches!(error, ApiError::Transport(_)));
}

#[test]
fn the_api_base_can_be_overridden() {
    let server = TestServer::respond(r#"{"ok":true,"result":{"first_name":"x"}}"#);
    let _ = bot(&server).get_me().expect("getMe succeeds");
    let request = server.request();

    assert!(!request.contains("api.telegram.org"));
    assert!(request.starts_with("POST /bot123:secret/getMe "));
}

#[test]
fn a_successful_envelope_without_a_result_is_a_protocol_error() {
    let server = TestServer::respond(r#"{"ok":true}"#);
    let error = bot(&server).get_me().expect_err("missing result");

    assert_eq!(
        error,
        ApiError::Protocol("Telegram response is missing 'result'".to_owned())
    );
}

#[test]
fn diagnostics_never_include_the_token() {
    let bot = HttpBot::new("123456:super-secret");
    let message = bot.sanitize(
        "failed to POST https://api.telegram.org/bot123456:super-secret/getMe".to_owned(),
    );

    assert!(!message.contains("super-secret"));
    assert!(message.contains("<redacted>"));
}
