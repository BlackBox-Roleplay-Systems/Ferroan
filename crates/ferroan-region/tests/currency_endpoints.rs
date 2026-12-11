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
use ferroan_region::xmlrpc::BODY_BYTE_CAP;
use ferroan_scene::features::SimulatorFeatures;
use ferroan_scene::money::{
    CURRENCY_BASE_URI, CURRENCY_PATH, LAND_TOOL_PATH, append_end_slash, currency_base_uri,
};
use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;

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

/// The region's currency routes on a loopback listener, as `serve` merges them
/// into the region's own app.
async fn serve(enabled: bool) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("address"));
    let app: Router = currency::routes(enabled);
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    (base, server)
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
    // The fixture records fifteen answered cases; both paths are posted, so a
    // drop in the count is a case the parser stopped reading.
    assert!(
        checked >= 30,
        "the fixture recorded {checked} replies, expected at least 30"
    );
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

/// The three refusals the dispatch answers with a 404 and no body (1336–1349):
/// a document the pin's deserializer refuses, a blank method name, and a body
/// that is not a `methodCall` at all. The first is the oracle's
/// `deserialize-overflow` case, where the pin's `Int32` read threw
/// `OverflowException`; the other two are Ferroan's own, read off 1343–1349.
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
    let blank = "<?xml version=\"1.0\"?><methodCall><methodName>   </methodName></methodCall>";
    for (what, body) in [
        (
            "an integer past Int32",
            unescape(&overflow.value("request").expect("the request")),
        ),
        ("a blank method name", blank.to_owned()),
        (
            "not a methodCall",
            "<html><body>no</body></html>".to_owned(),
        ),
        ("an empty body", String::new()),
        (
            "a member posted twice",
            "<?xml version=\"1.0\"?><methodCall><methodName>getCurrencyQuote</methodName>\
             <params><param><value><struct>\
             <member><name>currencyBuy</name><value><i4>5</i4></value></member>\
             <member><name>currencyBuy</name><value><i4>7</i4></value></member>\
             </struct></value></param></params></methodCall>"
                .to_owned(),
        ),
    ] {
        let response = http
            .post(format!("{base}{CURRENCY_PATH}"))
            .body(body)
            .send()
            .await
            .unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{what}");
        // 1337–1340 and 1345–1348 return before 1395's `AddHeader`, so a
        // refusal carries no CORS header and no content type either.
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
/// [docs/found/Q709.md](../../docs/found/Q709.md) records it.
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

/// A body past the bound is refused and reported. The pin caps no body, so the
/// 413 is Ferroan's; the report is what makes the refusal legible.
#[tokio::test]
async fn an_oversized_body_is_refused_and_reported() {
    let (base, _server) = serve(true).await;
    let http = client();
    let before = limit_hits("xmlrpc.body-bytes");
    let oversized = "x".repeat(BODY_BYTE_CAP + 1);
    let response = http
        .post(format!("{base}{CURRENCY_PATH}"))
        .body(oversized)
        .send()
        .await
        .expect("the post");
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert!(
        limit_hits("xmlrpc.body-bytes") > before,
        "the refusal reported xmlrpc.body-bytes"
    );
    // A body of exactly the bound is read, not refused: the cap is inclusive,
    // as `xmlrpc.rs`'s `bound` is, and what answers is the 404 of a document
    // that is not a `methodCall` rather than the 413 of one too long.
    let at_the_bound = "x".repeat(BODY_BYTE_CAP);
    let response = http
        .post(format!("{base}{LAND_TOOL_PATH}"))
        .body(at_the_bound)
        .send()
        .await
        .expect("the post");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

/// A gzip body is inflated under the same bound and answers the same bytes the
/// plain one does (1295–1299).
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

/// `RegionLoaded`'s nine recorded cases (176–190): what the module published,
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
            features.add_open_sim_extra_feature(CURRENCY_BASE_URI, &value);
        }
        let held = features
            .try_get_open_sim_extra_feature(CURRENCY_BASE_URI)
            .map(str::to_owned);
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
