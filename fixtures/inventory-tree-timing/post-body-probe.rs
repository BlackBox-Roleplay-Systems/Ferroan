// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// A reproduction of `form_compare::post_body`'s exchange, compiled with `rustc`
// and run against a server the live harness already started. It is committed as
// the witness for the two samples beside it, not as a workspace member: nothing
// builds it, and `README.md` in this directory names what it needs to run.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

fn post(port: u16, body: &str) -> Result<(u16, usize, Duration), String> {
    // REPRO_VARIANT names the header set: "curl" adds the two headers curl adds
    // and leaves `Connection` off, "nolinger" keeps `Connection: close` and adds
    // them, "base" is what the harness sends and nothing else.
    let variant = std::env::var("REPRO_VARIANT").unwrap_or_else(|_| "base".to_string());
    let extras = match variant.as_str() {
        "curl" => "User-Agent: curl/8.14.0\r\nAccept: */*\r\n",
        "nolinger" => "User-Agent: curl/8.14.0\r\nAccept: */*\r\n",
        _ => "",
    };
    let connection = if variant == "curl" {
        ""
    } else {
        "Connection: close\r\n"
    };
    let request = format!(
        "POST /xinventory HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         {extras}Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\
         {connection}\r\n{body}",
        body.len()
    );
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let started = Instant::now();
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(10))
        .map_err(|e| format!("connect: {e}"))?;
    stream
        .set_nodelay(true)
        .map_err(|e| format!("nodelay: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .map_err(|e| format!("read timeout: {e}"))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| format!("write timeout: {e}"))?;
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("write: {e}"))?;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut status = 0u16;
    let mut first = None;
    let stop_at_body_end = variant == "curl";
    let mut wanted: Option<usize> = None;
    loop {
        let read = stream
            .read(&mut chunk)
            .map_err(|e| format!("read: {e}"))?;
        if read == 0 {
            break;
        }
        if bytes.is_empty() {
            first = Some(started.elapsed());
            let head = String::from_utf8_lossy(&chunk[..read.min(64)]);
            status = head
                .split_whitespace()
                .nth(1)
                .and_then(|code| code.parse().ok())
                .unwrap_or(0);
        }
        bytes.extend_from_slice(&chunk[..read]);
        if stop_at_body_end && wanted.is_none() && bytes.len() > 4096 {
            let text = String::from_utf8_lossy(&bytes);
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let length = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())?
                    })
                    .unwrap_or(usize::MAX);
                wanted = Some(head.len() + 4 + length);
                eprintln!("    stopping at {wanted:?} bytes (body {length})");
            }
        }
        if let Some(end) = wanted {
            if bytes.len() >= end {
                bytes.truncate(end);
                break;
            }
        }
    }
    eprintln!(
        "    first byte at {:?}, eof at {:?}",
        first.unwrap_or_default(),
        started.elapsed()
    );
    Ok((status, bytes.len(), started.elapsed()))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port: u16 = args[1].parse().unwrap_or(0);
    let path = &args[2];
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let mut total = Duration::ZERO;
    let mut slowest = (Duration::ZERO, String::new());
    for (index, line) in text.lines().enumerate() {
        let Some((kind, rest)) = line.split_once('|') else {
            continue;
        };
        let body = match rest.split_once('|') {
            Some((_, body)) => body,
            None => rest,
        };
        eprintln!("call {} ({kind}) starting", index + 1);
        match post(port, body) {
            Ok((status, len, elapsed)) => {
                total += elapsed;
                if elapsed > slowest.0 {
                    slowest = (elapsed, format!("{}#{} {}B", index + 1, kind, len));
                }
                println!(
                    "{} {kind} status={status} bytes={len} {:?}",
                    index + 1,
                    elapsed
                );
            }
            Err(error) => {
                eprintln!("call {} ({kind}) FAILED: {error}", index + 1);
                std::process::exit(1);
            }
        }
    }
    println!("TOTAL {:?} slowest {}", total, slowest.1);
}