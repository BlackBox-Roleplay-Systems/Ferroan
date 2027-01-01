// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The region's currency endpoints against `fixtures/money/currency.txt`, the
//! money oracle's Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` recording of
//! the pinned `SampleMoneyModule`'s four handlers, serialized by the pin's own
//! `XmlRpcResponseSerializer` the way `BaseHttpServer.HandleXmlRpcRequests`
//! (1406–1417) serializes it.
//!
//! Every expected body below is a byte of that run. None is a Ferroan round
//! trip: the request is the body the oracle fed the pinned handler, the reply is
//! the bytes the pinned handler's value became, and the comparison is exact.
//! See [tools/money-oracle/README.md](../../../tools/money-oracle/README.md).

use std::io::Write;

use axum::Router;
use axum::http::StatusCode;
use ferroan_region::currency;
use ferroan_region::xmlrpc::{BODY_BYTE_CAP, VALUE_BYTE_CAP};
use ferroan_scene::features::SimulatorFeatures;
use ferroan_scene::money::{
    CURRENCY_BASE_URI, CURRENCY_PATH, LAND_TOOL_PATH, append_end_slash, currency_base_uri,
};
use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const FIXTURE: &str = include_str!("../../../fixtures/money/currency.txt");

/// One recorded block: a `[name]` line, its `key value` lines and its indented
/// member lines.
struct Case {
    name: String,
    lines: Vec<(String, String)>,
    members: Vec<String>,
}

impl Case {
    fn value(&self, key: &str) -> Option<String> {
        self.lines
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
    }

    fn number(&self, key: &str) -> Option<usize> {
        self.value(key)?.parse().ok()
    }

    /// A block that answered a reply, so it carries the bytes.
    fn answered(&self) -> bool {
        self.value("xml").is_some()
    }

    /// A block whose reply the dispatch itself built: the `-32601` fault. It
    /// carries bytes like an answered one, and 1395's `AddHeader` is inside the
    /// `if (methodWasFound)` block, so it is the one recorded reply that goes
    /// out with no `Access-Control-Allow-Origin`.
    fn faulted(&self) -> bool {
        self.value("xml").is_some_and(|xml| xml.contains("<fault>"))
    }
}

fn cases() -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    let mut current: Option<Case> = None;
    for line in FIXTURE.lines() {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            if let Some(finished) = current.take() {
                out.push(finished);
            }
            current = Some(Case {
                name: name.to_owned(),
                lines: Vec::new(),
                members: Vec::new(),
            });
            continue;
        }
        let Some(case) = current.as_mut() else {
            continue;
        };
        if let Some(member) = line.strip_prefix("  ") {
            case.members.push(member.to_owned());
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        case.lines.push((key.to_owned(), value.to_owned()));
    }
    if let Some(finished) = current {
        out.push(finished);
    }
    out
}

/// How many blocks the fixture records a reply for, counted from the fixture
/// text under the parser's own rule: a block opened by a `[name]` line and
/// carrying an `xml` key line, member lines excluded, a bare `xml` line
/// counting as the parser's `split_once` fallback does. The test that compares
/// every recorded reply counts this independently of `cases()` and asserts an
/// exact number against it, so a block the parser stops reading reddens the
/// count even when the fixture has grown since the test's literal was last
/// looked at.
fn recorded_answered_cases(fixture: &str) -> usize {
    let mut recorded = 0;
    let mut in_block = false;
    let mut block_answered = false;
    for line in fixture.lines() {
        if line
            .strip_prefix('[')
            .is_some_and(|rest| rest.strip_suffix(']').is_some())
        {
            if in_block && block_answered {
                recorded += 1;
            }
            in_block = true;
            block_answered = false;
            continue;
        }
        if !in_block || line.starts_with("  ") {
            continue;
        }
        if line.split_once(' ').map_or(line, |(key, _)| key) == "xml" {
            block_answered = true;
        }
    }
    if in_block && block_answered {
        recorded += 1;
    }
    recorded
}

/// Undo the oracle's one-line escaping (`Escape`): a backslash, a line feed, a
/// carriage return and a tab are the only things it writes.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// A serving task that stops with the test that started it.
///
/// Dropping a `JoinHandle` detaches its task rather than cancelling it, so a
/// test that binds the handle and never uses it leaves the listener serving
/// until its runtime ends. Holding the handle in a guard whose `Drop` aborts
/// the task makes the test's own scope the bound on the work it started.
struct Server(tokio::task::JoinHandle<()>);

impl Drop for Server {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The region's currency routes on a loopback listener, as `serve` merges them
/// into the region's own app. The guard the second half of the tuple carries
/// aborts the serving task when the test that bound it ends.
async fn serve(enabled: bool) -> (String, Server) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("address"));
    let app: Router = currency::routes(enabled);
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    (base, Server(server))
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client")
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn limit_hits(limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// Every reply the oracle recorded, posted to both paths and compared byte for
/// byte: the status, the headers the dispatch sets — 1395's CORS header inside
/// the `if (methodWasFound)` block and 1419–1421's status, content type and
/// closed connection for both branches — the length and the body.
#[tokio::test]
async fn every_recorded_reply_is_written_byte_for_byte() {
    let (base, _server) = serve(true).await;
    let http = client();
    let mut checked = 0;
    for case in cases() {
        if !case.answered() {
            continue;
        }
        let request = unescape(&case.value("request").expect("a recorded request"));
        let expected = unescape(&case.value("xml").expect("a recorded reply"));
        let recorded_length = case.number("bytes").expect("a recorded length");
        assert_eq!(
            expected.len(),
            recorded_length,
            "case {} records {} bytes but its xml is {}",
            case.name,
            expected.len(),
            recorded_length
        );
        for path in [CURRENCY_PATH, LAND_TOOL_PATH] {
            let response = http
                .post(format!("{base}{path}"))
                .body(request.clone())
                .send()
                .await
                .expect("the post reaches the region");
            assert_eq!(response.status(), StatusCode::OK, "{} {}", case.name, path);
            assert_eq!(
                response
                    .headers()
                    .get("content-type")
                    .and_then(|value| value.to_str().ok()),
                Some("text/xml"),
                "{} {}",
                case.name,
                path
            );
            // 1395's `AddHeader` is the last statement of the
            // `if (methodWasFound)` block, so the recorded fault — the one
            // reply in the file the dispatch built itself — goes out with no
            // CORS header, and the content type and the closed connection
            // 1419–1421 set for both.
            assert_eq!(
                response
                    .headers()
                    .get("access-control-allow-origin")
                    .and_then(|value| value.to_str().ok()),
                if case.faulted() { None } else { Some("*") },
                "{} {}",
                case.name,
                path
            );
            assert_eq!(
                response
                    .headers()
                    .get("connection")
                    .and_then(|value| value.to_str().ok()),
                Some("close"),
                "{} {}",
                case.name,
                path
            );
            let bytes = response.bytes().await.expect("the body");
            assert_eq!(
                std::str::from_utf8(&bytes).expect("utf-8"),
                expected,
                "case {} on {path}",
                case.name
            );
            assert_eq!(
                digest(&bytes),
                case.value("sha256").expect("a recorded digest"),
                "case {} on {path}",
                case.name
            );
            checked += 1;
        }
    }
    // The count is exact, not a floor. A floor cannot see the one failure
    // this leg exists for: every per-case comparison above runs only on cases
    // the parser read, so a block the parser stops reading - one the fixture
    // grew into, say - is invisible to them, and a floor at fifteen stays
    // green around it. The recorded number is counted from the fixture text
    // independently of `cases()`, and the literal anchors the scan: if the
    // rule ever stops matching, scan and loop fall together and the literal
    // goes red instead of the pair agreeing on nothing. Both paths are posted
    // per answered case, so `checked` must equal twice the recorded count
    // whether the fixture grew or shrank; raising the literal is a deliberate
    // edit for the day the oracle records more replies.
    let recorded = recorded_answered_cases(FIXTURE);
    assert_eq!(
        recorded, 15,
        "the fixture's answered-case count moved from 15 to {recorded}: the oracle recorded different cases, so raise this literal deliberately"
    );
    assert_eq!(
        checked,
        2 * recorded,
        "every recorded answered case is posted to both paths: {checked} replies for {recorded} cases"
    );
}

/// The two path constants, compared against the fixture's
/// `registered paths` line — the pin's recording of what `AddRegion`
/// registers, not the code's own literals. Both constants carry the
/// registration and every post in this file, so a wrong pair would keep
/// all of them green; only the recording can catch it. The four names get
/// the same anchoring in `the_four_names_dispatch_and_another_is_the_fault`.
#[test]
fn the_two_path_constants_are_the_recorded_paths() {
    let registered = FIXTURE
        .lines()
        .find_map(|line| line.strip_prefix("registered paths "))
        .expect("the fixture names the registered paths");
    let paths: Vec<&str> = registered.split(' ').collect();
    assert_eq!(paths, [CURRENCY_PATH, LAND_TOOL_PATH]);
}

/// The four method names dispatch, and a name that is not one of them is the
/// fault. The recorded `registered methods` line is the four names; each is
/// posted here and answers something other than the fault, and a near miss
/// answers the fault the fixture recorded for `unknown-method`.
#[tokio::test]
async fn the_four_names_dispatch_and_another_is_the_fault() {
    let (base, _server) = serve(true).await;
    let http = client();
    let registered = FIXTURE
        .lines()
        .find_map(|line| line.strip_prefix("registered methods "))
        .expect("the fixture names the registered methods");
    let names: Vec<&str> = registered.split(' ').collect();
    assert_eq!(
        names,
        [
            "getCurrencyQuote",
            "buyCurrency",
            "preflightBuyLandPrep",
            "buyLandPrep"
        ]
    );
    let body = |method: &str| {
        format!(
            "<?xml version=\"1.0\"?><methodCall><methodName>{method}</methodName>\
             <params><param><value><struct><member><name>currencyBuy</name>\
             <value><i4>5</i4></value></member></struct></value></param></params></methodCall>"
        )
    };
    for name in &names {
        let response = http
            .post(format!("{base}{CURRENCY_PATH}"))
            .body(body(name))
            .send()
            .await
            .expect("the post");
        let cors = response
            .headers()
            .get("access-control-allow-origin")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let text = response.text().await.expect("the body");
        assert_eq!(
            cors.as_deref(),
            Some("*"),
            "{name} is answered, so 1395 sends the CORS header"
        );
        assert!(!text.contains("<fault>"), "{name} answered a fault: {text}");
        assert!(
            text.contains("<name>success</name>"),
            "{name} answered {text}"
        );
    }
    // A name one character short of the first is the fault the fixture recorded.
    let recorded = cases()
        .into_iter()
        .find(|case| case.name == "unknown-method")
        .expect("the fixture records the fault");
    let response = http
        .post(format!("{base}{CURRENCY_PATH}"))
        .body(unescape(&recorded.value("request").expect("the request")))
        .send()
        .await
        .expect("the post");
    assert_eq!(response.status(), StatusCode::OK);
    // 1395's `AddHeader` is the last statement of the `if (methodWasFound)`
    // block, so the not-found fault the `else` at 1397–1404 builds goes out
    // without the CORS header an answered handler carries, and with the content
    // type and the closed connection 1419–1421 set for both.
    assert!(
        response
            .headers()
            .get("access-control-allow-origin")
            .is_none(),
        "the pin sends no CORS header with the not-found fault"
    );
    assert_eq!(
        response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/xml")
    );
    assert_eq!(
        response
            .headers()
            .get("connection")
            .and_then(|value| value.to_str().ok()),
        Some("close")
    );
    assert_eq!(
        std::str::from_utf8(&response.bytes().await.expect("the body")).expect("utf-8"),
        unescape(&recorded.value("xml").expect("the xml"))
    );
}

/// The refusals the dispatch answers with a 404 and no body (1336–1349): two
/// documents the pin's deserializer refuses — `deserialize-overflow`, where the
/// pin's `Int32` read threw `OverflowException`, and `deserialize-duplicate-member`,
/// where the member posted twice threw `ArgumentException`, the refusal Q568's
/// `queue-duplicate-int-value` measured before it — a blank method name, and a
/// body that is not a `methodCall` at all. The first two are posted from the
/// fixture, each with its measured verdict asserted; the rest are Ferroan's own,
/// read off 1343–1349.
#[tokio::test]
async fn a_document_the_dispatch_refuses_is_a_404() {
    let (base, _server) = serve(true).await;
    let http = client();
    let overflow = cases()
        .into_iter()
        .find(|case| case.name == "deserialize-overflow")
        .expect("the fixture records the overflow");
    assert!(
        !overflow.answered(),
        "the pin threw, so it recorded no reply"
    );
    assert!(
        overflow
            .value("deserialized")
            .is_some_and(|value| value.starts_with("false")),
        "the oracle measured the refusal"
    );
    let duplicate = cases()
        .into_iter()
        .find(|case| case.name == "deserialize-duplicate-member")
        .expect("the fixture records the duplicate member");
    assert!(
        !duplicate.answered(),
        "the pin threw, so it recorded no reply"
    );
    assert!(
        duplicate
            .value("deserialized")
            .is_some_and(|value| value.starts_with("false")),
        "the oracle measured the deserializer throwing on the repeated member"
    );
    let blank = "<?xml version=\"1.0\"?><methodCall><methodName>   </methodName></methodCall>";
    for (what, body) in [
        (
            "an integer past Int32",
            unescape(&overflow.value("request").expect("the request")),
        ),
        (
            "a member posted twice",
            unescape(&duplicate.value("request").expect("the request")),
        ),
        ("a blank method name", blank.to_owned()),
        (
            "not a methodCall",
            "<html><body>no</body></html>".to_owned(),
        ),
        ("an empty body", String::new()),
    ] {
        let response = http
            .post(format!("{base}{CURRENCY_PATH}"))
            .body(body)
            .send()
            .await
            .unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{what}");
        // Both 404 arms return at 1340 and 1348, before 1395's `AddHeader` and
        // before 1421's content type, so a refusal carries neither. Each sets
        // `KeepAlive = false` itself, at 1339 and 1347, so the closed
        // connection is the pin's and not Ferroan's.
        assert!(
            response
                .headers()
                .get("access-control-allow-origin")
                .is_none(),
            "{what}: the pin returns before the CORS header"
        );
        assert!(
            response.headers().get("content-type").is_none(),
            "{what}: the pin returns before the content type"
        );
        assert_eq!(
            response
                .headers()
                .get("connection")
                .and_then(|value| value.to_str().ok()),
            Some("close"),
            "{what}: 1339 and 1347 close the connection themselves"
        );
        let bytes = response.bytes().await.expect("the body");
        assert!(bytes.is_empty(), "{what} answered {} bytes", bytes.len());
    }
}

/// A departure pin, not a parity claim. `deserialize-unparsable-i4` measures the
/// pin's own `XmlRpcRequestDeserializer` throwing `FormatException` on an `<i4>`
/// whose text is not a number, which fails the whole document and answers 404 at
/// 1336–1341 without dispatching. Ferroan's shared parser downgrades that
/// element to `XmlValue::Other`, the transport reads it as a non-integer member
/// and answers the quote of 0 a missing parameter gets — the same 496 bytes and
/// the same digest the two recorded zero-quote cases carry. The fix is a distinct
/// value shape in Q568's `parse_value`, and that row measured the same
/// `Library/xmlrpc.dll` and left its typing unchanged; this test turns red when
/// someone changes that, which is the point of pinning a departure.
/// [D194](../../../docs/DECISIONS.md) records the divergence and the row that
/// owns the parser fix; [docs/found/Q709.md](../../../docs/found/Q709.md) carries
/// the measurement.
#[tokio::test]
async fn an_unparsable_i4_answers_a_quote_where_the_pin_refuses_the_document() {
    let (base, _server) = serve(true).await;
    let http = client();
    let refused = cases()
        .into_iter()
        .find(|case| case.name == "deserialize-unparsable-i4")
        .expect("the fixture measures the refusal");
    assert!(
        refused
            .value("deserialized")
            .is_some_and(|value| value.starts_with("false")),
        "the oracle measured the deserializer throwing"
    );
    let zero = cases()
        .into_iter()
        .find(|case| case.name == "quote-no-params")
        .expect("the fixture records a quote with no parameter");
    for path in [CURRENCY_PATH, LAND_TOOL_PATH] {
        let response = http
            .post(format!("{base}{path}"))
            .body(unescape(&refused.value("request").expect("the request")))
            .send()
            .await
            .expect("the post");
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "{path}: Ferroan answers the quote where the pin answers 404"
        );
        let bytes = response.bytes().await.expect("the body");
        assert_eq!(
            std::str::from_utf8(&bytes).expect("utf-8"),
            unescape(&zero.value("xml").expect("a recorded reply")),
            "{path}: an unreadable integer reads as a missing one"
        );
        assert_eq!(
            bytes.len(),
            zero.number("bytes").expect("a recorded length"),
            "{path}"
        );
        assert_eq!(
            digest(&bytes),
            zero.value("sha256").expect("a recorded digest"),
            "{path}"
        );
    }
}

/// A departure pin, not a parity claim, and the same family as the test above.
/// `deserialize-second-param-overflow` measures the pin's deserializer reading
/// every parameter and throwing `OverflowException` on the `<i4>` past `Int32`
/// in the second one, which fails the whole document and answers 404 at
/// 1336–1341 without dispatching. Ferroan's `parse_call` reads the first
/// parameter's `<struct>` alone and discards the rest, so the refusal the
/// transport re-applies never sees that integer: the document is dispatched and
/// answers the quote of 5 its first parameter earns — the same bytes the
/// recorded `quote-int` case carries. The fix is a change to the parser the row
/// Q568 owns, [D194](../../../docs/DECISIONS.md) records it, and this test
/// turns red when either the typing or the positions the parser reads change.
#[tokio::test]
async fn an_overflow_i4_in_a_second_param_answers_a_quote_where_the_pin_refuses_the_document() {
    let (base, _server) = serve(true).await;
    let http = client();
    let refused = cases()
        .into_iter()
        .find(|case| case.name == "deserialize-second-param-overflow")
        .expect("the fixture measures the refusal");
    assert!(
        !refused.answered(),
        "the pin threw, so it recorded no reply"
    );
    assert!(
        refused
            .value("deserialized")
            .is_some_and(|value| value.starts_with("false")),
        "the oracle measured the deserializer throwing"
    );
    let earned = cases()
        .into_iter()
        .find(|case| case.name == "quote-int")
        .expect("the fixture records the quote of 5");
    for path in [CURRENCY_PATH, LAND_TOOL_PATH] {
        let response = http
            .post(format!("{base}{path}"))
            .body(unescape(&refused.value("request").expect("the request")))
            .send()
            .await
            .expect("the post");
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "{path}: Ferroan answers the quote where the pin answers 404"
        );
        let bytes = response.bytes().await.expect("the body");
        assert_eq!(
            std::str::from_utf8(&bytes).expect("utf-8"),
            unescape(&earned.value("xml").expect("a recorded reply")),
            "{path}: the second parameter is discarded, not refused"
        );
        assert_eq!(
            bytes.len(),
            earned.number("bytes").expect("a recorded length"),
            "{path}"
        );
        assert_eq!(
            digest(&bytes),
            earned.value("sha256").expect("a recorded digest"),
            "{path}"
        );
    }
}

/// The same family at the other position:
/// `deserialize-non-struct-param-overflow` measures the pin's deserializer
/// throwing `OverflowException` on an `<i4>` past `Int32` in a first parameter
/// that is not a struct — the deserializer reads the integer wherever it sits —
/// which fails the whole document and answers 404 at 1336–1341. Ferroan's
/// `parse_call` reads no members from a parameter whose value is not a struct,
/// the re-applied refusal sees nothing, and the document answers the quote of 0
/// a missing parameter gets — the same bytes the recorded `quote-no-params`
/// case carries. [D194](../../../docs/DECISIONS.md) records it and this test
/// turns red when the parser's typing changes.
#[tokio::test]
async fn an_overflow_i4_in_a_non_struct_param_answers_a_quote_where_the_pin_refuses_the_document() {
    let (base, _server) = serve(true).await;
    let http = client();
    let refused = cases()
        .into_iter()
        .find(|case| case.name == "deserialize-non-struct-param-overflow")
        .expect("the fixture measures the refusal");
    assert!(
        !refused.answered(),
        "the pin threw, so it recorded no reply"
    );
    assert!(
        refused
            .value("deserialized")
            .is_some_and(|value| value.starts_with("false")),
        "the oracle measured the deserializer throwing"
    );
    let zero = cases()
        .into_iter()
        .find(|case| case.name == "quote-no-params")
        .expect("the fixture records a quote with no parameter");
    for path in [CURRENCY_PATH, LAND_TOOL_PATH] {
        let response = http
            .post(format!("{base}{path}"))
            .body(unescape(&refused.value("request").expect("the request")))
            .send()
            .await
            .expect("the post");
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "{path}: Ferroan answers the quote where the pin answers 404"
        );
        let bytes = response.bytes().await.expect("the body");
        assert_eq!(
            std::str::from_utf8(&bytes).expect("utf-8"),
            unescape(&zero.value("xml").expect("a recorded reply")),
            "{path}: a parameter the parser reads no members from is not refused"
        );
        assert_eq!(
            bytes.len(),
            zero.number("bytes").expect("a recorded length"),
            "{path}"
        );
        assert_eq!(
            digest(&bytes),
            zero.value("sha256").expect("a recorded digest"),
            "{path}"
        );
    }
}

/// A body past the bound is refused and reported exactly once. The pin caps no
/// body, so the 413 is Ferroan's; the report is what makes the refusal legible,
/// and the count is exact because a gzip body that inflates past the cap is
/// charged by `inflate` and must not be charged a second time by the arm that
/// answers the 413 for it.
///
/// The counter is a process global and this is the only test in the binary that
/// posts a body past the bound, so the delta over one post is exactly one.
#[tokio::test]
async fn an_oversized_body_is_refused_and_reported() {
    let (base, _server) = serve(true).await;
    let http = client();

    // A plain body one byte past the bound.
    let before = limit_hits("xmlrpc.body-bytes");
    let response = http
        .post(format!("{base}{CURRENCY_PATH}"))
        .body("x".repeat(BODY_BYTE_CAP + 1))
        .send()
        .await
        .expect("the post");
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        limit_hits("xmlrpc.body-bytes") - before,
        1,
        "the plain refusal reported xmlrpc.body-bytes exactly once"
    );

    // Small compressed, large uncompressed: the bound is on the decoded length,
    // because inflation is where a small post becomes a large document, and it
    // is reported once for the same reason.
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&vec![b'x'; BODY_BYTE_CAP * 4])
        .expect("write");
    let compressed = encoder.finish().expect("finish");
    assert!(
        compressed.len() < BODY_BYTE_CAP,
        "the gzip body itself must be under the bound: {} bytes",
        compressed.len()
    );
    let before = limit_hits("xmlrpc.body-bytes");
    for header in ["content-encoding", "x-content-encoding"] {
        let response = http
            .post(format!("{base}{LAND_TOOL_PATH}"))
            .header(header, "gzip")
            .body(compressed.clone())
            .send()
            .await
            .expect("the post");
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE, "{header}");
    }
    assert_eq!(
        limit_hits("xmlrpc.body-bytes") - before,
        2,
        "each gzip refusal reported xmlrpc.body-bytes exactly once"
    );

    // A body of exactly the bound is read, not refused: the cap is inclusive,
    // as `xmlrpc.rs`'s `bound` is, and what answers is the 404 of a document
    // that is not a `methodCall` rather than the 413 of one too long. The
    // counter does not move for it.
    let before = limit_hits("xmlrpc.body-bytes");
    let response = http
        .post(format!("{base}{LAND_TOOL_PATH}"))
        .body("x".repeat(BODY_BYTE_CAP))
        .send()
        .await
        .expect("the post");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        limit_hits("xmlrpc.body-bytes"),
        before,
        "a body at the cap is read, not refused"
    );
}

/// A member value past [`VALUE_BYTE_CAP`] inside a body under
/// [`BODY_BYTE_CAP`]: the currency transport answers the 413 and reports
/// `xmlrpc.value-bytes`, where the pin caps no member value at all — the row
/// for that bound in `docs/LIMITS.md` says the pin's struct members, channel,
/// message id and `Sdata` have no cap — so it parses the document and the
/// quote answers 200. The 413 is Ferroan's own and is recorded the way the
/// body cap's is. `xmlrpc.body-bytes` is deliberately not asserted for it:
/// that counter is process-global and `an_oversized_body_is_refused_and_reported`
/// reports the same id in this binary, so an exact delta here would be a race
/// against a parallel test rather than a measurement. The value id has no other
/// reporter in this binary, which is what makes its delta of exactly one a
/// measurement: the refusal is the value's, charged inside `read_members`.
#[tokio::test]
async fn a_member_past_the_value_cap_is_refused_where_the_pin_parses_it() {
    let (base, _server) = serve(true).await;
    let http = client();
    let filler = "x".repeat(VALUE_BYTE_CAP + 64);
    let body = format!(
        "<methodCall><methodName>getCurrencyQuote</methodName><params><param>\
         <value><struct><member><name>amount</name><value><string>{filler}</string>\
         </value></member></struct></value></param></params></methodCall>"
    );
    assert!(
        body.len() < BODY_BYTE_CAP,
        "the body must be under the body cap or the wrong bound answers: {} bytes",
        body.len()
    );
    assert!(filler.len() > VALUE_BYTE_CAP);
    for path in [CURRENCY_PATH, LAND_TOOL_PATH] {
        let before_value = limit_hits("xmlrpc.value-bytes");
        let response = http
            .post(format!("{base}{path}"))
            .body(body.clone())
            .send()
            .await
            .expect("the post");
        assert_eq!(
            response.status(),
            StatusCode::PAYLOAD_TOO_LARGE,
            "{path}: the pin has no cap on a member value and answers the quote"
        );
        let bytes = response.bytes().await.expect("the body");
        assert!(bytes.is_empty(), "{path} answered {} bytes", bytes.len());
        assert_eq!(
            limit_hits("xmlrpc.value-bytes") - before_value,
            1,
            "{path}: the refusal reported xmlrpc.value-bytes exactly once"
        );
    }
}

/// A body the transport cannot deliver: the request declares a length the
/// connection does not satisfy and then closes. `ferroan_http::read_body`
/// answers `HttpError::Transport` for that and `HttpError::Limit` only for a
/// length limit, and the handler answers the 404 the pin's own `StreamReader`
/// throw answers at 1336–1341 — not the 413 a bound answers — and reports no
/// size, because a read that never reached the bound has no observed length to
/// report. This is the arm the found note records as a defect that was fixed:
/// collapsing the two error kinds into the 413 charged `xmlrpc.body-bytes` for
/// a broken connection, and no test could see it. The status is what tells the
/// two arms apart — `refused` answers 413 and `not_found` answers 404 — so the
/// test drives the arm over a raw socket and asserts the status and the empty
/// body. `xmlrpc.body-bytes` is not asserted for it either: that counter is
/// process-global and another test in this binary reports it, so a delta of
/// zero would be a race rather than a measurement, and the status already
/// separates the two arms.
#[tokio::test]
async fn a_body_the_transport_cannot_deliver_is_a_404_and_charges_no_bound() {
    let (base, _server) = serve(true).await;
    let address = base
        .strip_prefix("http://")
        .expect("the base is a host and port");
    let declared = 4096usize;
    let mut stream = TcpStream::connect(address).await.expect("connect");
    let head = format!(
        "POST {CURRENCY_PATH} HTTP/1.1\r\nHost: {address}\r\nContent-Type: text/xml\r\n\
         Content-Length: {declared}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).await.expect("the head");
    // Fewer bytes than the declaration, then the write side closes.
    stream
        .write_all(b"<methodCall><methodName>getCurrencyQuot")
        .await
        .expect("the short body");
    stream.shutdown().await.expect("close");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("the reply");
    let text = String::from_utf8_lossy(&raw);
    let status = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .expect("a status line");
    assert_eq!(status, "404", "the reply was {text:?}");
    let split = text.find("\r\n\r\n").expect("a header end");
    let body = &text[split + 4..];
    assert!(body.is_empty(), "a refusal carries no body: {body:?}");
}

/// A gzip body is inflated under the same bound and answers the same bytes the
/// plain one does (1295–1299), and a header value the exact comparison at 1295
/// refuses leaves the body plain, as it does for the pin. The money oracle
/// `Require`s the pin's two lines for the branch; it cannot drive
/// `HandleXmlRpcRequests` itself, so the pin's side of the branch is the
/// source and the variants are measured here.
#[tokio::test]
async fn a_gzip_body_answers_the_same_bytes() {
    let (base, _server) = serve(true).await;
    let http = client();
    let case = cases()
        .into_iter()
        .find(|entry| entry.name == "quote-int")
        .expect("the fixture records the quote");
    let request = unescape(&case.value("request").expect("the request"));
    let expected = unescape(&case.value("xml").expect("the xml"));
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(request.as_bytes()).expect("write");
    let compressed = encoder.finish().expect("finish");
    for header in ["content-encoding", "x-content-encoding"] {
        let response = http
            .post(format!("{base}{CURRENCY_PATH}"))
            .header(header, "gzip")
            .body(compressed.clone())
            .send()
            .await
            .expect("the post");
        assert_eq!(response.status(), StatusCode::OK, "{header}");
        let bytes = response.bytes().await.expect("the body");
        assert_eq!(
            std::str::from_utf8(&bytes).expect("utf-8"),
            expected,
            "{header}"
        );
    }
    // A body that is not gzip answers the 404 a body that does not deserialize
    // answers, as the pin's own read inside the deserialization's `try` does.
    let response = http
        .post(format!("{base}{CURRENCY_PATH}"))
        .header("content-encoding", "gzip")
        .body(b"not gzip at all".to_vec())
        .send()
        .await
        .expect("the post");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    // The comparison is exact, as the pin's `==` at 1295 is: a header value
    // that is not `gzip` — another case, a token list, `identity` — is not
    // asked for, the compressed body stays plain, and a body that is not a
    // document answers the 404 above. The pin answers the same 404 through the
    // same route: its deserializer throws on the compressed bytes it reads
    // without a `GZipStream` in front of them.
    for value in ["GZIP", "gzip, deflate", "identity"] {
        let response = http
            .post(format!("{base}{CURRENCY_PATH}"))
            .header("content-encoding", value)
            .body(compressed.clone())
            .send()
            .await
            .expect("the post");
        assert_eq!(
            response.status(),
            StatusCode::NOT_FOUND,
            "{value}: the exact comparison refuses it, as 1295 does"
        );
    }
}

/// A departure pin, not a parity claim, and the header half of the two
/// deferrals [D219](../../../docs/DECISIONS.md) records. A client that posts
/// `Content-Encoding` twice reaches the pin's own parser as two `AddHeader`
/// events — `OSHttpServer/HttpRequestParser.cs`'s `OnHeader` fires once per
/// header line (166, invoked at 406) and `HttpClientContext.cs` 182 forwards
/// each — and `OSHttpServer/HttpRequest.cs`'s `AddHeader` does
/// `m_headers.Add(name, value)` in its default branch (404–405), `content-encoding`
/// having no case of its own among the nine `case` labels at 314–381, the two
/// after them commented out at 392–403. A `NameValueCollection`
/// holding both values joins them in its indexer — measured on .NET 10.0.15 at
/// `gzip,gzip`, the bytes `67 7a 69 70 2c 67 7a 69 70` — so 1295's
/// `== "gzip"` does not match, no `GZipStream` is constructed, and the
/// compressed body reaches the deserializer as XML, throws inside the `try` at
/// 1313–1327 and answers 404 at 1336–1341. `is_gzip` in `currency.rs` reads the
/// first value of each of the two headers the pin reads and matches `gzip`
/// exactly, so the same post inflates and answers. The four cases below are what
/// tells "the first value" apart from every other rule that would also answer
/// here: two `gzip` values inflate, a first value that is not `gzip` does not,
/// and a single already-joined line does not — so a rule that read every value,
/// joined them, or matched any of them turns one of these red.
#[tokio::test]
async fn a_doubled_content_encoding_inflates_where_the_pins_comparison_refuses() {
    let (base, _server) = serve(true).await;
    let http = client();
    let case = cases()
        .into_iter()
        .find(|entry| entry.name == "quote-int")
        .expect("the fixture records the quote");
    let request = unescape(&case.value("request").expect("the request"));
    let expected = unescape(&case.value("xml").expect("the xml"));
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(request.as_bytes()).expect("write");
    let compressed = encoder.finish().expect("finish");
    for (what, values, status) in [
        ("two gzip values", vec!["gzip", "gzip"], StatusCode::OK),
        (
            "gzip then identity",
            vec!["gzip", "identity"],
            StatusCode::OK,
        ),
        (
            "identity then gzip",
            vec!["identity", "gzip"],
            StatusCode::NOT_FOUND,
        ),
        ("one joined line", vec!["gzip, gzip"], StatusCode::NOT_FOUND),
    ] {
        let mut headers = reqwest::header::HeaderMap::new();
        for value in &values {
            headers.append("content-encoding", value.parse().expect("a header value"));
        }
        let response = http
            .post(format!("{base}{CURRENCY_PATH}"))
            .headers(headers)
            .body(compressed.clone())
            .send()
            .await
            .expect("the post");
        assert_eq!(
            response.status(),
            status,
            "{what}: Ferroan reads the first value, and the pin's joined one does not match 1295"
        );
        let bytes = response.bytes().await.expect("the body");
        if status == StatusCode::OK {
            assert_eq!(
                std::str::from_utf8(&bytes).expect("utf-8"),
                expected,
                "{what}"
            );
        } else {
            assert!(bytes.is_empty(), "{what} answered {} bytes", bytes.len());
        }
    }
}

/// A departure pin, not a parity claim, and the routing half of the two
/// deferrals [D218](../../../docs/DECISIONS.md) records. The pin looks a simple
/// handler up by the path with one trailing slash removed:
/// `BaseHttpServer.cs` 704 is `string path = Util.TrimEndSlash(request.UriPath)`
/// and 706 is the `TryGetSimpleStreamHandler` call beside it, and
/// `Util.TrimEndSlash` (`Util.cs` 2818–2825) drops the last `/` when the string
/// is longer than one character. So `/currency.php/` reaches `processPHP` there.
/// Ferroan registers the two paths `AddRegion` names and nothing else
/// (`currency.rs`'s `routes`, over `money.rs` 515–516) and axum 0.8.9 does not
/// normalize a trailing slash, so the same post matches no route: the currency
/// transport is never reached and the router answers 404 with an empty body
/// rather than the dispatch's own 404. No known viewer sends the slash and the
/// two slashed routes are not added; this test turns red when either the exact
/// routes or the absence of the slashed ones changes.
#[tokio::test]
async fn a_trailing_slash_matches_no_route_where_the_pin_trims_it() {
    let (base, _server) = serve(true).await;
    let http = client();
    let case = cases()
        .into_iter()
        .find(|entry| entry.name == "quote-int")
        .expect("the fixture records the quote");
    let request = unescape(&case.value("request").expect("the request"));
    let expected = unescape(&case.value("xml").expect("the xml"));
    // The exact path answers the recorded bytes, so a 404 below is the slash
    // and not the body.
    let response = http
        .post(format!("{base}{CURRENCY_PATH}"))
        .body(request.clone())
        .send()
        .await
        .expect("the post");
    assert_eq!(response.status(), StatusCode::OK, "the registered path");
    assert_eq!(
        std::str::from_utf8(&response.bytes().await.expect("the body")).expect("utf-8"),
        expected
    );
    for path in [format!("{CURRENCY_PATH}/"), format!("{LAND_TOOL_PATH}/")] {
        let response = http
            .post(format!("{base}{path}"))
            .body(request.clone())
            .send()
            .await
            .expect("the post");
        assert_eq!(
            response.status(),
            StatusCode::NOT_FOUND,
            "{path}: 704 trims the slash and 706 reaches the handler, and Ferroan's routes are exact"
        );
        let bytes = response.bytes().await.expect("the body");
        assert!(bytes.is_empty(), "{path} answered {} bytes", bytes.len());
    }
}

/// `AddRegion`'s `if (m_enabled)` guard (132): a region whose `[Economy]`
/// section names another module registers neither path, so a post to one is not
/// a currency reply.
#[tokio::test]
async fn a_module_that_is_not_registered_serves_neither_path() {
    let (base, _server) = serve(false).await;
    let http = client();
    for path in [CURRENCY_PATH, LAND_TOOL_PATH] {
        let response = http
            .post(format!("{base}{path}"))
            .body(
                "<?xml version=\"1.0\"?><methodCall><methodName>getCurrencyQuote</methodName>\
                 </methodCall>",
            )
            .send()
            .await
            .expect("the post");
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
    // The same post to a registered region answers, so the 404 above is the
    // missing route and not a body the handler refused.
    let (registered, _server) = serve(true).await;
    let response = http
        .post(format!("{registered}{CURRENCY_PATH}"))
        .body(
            "<?xml version=\"1.0\"?><methodCall><methodName>getCurrencyQuote</methodName>\
             </methodCall>",
        )
        .send()
        .await
        .expect("the post");
    assert_eq!(response.status(), StatusCode::OK);
}

/// `SimpleStreamHandler` carries no verb, so a GET arrives with an empty body
/// and answers the 404 an empty body answers.
#[tokio::test]
async fn a_get_answers_the_404_of_an_empty_body() {
    let (base, _server) = serve(true).await;
    let http = client();
    for path in [CURRENCY_PATH, LAND_TOOL_PATH] {
        let response = http
            .get(format!("{base}{path}"))
            .send()
            .await
            .expect("the get");
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        assert!(
            response
                .headers()
                .get("access-control-allow-origin")
                .is_none(),
            "{path}: an empty body refuses before the CORS header"
        );
        assert_eq!(
            response
                .headers()
                .get("connection")
                .and_then(|value| value.to_str().ok()),
            Some("close"),
            "{path}: 1339 closes the connection itself"
        );
    }
}

/// `Util.AppendEndSlash` (2808–2815) over the eleven inputs the oracle measured
/// on the pin's own.
#[test]
fn append_end_slash_matches_every_measured_input() {
    let mut checked = 0;
    for line in FIXTURE.lines() {
        let Some(rest) = line.strip_prefix("append_end_slash ") else {
            continue;
        };
        let (input, expected) = rest
            .split_once(" -> ")
            .unwrap_or_else(|| panic!("a measured line needs an arrow: {line}"));
        assert_eq!(
            append_end_slash(&unescape(input)),
            unescape(expected),
            "the input {input:?}"
        );
        checked += 1;
    }
    assert_eq!(checked, 11, "the fixture measured eleven inputs");
}

/// `RegionLoaded`'s nine recorded cases (177–190): what the module published,
/// or nothing, for each combination of the enabled flag, the local economy URL,
/// the grid's economy URL and a key already set.
#[test]
fn the_feature_key_matches_every_recorded_case() {
    let mut checked = 0;
    for case in cases() {
        if !case.name.starts_with("feature-") {
            continue;
        }
        let enabled = case.value("enabled").is_some_and(|value| value == "true");
        // `AddRegion` (141) is what sets `m_localEconomyURL` from the scene's
        // `RegionInfo.ServerURI`. A module whose `AddRegion` never ran holds the
        // field's own null, which the fixture records as `unset`; Ferroan's
        // equivalent is an empty server URI, and `IsNullOrWhiteSpace` (184)
        // refuses both.
        let server_uri = match case.value("local_economy_uri").as_deref() {
            Some("unset") => String::new(),
            Some(value) => unescape(value),
            None => panic!("case {} names no local economy uri", case.name),
        };
        let grid = match case.value("grid_economy_url").as_deref() {
            Some("null") => None,
            Some(value) => Some(unescape(value)),
            None => panic!("case {} names no grid economy url", case.name),
        };
        let preset = case.value("preset").is_some_and(|value| value == "true");
        // The observable outcome is the extras map after the run, which is what
        // the fixture records: the value this module published through
        // `AddOpenSimExtraFeature` (188), or the one another module had already
        // published and the pin's guard (186–187) left alone.
        let mut features = SimulatorFeatures::new();
        if preset {
            features.add_open_sim_extra_feature(CURRENCY_BASE_URI, "http://preset.example/");
        }
        if let Some(value) = currency_base_uri(enabled, grid.as_deref(), &server_uri, &features) {
            features.add_open_sim_extra_feature(CURRENCY_BASE_URI, value.as_str());
        }
        let held = features
            .try_get_open_sim_extra_feature(CURRENCY_BASE_URI)
            .map(ferroan_llsd::Llsd::to_string_value);
        let recorded = case.value("published").expect("a recorded outcome");
        let recorded_count = case.number("extras_count").expect("a recorded count");
        if recorded == "none" {
            assert_eq!(held, None, "case {} leaves the key alone", case.name);
        } else {
            let expected = unescape(&recorded);
            assert_eq!(
                held.as_deref(),
                Some(expected.as_str()),
                "case {} holds {expected}",
                case.name
            );
        }
        // The oracle counts the entries of the map it read back, and the only key
        // any of these nine cases writes is this one.
        assert_eq!(
            recorded_count,
            usize::from(held.is_some()),
            "case {} holds one entry",
            case.name
        );
        checked += 1;
    }
    assert_eq!(checked, 9, "the fixture recorded nine feature cases");
}
