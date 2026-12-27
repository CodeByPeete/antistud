use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use std::{fs, io, thread};

use editor::is_inside;
use serde_json::json;

/// How long somebody may take to ask or to listen.
const PATIENCE: Duration = Duration::from_secs(10);
/// More than any browser writes in front of a request.
const LONGEST: u64 = 64 * 1024;

/// Gives out the files of a folder to this computer only, until it is stopped. Says as the first line where.
pub fn serve(folder: &Path, port: u16) -> io::Result<()> {
    let folder: Arc<PathBuf> = Arc::new(fs::canonicalize(folder)?);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    println!("{}", json!({ "address": format!("http://{}/", listener.local_addr()?), "folder": *folder }));
    for stream in listener.incoming() {
        let folder = Arc::clone(&folder);
        thread::spawn(move || {
            if let Err(error) = stream.and_then(|stream| talk(&stream, &folder)) {
                tracing::debug!(%error, "somebody went away");
            }
        });
    }
    Ok(())
}

/// Answers all requests of one connection.
fn talk(stream: &TcpStream, folder: &Path) -> io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let mut reader = BufReader::new(stream);
    loop {
        let mut lines = reader.by_ref().take(LONGEST).lines();
        let Some(first) = lines.next().transpose()? else { return Ok(()) };
        // What else is said doesn't matter here.
        while lines.next().transpose()?.is_some_and(|line| !line.is_empty()) {}
        let mut words = first.split(' ');
        let (method, target) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
        let (status, kind, content) = match method {
            "GET" | "HEAD" => find(folder, target),
            _ => ("405 Method Not Allowed", "text/plain", b"Only GET and HEAD".to_vec()),
        };
        write!(
            &*stream,
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\n\
             X-Content-Type-Options: nosniff\r\n\r\n",
            content.len()
        )?;
        if method != "HEAD" {
            (&*stream).write_all(&content)?;
        }
    }
}

fn find(folder: &Path, target: &str) -> (&'static str, &'static str, Vec<u8>) {
    let missing = || ("404 Not Found", "text/plain", b"There is no such file".to_vec());
    let path = target.split(['?', '#']).next().unwrap_or_default().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(path) = unescaped(path).filter(|path| is_inside(path)) else { return missing() };
    let Ok(content) = fs::read(folder.join(&path)) else { return missing() };
    let kind = match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff2" => "font/woff2",
        "txt" | "dat" | "ldr" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    ("200 OK", kind, content)
}

/// Undoes `%20` and the like.
fn unescaped(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut out = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?);
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).ok()
}
