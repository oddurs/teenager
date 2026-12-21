use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use serde::Deserialize;
use thiserror::Error;

use crate::examples::EXAMPLES;
use crate::runtime::{RunConfig, inspect_source};

const INDEX_HTML: &str = include_str!("studio.html");
const STUDIO_CSS: &str = include_str!("studio.css");
const STUDIO_JS: &str = include_str!("studio.js");
const MAX_BODY_BYTES: usize = 256 * 1024;

#[derive(Debug, Error)]
pub enum StudioError {
    #[error("failed to bind studio server on {addr}: {source}")]
    Bind {
        addr: String,
        source: std::io::Error,
    },
    #[error("studio I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to serialize JSON response: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Deserialize)]
struct RunRequest {
    source: String,
    #[serde(default)]
    grounded: bool,
}

pub fn serve(host: &str, port: u16) -> Result<(), StudioError> {
    let addr = format!("{host}:{port}");
    let listener = TcpListener::bind(&addr).map_err(|source| StudioError::Bind {
        addr: addr.clone(),
        source,
    })?;
    eprintln!("Teenager workbench listening on http://{addr}");

    for mut stream in listener.incoming().flatten() {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let _ = handle_connection(&mut stream);
    }
    Ok(())
}

pub fn route_request(method: &str, path: &str, body: &[u8]) -> (u16, &'static str, Vec<u8>) {
    match (method, path) {
        ("GET", "/" | "/index.html") => (
            200,
            "text/html; charset=utf-8",
            INDEX_HTML.as_bytes().to_vec(),
        ),
        ("GET", "/studio.css") => (
            200,
            "text/css; charset=utf-8",
            STUDIO_CSS.as_bytes().to_vec(),
        ),
        ("GET", "/studio.js") => (
            200,
            "text/javascript; charset=utf-8",
            STUDIO_JS.as_bytes().to_vec(),
        ),
        ("GET", "/api/examples") => match serde_json::to_vec(EXAMPLES) {
            Ok(json) => (200, "application/json; charset=utf-8", json),
            Err(_) => (
                500,
                "application/json; charset=utf-8",
                br#"{"error":"serialization failure"}"#.to_vec(),
            ),
        },
        ("POST", "/api/run") => {
            let req: RunRequest = match serde_json::from_slice(body) {
                Ok(r) => r,
                Err(_) => {
                    return (
                        400,
                        "application/json; charset=utf-8",
                        br#"{"error":"invalid request json"}"#.to_vec(),
                    );
                }
            };
            let outcome = inspect_source(
                "studio.teen",
                &req.source,
                RunConfig {
                    grounded: req.grounded,
                },
            );
            match serde_json::to_vec(&outcome) {
                Ok(json) => (200, "application/json; charset=utf-8", json),
                Err(_) => (
                    500,
                    "application/json; charset=utf-8",
                    br#"{"error":"serialization failure"}"#.to_vec(),
                ),
            }
        }
        _ => (404, "text/plain; charset=utf-8", b"not found".to_vec()),
    }
}

fn handle_connection(stream: &mut TcpStream) -> Result<(), StudioError> {
    let cloned = stream.try_clone()?;
    let mut reader = BufReader::new(cloned);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let Some(method) = parts.next() else {
        return Ok(());
    };
    let Some(raw_target) = parts.next() else {
        return Ok(());
    };
    let path = raw_target.split('?').next().unwrap_or("/");

    let mut content_length = 0usize;
    loop {
        let mut header_line = String::new();
        let bytes = reader.read_line(&mut header_line)?;
        if bytes == 0 || header_line == "\r\n" || header_line == "\n" {
            break;
        }
        if let Some((name, val)) = header_line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
            && let Ok(parsed) = val.trim().parse::<usize>()
        {
            content_length = parsed.min(MAX_BODY_BYTES);
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let (status, content_type, payload) = route_request(method, path, &body);
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Internal Server Error",
    };

    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    )?;
    stream.write_all(&payload)?;
    stream.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_examples_and_evaluates_code_via_router() {
        let (status, ctype, body) = route_request("GET", "/api/examples", b"");
        assert_eq!(status, 200);
        assert!(ctype.starts_with("application/json"));
        let text = String::from_utf8(body).expect("utf8 json");
        assert!(text.contains("homework_avoidance"));

        let req = br#"{"source":"ugh x = 40 + 2\nsay x","grounded":false}"#;
        let (run_status, _, run_body) = route_request("POST", "/api/run", req);
        assert_eq!(run_status, 200);
        let run_json = String::from_utf8(run_body).expect("utf8 json");
        assert!(run_json.contains("\"ok\":true"));
        assert!(run_json.contains("\"42\""));
    }
}
