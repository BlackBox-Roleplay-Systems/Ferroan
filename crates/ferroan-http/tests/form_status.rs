// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Checked form calls fail on the final HTTP status before reading the body.
//! Unchecked calls parse that body. The policy is chosen per call. The text
//! helper answers the reply before the parse, an empty body as the empty
//! string, and a reply that declares no `Content-Length` — a chunked one — as
//! the empty string whatever its body holds, because `WebUtil.cs` 1280 does not
//! read it. A declared length still reads and still meets the bound.

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::{Router, http::StatusCode, routing::any};
use ferroan_http::{
    Field, FieldMap, FormOptions, FormStatusPolicy, HttpError, post_form, post_form_with,
    post_form_with_client, post_form_with_client_text,
};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const XML: &str = "<ServerResponse><result>Success</result></ServerResponse>";

fn checked(timeout: Duration, max_response_bytes: usize) -> FormOptions {
    FormOptions {
        timeout,
        max_response_bytes,
        status: FormStatusPolicy::Checked,
    }
}

async fn serve(app: Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, task)
}

#[tokio::test]
async fn checked_non_success_status_rejects_plausible_xml_without_exposing_private_data() {
    for status in [299, 300, 302, 400, 401, 403, 404, 500, 503] {
        let app = Router::new().route(
            "/",
            any(move || async move { (StatusCode::from_u16(status).unwrap(), XML) }),
        );
        let (url, server) = serve(app).await;
        let url = url.replacen("http://", "http://fixture-user:fixture-password@", 1);
        let result = post_form_with(
            &format!("{url}/?private=fixture-secret"),
            &FieldMap::new(),
            checked(Duration::from_secs(5), 1024),
        )
        .await;
        server.abort();
        if status == 299 {
            assert_eq!(result.unwrap()["result"], Field::Str("Success".into()));
        } else {
            let error = result.unwrap_err();
            assert!(matches!(error, HttpError::Status { status: actual } if actual == status));
            for display in [error.to_string(), format!("{error:?}")] {
                assert!(!display.contains("fixture-"));
                assert!(!display.contains(XML));
            }
        }
    }
}

#[tokio::test]
async fn unchecked_status_still_parses_success_xml() {
    let app = Router::new().route(
        "/",
        any(|| async { (StatusCode::INTERNAL_SERVER_ERROR, XML) }),
    );
    let (url, server) = serve(app).await;
    let parsed = post_form(&url, &FieldMap::new()).await.unwrap();
    server.abort();
    assert_eq!(parsed["result"], Field::Str("Success".into()));
}

#[tokio::test]
async fn supplied_client_preserves_redirect_policy() {
    let app = Router::new()
        .route(
            "/",
            any(|| async { (StatusCode::FOUND, [("location", "/success")], XML) }),
        )
        .route("/success", any(|| async { XML }));
    let (url, server) = serve(app).await;
    let no_redirects = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    assert!(matches!(
        post_form_with_client(
            &no_redirects,
            &url,
            &FieldMap::new(),
            checked(Duration::from_secs(5), 1024)
        )
        .await,
        Err(HttpError::Status { status: 302 })
    ));
    assert_eq!(
        post_form(&url, &FieldMap::new()).await.unwrap()["result"],
        Field::Str("Success".into())
    );
    server.abort();
}

// Send a response prefix then hold the connection open. Rejection of a failed
// status happens before the absent remainder arrives.
async fn held_response(prefix: Vec<u8>) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            assert!(request.len() < 4096);
            request.push(socket.read_u8().await.unwrap());
        }
        socket.write_all(&prefix).await.unwrap();
        std::future::pending::<()>().await;
    });
    (url, task)
}

#[tokio::test]
async fn failed_status_wins_over_an_unread_stalled_oversized_body() {
    let (url, server) = held_response(
        b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 999999999\r\n\r\n".to_vec(),
    )
    .await;
    let client = reqwest::Client::new();
    let fields = FieldMap::new();
    let result = post_form_with_client(&client, &url, &fields, checked(Duration::from_secs(2), 1));
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(1), result)
            .await
            .unwrap(),
        Err(HttpError::Status { status: 500 })
    ));
    server.abort();
}

// Send a complete response and close, so the bound engages on bytes that
// arrive rather than on a stream that never does.
async fn served_response(prefix: Vec<u8>, body: Vec<u8>) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            assert!(request.len() < 4096);
            request.push(socket.read_u8().await.unwrap());
        }
        socket.write_all(&prefix).await.unwrap();
        socket.write_all(&body).await.unwrap();
        socket.shutdown().await.unwrap();
    });
    (url, task)
}

/// A reply the pin does not read is not read here either, however long the body
/// would have been.
///
/// `WebUtil.cs` 1280 reads a form reply's body only inside
/// `ContentLength is long contentLength && contentLength != 0`, so a chunked 200
/// — which declares no `Content-Length` — leaves `respstring` at its
/// `string.Empty` initialisation and 1312 returns it. The bound never engages,
/// because no byte of the body is copied, and that is the whole of the
/// difference the caller can observe: the same XML served with a declared length
/// comes back as its text and the same XML served chunked comes back as nothing,
/// which for `PresenceServicesConnector.GetAgents` (`PresenceServicesConnector.cs`
/// 322-326) is its `null` and therefore no notification at all.
#[tokio::test]
async fn a_chunked_success_body_is_not_read() {
    let (url, server) = held_response(
        format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{XML}\r\n",
            XML.len()
        )
        .into_bytes(),
    )
    .await;
    let client = reqwest::Client::new();
    let fields = FieldMap::new();
    // The bound is sixteen and `XML` is longer than that, so a reply that read
    // the body would be refused instead of answered and this could not pass on
    // the behaviour the rule replaces.
    let result =
        post_form_with_client_text(&client, &url, &fields, checked(Duration::from_secs(5), 16))
            .await;
    server.abort();
    assert_eq!(
        result.unwrap(),
        "",
        "WebUtil.cs 1280 reads a chunked reply's body as nothing"
    );
}

/// A declared, nonzero `Content-Length` still reads the body and still meets the
/// bound. The rule above is about the framing and not a way past the limit.
#[tokio::test]
async fn a_declared_body_past_the_bound_is_refused() {
    let body = vec![b'A'; 64];
    let (url, server) = served_response(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes(),
        body,
    )
    .await;
    let client = reqwest::Client::new();
    let result = post_form_with_client(
        &client,
        &url,
        &FieldMap::new(),
        checked(Duration::from_secs(5), 16),
    )
    .await;
    server.abort();
    assert!(
        matches!(result, Err(HttpError::Limit { limit: 16, .. })),
        "a declared body past the bound: {result:?}"
    );
}

#[tokio::test]
async fn the_text_helper_answers_the_reply_before_the_parse() {
    // A 200 whose body is empty: `SynchronousRestFormsRequester` leaves
    // `respstring` empty when `ContentLength` is absent or zero
    // (`WebUtil.cs` 1280-1286) and returns it (1312), and the pin's groups
    // connector checks that length before parsing
    // (`GroupsServiceRemoteConnector.cs` 720-721). The text helper answers
    // that empty string, and a non-empty body comes back as its text rather
    // than as a parsed map.
    let empty = Router::new().route("/", any(|| async { (StatusCode::OK, "") }));
    let (empty_url, empty_server) = serve(empty).await;
    let document = Router::new().route("/", any(|| async { (StatusCode::OK, XML) }));
    let (document_url, document_server) = serve(document).await;
    let client = reqwest::Client::new();
    let fields = FieldMap::new();
    let text = post_form_with_client_text(
        &client,
        &empty_url,
        &fields,
        checked(Duration::from_secs(5), 1024),
    )
    .await
    .unwrap();
    assert_eq!(text, "");
    let text = post_form_with_client_text(
        &client,
        &document_url,
        &fields,
        checked(Duration::from_secs(5), 1024),
    )
    .await
    .unwrap();
    assert_eq!(text, XML);
    empty_server.abort();
    document_server.abort();
}

#[tokio::test]
async fn per_request_deadline_covers_a_stalled_success_body() {
    let (url, server) =
        held_response(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n".to_vec()).await;
    let client = reqwest::Client::new();
    let fields = FieldMap::new();
    let result = post_form_with_client(
        &client,
        &url,
        &fields,
        checked(Duration::from_millis(50), 100),
    );
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(2), result)
            .await
            .unwrap(),
        Err(HttpError::Transport(_))
    ));
    server.abort();
}
