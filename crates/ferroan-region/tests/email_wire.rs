// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The SMTP dialogue and the message bytes Ferroan's outbound transport puts on
//! the wire, against `fixtures/email-wire`.
//!
//! That recording is `tools/email-wire-oracle` at Pin10 `7dbaf74dd6`: it
//! transcribes `EmailModule.SendEmail`'s message construction (`EmailModule.cs`
//! 468-489) and its `Connect`/`Authenticate`/`Send`/`Disconnect` (491-506), and
//! measures what MailKit 4.18.2 and MimeKit 4.18.2 write to a receiver on
//! 127.0.0.1. Every address in it is under `example.com` and no case reaches a
//! real mail server.
//!
//! Each case is replayed here through the production path and nothing else: an
//! `EmailModule` built from the recorded settings over an `Egress` bound to the
//! recorded port, `SendEmail` on it, the module's one transport worker draining
//! the queue, and [`ferroan_region::smtp`] speaking to a receiver this file owns.
//! Nothing is compared against a Ferroan round trip — the fixture is the C# side's
//! bytes and the receiver's record of them.
//!
//! Some cases reproduce the recording byte for byte once the six values the
//! fixture masks are replaced by the same markers, and their command sequence
//! and both envelope addresses agree. The rest do not, and [`DIVERGED`] names
//! each one, what differs and where it is recorded. Every case is still witnessed
//! against what Ferroan writes, so a case cannot be accounted for by not being
//! run, and [`every_recorded_case_is_witnessed_or_accounted_for`] fails when the
//! fixture gains a case neither table names.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use ferroan_region::email::{Bound, EmailConfig, EmailModule, SendRequest};
use ferroan_region::smtp::{Egress, Secret, SmtpSettings, Tls};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The MailKit and MimeKit the recording measured. A verify that moves one of
/// them moves the bytes this file compares against.
const PACKAGES: &str = "4.18.0.0";

/// How long a case that sends waits for the receiver's one connection.
const ACCEPT: Duration = Duration::from_secs(20);

/// How long a case that refuses waits to see that nothing connected. Long enough
/// that a transport which did open a socket would have been recorded.
const NEGATIVE: Duration = Duration::from_millis(500);

/// A password of this file's own, never any case's: the recording marks every
/// place a password reaches the wire — the `AUTH PLAIN` token and, in the LOGIN
/// flow, the base64 response to the second challenge — so what this file sends
/// cannot be read off the recording.
const PASSWORD: &str = "retest-secret";

/// What the recording's `EHLO` argument stands for: MailKit sends the machine's
/// own host name and this file cannot, so both mask it.
const LOCAL_DOMAIN: &str = "<local-domain>";

/// The cases whose recorded `EHLO` advertises `AUTH`, and what it advertises —
/// the receiver's configuration and not an outcome.
/// [`the_receiver_advertises_what_the_case_says`] checks the recording agrees.
const AUTH_ADVERTISED: [(&str, &str); 2] = [
    ("auth", "AUTH PLAIN LOGIN"),
    ("auth-login-only", "AUTH LOGIN"),
];

/// The cases whose DATA section Ferroan reproduces byte for byte, command sequence
/// and both envelope addresses included.
const BYTE_EXACT: [&str; 7] = [
    "plain-ascii",
    "auth",
    "auth-login-only",
    "body-dot",
    "body-no-trailing-feed",
    "body-empty",
    "auto-tls-plain-server",
];

/// The cases that do not, each with what differs and where it is recorded.
const DIVERGED: [(&str, &str); 6] = [
    (
        "from-set",
        "Ferroan writes the `From:` header the way `MailboxAddress.ToString()` \
         does, which quotes a display name, where MimeKit's message writer leaves \
         one that needs no quoting bare; both parse to the same name and address, \
         and `docs/found/Q370b.md` records it",
    ),
    (
        "subject-injection",
        "Ferroan reduces a subject's line breaks to `?` where MimeKit strips them, \
         so on both sides the injected text stays inside the Subject header and \
         adds no header and no recipient; `docs/found/Q370b.md` records which of \
         the two reductions is the safer one",
    ),
    (
        "non-ascii",
        "Ferroan writes the subject reduced, every byte outside printable ASCII \
         as `?`, and the body as raw UTF-8 with no transfer encoding, where \
         MimeKit RFC 2047-encodes the subject and quoted-printable-encodes the \
         body; Ferroan loses the subject's text where the pin keeps it, \
         `docs/found/Q370b.md` records it",
    ),
    (
        "long-subject",
        "Ferroan writes a long subject on one line and MimeKit folds it over two \
         RFC 2047 words; no header is added on either side, `docs/found/Q370b.md` \
         records it",
    ),
    (
        "no-hostname",
        "an empty `host_domain_header_from` leaves the pin's \
         `MailboxAddress.Parse` at 478 to throw and its catch at 511-514 to log \
         `DefaultEmailModule Exception: Incomplete addr-spec token at offset 0`; \
         Ferroan's own mailbox parse refuses the same address, sends nothing and \
         logs nothing, `docs/found/Q370b.md` records it",
    ),
    (
        "address-injection",
        "a recipient address carrying a line break: the pin's \
         `MailboxAddress.TryParse` at 412 refuses it and returns without sending, \
         and Ferroan's `mailbox_loose` refuses it the same way and sends nothing. \
         Both answers are what this file witnesses",
    ),
];

const RECORDING: &str = include_str!("../../../fixtures/email-wire/observations.json");

fn recording() -> Vec<Value> {
    let value: Value = serde_json::from_str(RECORDING).expect("the wire fixture parses");
    assert_eq!(
        value.get("revision").and_then(Value::as_str),
        Some(PIN),
        "the recording is of a different pin"
    );
    for package in ["mailkit", "mimekit"] {
        assert_eq!(
            value.get(package).and_then(Value::as_str),
            Some(PACKAGES),
            "the recording measured a different {package}"
        );
    }
    value
        .get("cases")
        .and_then(Value::as_array)
        .expect("the recording holds cases")
        .to_vec()
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or("")
}

fn optional(value: &Value, name: &str) -> Option<String> {
    match value.get(name).and_then(Value::as_str) {
        Some(text) if !text.is_empty() => Some(text.to_owned()),
        _ => None,
    }
}

fn uuid_of(value: &Value, name: &str) -> Uuid {
    Uuid::parse_str(text(value, name)).expect("the recording carries a uuid")
}

fn decoded(case: &Value) -> Vec<u8> {
    let text = text(case, "data");
    if text.is_empty() {
        return Vec::new();
    }
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .expect("the recorded DATA section is base64")
}

/// The module the recording's case configures. The caps are the pin's defaults
/// for the keys the recording does not carry, and every one of them sits far
/// above what a single send reaches, so none of them can be what a case here is
/// witnessing.
fn config_of(case: &Value) -> EmailConfig {
    let settings = case.get("settings").expect("a case carries its settings");
    EmailConfig {
        enabled: true,
        host_name: text(settings, "host_name").to_owned(),
        // Not a recorded key. It has to match no address in the recording, or a
        // case would take the module's inter-object path instead of the SMTP one
        // it is here to witness.
        inter_object_host: "inter.invalid".to_owned(),
        external_objects: true,
        smtp: true,
        owner_per_hour: 500,
        prim_per_hour: 50,
        smtp_per_day: 100,
        smtp_addr_per_hour: 50,
        smtp_addr_rate_per_hour: 50,
        max_email_size: 4096,
        max_queue: 50,
        queue_timeout: 3600.0,
        smtp_from: optional(settings, "from"),
        start: 1000.0,
    }
}

fn settings_of(case: &Value, port: u16) -> SmtpSettings {
    let settings = case.get("settings").expect("a case carries its settings");
    SmtpSettings {
        host: "127.0.0.1".to_owned(),
        port: i32::from(port),
        // Every recorded case connects in the clear. `Auto` is what the pin's
        // two-argument `Connect` at 499 asks for, and against a server that does
        // not advertise `STARTTLS` it puts the same bytes on the wire as the
        // `None` the plain cases pass.
        tls: Tls::Auto,
        login: text(settings, "login").to_owned(),
        password: Secret::new(PASSWORD.to_owned()),
        verify_chain: true,
        verify_names: true,
        // MailKit sends the machine's own name and the recording masks it. The
        // region's configured host name is the identity the pin already puts in
        // the `From:` address; `docs/found/Q370b.md` records the difference.
        ehlo: text(settings, "host_name").to_owned(),
    }
}

fn request_of<'a>(case: &'a Value, local: &'a BTreeSet<Uuid>) -> SendRequest<'a> {
    let message = case.get("message").expect("a case carries its message");
    SendRequest {
        object_id: uuid_of(message, "object_id"),
        owner_id: uuid_of(message, "owner_id"),
        address: text(message, "address"),
        subject: text(message, "subject"),
        body: text(message, "body"),
        name: text(message, "name"),
        position: text(message, "position"),
        region: text(message, "region"),
        present: true,
        now: 1000.0,
        unix_time: 1_700_000_000,
        local,
    }
}

/// What the receiver saw.
struct Capture {
    commands: Vec<String>,
    data: Vec<u8>,
}

impl Capture {
    fn sections(&self) -> usize {
        usize::from(!self.data.is_empty())
    }

    /// The angle-bracket address of the first command beginning with `keyword`.
    /// The brackets are found rather than matched at the ends because `MAIL FROM`
    /// carries a `SIZE` parameter after them.
    fn address_of(&self, keyword: &str) -> Option<&str> {
        self.addresses_of(keyword).into_iter().next()
    }

    /// Every address a keyword's commands carry. `MAIL FROM:` carries the size after
    /// the brackets, so the angle brackets are found inside the command rather than
    /// by stripping a suffix off it.
    fn addresses_of(&self, keyword: &str) -> Vec<&str> {
        self.commands
            .iter()
            .filter_map(|command| {
                let rest = command.strip_prefix(keyword)?;
                let open = rest.find('<')? + 1;
                let close = open + rest[open..].find('>')?;
                Some(&rest[open..close])
            })
            .collect()
    }
}

/// The receiver `tools/email-wire-oracle` runs, in miniature: one connection, one
/// dialogue, the commands and the DATA section recorded. It advertises `SIZE`
/// always and `AUTH` only where the recording does, and it holds no certificate,
/// so `STARTTLS` is refused the way the recording's is.
async fn serve_one(
    listener: &TcpListener,
    advertise_auth: Option<&str>,
    wait: Duration,
) -> Option<Capture> {
    let Ok(Ok((mut stream, _peer))) = tokio::time::timeout(wait, listener.accept()).await else {
        return None;
    };
    let mut commands = Vec::new();
    let mut data = Vec::new();
    write_line(&mut stream, "220 ferroan-retest ESMTP").await?;
    loop {
        let Some(line) = read_line(&mut stream).await else {
            break;
        };
        let keyword = line
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        match keyword.as_str() {
            "EHLO" | "HELO" => {
                commands.push(format!("{keyword} {LOCAL_DOMAIN}"));
                let mut reply = String::from("250-ferroan-retest\r\n");
                if let Some(advertise) = advertise_auth {
                    reply.push_str("250-");
                    reply.push_str(advertise);
                    reply.push_str("\r\n");
                }
                reply.push_str("250 SIZE 10485760\r\n");
                stream.write_all(reply.as_bytes()).await.ok()?;
                stream.flush().await.ok()?;
            }
            "AUTH" => {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() == 2 && parts[1].eq_ignore_ascii_case("LOGIN") {
                    // The LOGIN challenge flow, recorded the way the oracle
                    // records it: the bare command as sent, then the two base64
                    // responses under the two 334s — the login's, which is not a
                    // secret and is kept, and the password's, which carries one
                    // and is marked.
                    commands.push(line.clone());
                    write_line(&mut stream, "334 VXNlciA=").await?;
                    let Some(user) = read_line(&mut stream).await else {
                        break;
                    };
                    commands.push(user);
                    write_line(&mut stream, "334 UGFzc3dvcmQ=").await?;
                    let Some(_secret) = read_line(&mut stream).await else {
                        break;
                    };
                    commands.push("<password>".to_owned());
                    write_line(&mut stream, "235 2.7.0 Authentication successful").await?;
                } else {
                    // The token carries the password, so only the mechanism is kept.
                    let mechanism = parts.get(1).copied().unwrap_or("");
                    commands.push(format!("AUTH {mechanism}"));
                    write_line(&mut stream, "235 2.7.0 Authentication successful").await?;
                }
            }
            "DATA" => {
                commands.push("DATA".to_owned());
                write_line(&mut stream, "354 End data with <CR><LF>.<CR><LF>").await?;
                data = read_data(&mut stream).await;
                write_line(&mut stream, "250 Ok: queued as 12345").await?;
            }
            "STARTTLS" => {
                commands.push(line.clone());
                write_line(&mut stream, "454 TLS not available due to temporary reason").await?;
            }
            "QUIT" => {
                commands.push("QUIT".to_owned());
                // The peer sends `QUIT` and closes without waiting, so the
                // goodbye may not reach it. The command is what is recorded.
                let _ = write_line(&mut stream, "221 Bye").await;
                break;
            }
            "MAIL" | "RCPT" => {
                commands.push(line.clone());
                write_line(&mut stream, "250 Ok").await?;
            }
            _ => {
                commands.push(line.clone());
                write_line(&mut stream, "500 Unrecognized command").await?;
            }
        }
    }
    Some(Capture { commands, data })
}

async fn write_line(stream: &mut TcpStream, line: &str) -> Option<()> {
    stream.write_all(line.as_bytes()).await.ok()?;
    stream.write_all(b"\r\n").await.ok()?;
    stream.flush().await.ok()
}

async fn read_line(stream: &mut TcpStream) -> Option<String> {
    let mut held = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte).await {
            Ok(0) => {
                return if held.is_empty() {
                    None
                } else {
                    Some(String::from_utf8_lossy(&held).into_owned())
                };
            }
            Ok(_) => {
                if byte[0] == b'\n' {
                    let mut text = String::from_utf8_lossy(&held).into_owned();
                    if text.ends_with('\r') {
                        text.pop();
                    }
                    return Some(text);
                }
                held.push(byte[0]);
                // A receiver for a test, not a server: a peer that never ends a
                // line is not waited for.
                if held.len() > 64 * 1024 {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
}

/// The DATA section, read to the `<CRLF>.<CRLF>` that ends it.
async fn read_data(stream: &mut TcpStream) -> Vec<u8> {
    const END: &[u8] = b"\r\n.\r\n";
    let mut data = Vec::new();
    let mut chunk = [0u8; 1024];
    while let Ok(read) = stream.read(&mut chunk).await {
        if read == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..read]);
        let Some(limit) = data.len().checked_sub(END.len()) else {
            continue;
        };
        // Scan from one byte before the new chunk's first possible match, so a
        // terminator split across two reads is still found.
        let from = limit.saturating_sub(read - 1);
        for at in from..=limit {
            if &data[at..at + END.len()] == END {
                data.truncate(at);
                return data;
            }
        }
    }
    data
}

/// Mask the two header values that belong to the machine that wrote them, the way
/// `tools/email-wire-oracle`'s `Normalise` does: a `Date`'s zone offset and a
/// `Message-Id`'s identifier are not portable, and neither carries a fact this
/// item is about.
fn normalise(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for line in data.split_inclusive(|byte| *byte == b'\n') {
        let masked: &[u8] = if line.starts_with(b"Date:") {
            b"Date: <date>\r\n"
        } else if line.starts_with(b"Message-Id:") {
            b"Message-Id: <message-id>\r\n"
        } else {
            line
        };
        out.extend_from_slice(masked);
    }
    out
}

/// The one command value that is a length rather than a fact. `SIZE` is the
/// encoded message's byte count, and the recording's MailKit counts the `Date`
/// and `Message-Id` bytes it stamps at send time, whose length varies between
/// runs — so the oracle records the parameter as `SIZE=<size>` and this puts the
/// same marker on Ferroan's own number, which the receiver's `SIZE`
/// advertisement makes worth sending. What is compared is that the parameter is
/// there and that the address before it is the envelope.
fn normalise_command(command: &str) -> String {
    let mut command = command.to_owned();
    if let Some(at) = command.find(" SIZE=") {
        command.truncate(at);
        command.push_str(" SIZE=<size>");
    }
    if command.starts_with("AUTH ") {
        command = command
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" ");
    }
    command
}

fn recorded_commands(case: &Value) -> Vec<String> {
    case.get("commands")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(normalise_command)
                .collect()
        })
        .unwrap_or_default()
}

fn observed_commands(capture: &Capture) -> Vec<String> {
    capture
        .commands
        .iter()
        .map(|command| normalise_command(command))
        .collect()
}

/// One recorded case replayed through the production path.
struct Run {
    /// What `SendEmail` answered.
    answer: Result<&'static str, Bound>,
    /// The transport's own view of its queue, taken after the send and before any
    /// await — see [`replay`]. It carries the settings' `Debug`, which is where a
    /// derived one would put the password.
    egress: String,
    capture: Option<Capture>,
    /// Held so the module, and the queue's sender with it, outlives the send.
    _module: EmailModule,
}

async fn replay(case: &Value) -> Run {
    let id = text(case, "id");
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    let port = listener.local_addr().expect("the bound port").port();
    let (egress, rx) = Egress::new(settings_of(case, port));
    // A clone, because the module takes the original below and the view is read
    // after the send. `Egress` is `Clone` over the same counters, so what the
    // clone prints is the queue this case's send left.
    let probe = egress.clone();
    let shutdown = Arc::new(Notify::new());
    let mut module = EmailModule::with_egress(config_of(case), egress)
        .expect("the recorded settings enable the module");
    let worker = module
        .spawn_egress(rx, Arc::clone(&shutdown))
        .expect("the module holds a transport");
    let local = BTreeSet::new();
    let answer = module.send(request_of(case, &local));
    // No `await` between the send and this line, so the worker spawned above has
    // not been polled once and what this reads is what the send left and not what
    // the transport has since drained. That is the whole claim the two refused
    // cases make: nothing was queued for an address the module turned away.
    let egress_view = format!("{probe:?}");
    // A case that sends waits for the connection; one that refuses must show that
    // none was opened, which is a much shorter wait and a stronger claim.
    let waiting = if matches!(answer, Ok("smtp")) {
        ACCEPT
    } else {
        NEGATIVE
    };
    let advertise = AUTH_ADVERTISED
        .iter()
        .find(|(named, _)| *named == id)
        .map(|(_, advertise)| *advertise);
    let capture = serve_one(&listener, advertise, waiting).await;
    shutdown.notify_waiters();
    worker.abort();
    let _ = worker.await;
    Run {
        answer,
        egress: egress_view,
        capture,
        _module: module,
    }
}

fn assert_sent<'a>(case: &Value, run: &'a Run) -> &'a Capture {
    let id = text(case, "id");
    assert!(
        matches!(run.answer, Ok("smtp")),
        "{id}: SendEmail answered {:#?}, not the SMTP path",
        run.answer
    );
    assert!(
        !run.egress.contains(PASSWORD),
        "{id}: the transport's Debug output carries the configured password"
    );
    // The same view read from the other side: a case that sends left one mail on
    // the queue when the send returned. Together with the `queued: 0` the two
    // refused cases assert, this pins the view to the state after the send, so a
    // view taken before it reads 0 here and reddens this line.
    assert!(
        run.egress.contains("queued: 1"),
        "{id}: the mail the send put on the queue was not there when it returned — \
         {egress}",
        egress = run.egress
    );
    let capture = run
        .capture
        .as_ref()
        .unwrap_or_else(|| panic!("{id}: nothing connected"));
    assert_eq!(
        observed_commands(capture),
        recorded_commands(case),
        "{id}: the command sequence"
    );
    assert_eq!(
        capture.sections(),
        case.get("sections").and_then(Value::as_u64).unwrap_or(0) as usize,
        "{id}: the number of DATA sections"
    );
    let envelope_from = case
        .get("envelope_from")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim_matches(['<', '>'])
        .to_owned();
    assert_eq!(
        capture.address_of("MAIL FROM:"),
        Some(envelope_from.as_str()),
        "{id}: the envelope sender"
    );
    let recorded_to: Vec<&str> = case
        .get("envelope_to")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(|address| address.trim_matches(['<', '>']))
                .collect()
        })
        .unwrap_or_default();
    let observed_to: Vec<&str> = capture.addresses_of("RCPT TO:");
    assert_eq!(observed_to, recorded_to, "{id}: the envelope recipients");
    capture
}

/// Every line of `data` except the headers named `names` and the folded continuations
/// of one.
///
/// MimeKit folds a header too long for one line over several, each but the first
/// starting with a space, which is what `long-subject` records; Ferroan writes a header
/// on one line. Dropping only the line that starts with the name would leave the
/// recording's continuation in the comparison, so a line opening with a space or a tab
/// after a dropped header goes with it.
fn lines_without_headers<'a>(data: &'a [u8], names: &[&str]) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut folded = false;
    for line in data.split_inclusive(|byte| *byte == b'\n') {
        let continuation = matches!(line.first(), Some(b' ') | Some(b'\t'));
        if continuation && folded {
            continue;
        }
        folded = !continuation && names.iter().any(|name| line.starts_with(name.as_bytes()));
        if !folded {
            out.push(line);
        }
    }
    out
}

fn line_named<'a>(data: &'a [u8], name: &str) -> Option<&'a [u8]> {
    data.split_inclusive(|byte| *byte == b'\n')
        .find(|line| line.starts_with(name.as_bytes()))
}

/// The header block: every line up to and including the blank one that ends it.
fn header_block(data: &[u8]) -> &[u8] {
    match data.windows(4).position(|window| window == b"\r\n\r\n") {
        Some(at) => &data[..at + 2],
        None => data,
    }
}

#[tokio::test]
async fn the_wire_dialogue_and_the_message_match_the_email_wire_oracle() {
    for case in recording() {
        let id = text(&case, "id");
        let run = replay(&case).await;
        if BYTE_EXACT.contains(&id) {
            assert_byte_exact(&case, &run);
        } else {
            assert_accounted(&case, &run, id);
        }
    }
}

/// A case the recording reproduces byte for byte.
fn assert_byte_exact(case: &Value, run: &Run) {
    let id = text(case, "id");
    let capture = assert_sent(case, run);
    assert_eq!(
        normalise(&capture.data),
        normalise(&decoded(case)),
        "{id}: the DATA section"
    );
}

/// A case the recording does not reproduce, witnessed against what Ferroan writes
/// instead and against the difference [`DIVERGED`] names.
fn assert_accounted(case: &Value, run: &Run, id: &str) {
    match id {
        "from-set" => {
            let capture = assert_sent(case, run);
            assert_eq!(
                lines_without_headers(&normalise(&capture.data), &["From:"]),
                lines_without_headers(&normalise(&decoded(case)), &["From:"]),
                "{id}: everything but the From header"
            );
            assert_eq!(
                line_named(&capture.data, "From:"),
                Some(&b"From: \"Grid Operator\" <operator@example.com>\r\n"[..]),
                "{id}: the configured sender's display name"
            );
        }
        "subject-injection" => {
            let capture = assert_sent(case, run);
            assert_eq!(
                lines_without_headers(&normalise(&capture.data), &["Subject:"]),
                lines_without_headers(&normalise(&decoded(case)), &["Subject:"]),
                "{id}: everything but the Subject header"
            );
            assert_eq!(
                line_named(&capture.data, "Subject:"),
                Some(&b"Subject: real??X-Injected: yes??\r\n"[..]),
                "{id}: the subject's line breaks reduced, not removed"
            );
            assert!(
                capture
                    .data
                    .split(|byte| *byte == b'\n')
                    .filter(|line| line.starts_with(b"X-Injected"))
                    .count()
                    == 0,
                "{id}: the injected text became a header of its own"
            );
        }
        "non-ascii" => {
            let capture = assert_sent(case, run);
            assert!(
                header_block(&capture.data).iter().all(|byte| *byte < 0x80),
                "{id}: a header carried a byte outside the 7-bit ASCII a header may hold"
            );
            assert_eq!(
                line_named(&capture.data, "Subject:"),
                Some(&b"Subject: h??llo ??????\r\n"[..]),
                "{id}: the subject's non-ASCII bytes reduced, one `?` per byte"
            );
            assert!(
                !capture
                    .data
                    .windows(b"Content-Transfer-Encoding".len())
                    .any(|window| window == b"Content-Transfer-Encoding"),
                "{id}: a transport encoding Ferroan does not declare"
            );
            // The body is not a header, so it carries the text's own bytes under the
            // `charset=utf-8` the message declares. MimeKit writes them quoted-printable
            // and declares that encoding; `docs/found/Q370b.md` records the difference.
            let text = "Object-Name: Prím Nâme\r\nRegion: Ferroan Test Région\r\nLocal-Position: 128, 64, 100\r\n\r\ncafé";
            assert!(
                capture
                    .data
                    .windows(text.len())
                    .any(|window| window == text.as_bytes()),
                "{id}: the object's own lines and the mail's text"
            );
        }
        "long-subject" => {
            let capture = assert_sent(case, run);
            let subject = format!("Subject: {}\r\n", "s".repeat(120));
            assert_eq!(
                line_named(&capture.data, "Subject:"),
                Some(subject.as_bytes()),
                "{id}: a long subject written on one line"
            );
            assert!(
                !capture
                    .data
                    .windows("=?utf-8?".len())
                    .any(|window| window == b"=?utf-8?"),
                "{id}: an RFC 2047 word Ferroan does not write"
            );
            assert_eq!(
                lines_without_headers(&normalise(&capture.data), &["Subject:"]),
                lines_without_headers(&normalise(&decoded(case)), &["Subject:"]),
                "{id}: everything but the Subject header"
            );
        }
        "no-hostname" | "address-injection" => {
            let expected = if id == "no-hostname" {
                "smtpfail"
            } else {
                "mailbox"
            };
            assert_eq!(
                run.answer,
                Ok(expected),
                "{id}: SendEmail answered {:#?}",
                run.answer
            );
            assert!(
                run.capture.is_none(),
                "{id}: a transport connected for an address the module refused"
            );
            assert!(
                run.egress.contains("queued: 0"),
                "{id}: the transport's queue was not empty — {egress}",
                egress = run.egress
            );
        }
        other => panic!("the recording gained `{other}`, which no table names"),
    }
}

#[tokio::test]
async fn every_recorded_case_is_witnessed_or_accounted_for() {
    let cases = recording();
    let recorded: Vec<&str> = cases.iter().map(|case| text(case, "id")).collect();
    assert_eq!(
        recorded.len(),
        BYTE_EXACT.len() + DIVERGED.len(),
        "the two tables do not cover the recording"
    );
    for id in &recorded {
        assert!(
            BYTE_EXACT.contains(id) || DIVERGED.iter().any(|(named, _)| named == id),
            "the recording gained `{id}`, which neither table names"
        );
    }
    for (named, _) in &DIVERGED {
        assert!(!BYTE_EXACT.contains(named), "`{named}` is in both tables");
    }
    for id in &BYTE_EXACT {
        assert!(
            recorded.iter().any(|recorded| recorded == id),
            "`{id}` is in the byte-exact table but not in the recording"
        );
    }
}

/// The receiver advertises `AUTH` where and only where the recording's own
/// dialogue shows an `AUTH` command, so the receiver's configuration cannot drift
/// from the experiment it is part of.
#[test]
fn the_receiver_advertises_what_the_case_says() {
    let cases = recording();
    let advertising: Vec<&str> = cases
        .iter()
        .filter(|case| {
            case.get("commands")
                .and_then(Value::as_array)
                .is_some_and(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .any(|command| command.starts_with("AUTH "))
                })
        })
        .map(|case| text(case, "id"))
        .collect();
    assert_eq!(
        advertising,
        AUTH_ADVERTISED
            .iter()
            .map(|(named, _)| *named)
            .collect::<Vec<_>>(),
        "the recording's authenticated cases moved"
    );
}
