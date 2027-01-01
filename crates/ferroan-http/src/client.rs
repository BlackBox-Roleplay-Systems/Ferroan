// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! reqwest calls that post a Robust form, an LLSD XML body or an XML-RPC
//! `methodCall` and read the reply.
//!
//! Form status follows `Source/OpenSim.Framework/WebUtil.cs`
//! `SynchronousRestFormsRequester`. At Pin5 both `MakeRequest` and
//! `MakePostRequest` call `EnsureSuccessStatusCode` (TB10, #438).
//! [`FormStatusPolicy::Unchecked`] still parses any status for a caller that
//! asks for it. [`post_form`] stays on that parser. This file does not copy
//! that C#.

use ferroan_llsd::{Llsd, from_xml, to_xml};
use reqwest::header::CONTENT_TYPE;
use std::time::Duration;

use ferroan_diag::{self, HTTP_RESPONSE_BODY, Kind};

use crate::MAX_XML_CHARS;
use crate::error::{HttpError, scrub};
use crate::query::build_query_string;
use crate::value::FieldMap;
use crate::xml::parse_xml_response;

fn client() -> Result<reqwest::Client, HttpError> {
    // Leave `tcp_nodelay` at reqwest's default `true`. That matches
    // `OutboundUrlFilter` setting `NoDelay = true` before connect.
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| HttpError::Transport(scrub(&error.to_string())))
}

/// Which C# form helper a call follows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormStatusPolicy {
    /// `MakeRequest`: a final non-2xx status is [`HttpError::Status`] and the
    /// body is not read.
    Checked,
    /// Parse the body whatever the HTTP status is. Pin5's `MakePostRequest`
    /// no longer does this; a caller passes it explicitly.
    Unchecked,
}

/// Per-request bounds and the C# helper's status policy.
#[derive(Clone, Copy, Debug)]
pub struct FormOptions {
    /// Total request and response-body deadline. Overrides the client default.
    pub timeout: Duration,
    /// Maximum response bytes. The XML character limit remains an upper bound.
    pub max_response_bytes: usize,
    /// `MakeRequest` or `MakePostRequest`.
    pub status: FormStatusPolicy,
}

impl Default for FormOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            max_response_bytes: MAX_XML_CHARS,
            status: FormStatusPolicy::Unchecked,
        }
    }
}

impl FormOptions {
    /// Presence and GridUser connectors: `MakeRequest`.
    pub fn checked(timeout: Duration, max_response_bytes: usize) -> Self {
        Self {
            timeout,
            max_response_bytes,
            status: FormStatusPolicy::Checked,
        }
    }

    /// Parse a non-2xx body. Grid register and deregister use [`Self::checked`].
    pub fn unchecked(timeout: Duration, max_response_bytes: usize) -> Self {
        Self {
            timeout,
            max_response_bytes,
            status: FormStatusPolicy::Unchecked,
        }
    }
}

/// POST `application/x-www-form-urlencoded` and parse the `text/xml` reply.
///
/// The default parser still accepts a non-2xx body. Callers that follow the
/// pin's `MakeRequest` or `MakePostRequest` pass [`FormOptions::checked`].
pub async fn post_form(url: &str, fields: &FieldMap) -> Result<FieldMap, HttpError> {
    post_form_with(url, fields, FormOptions::default()).await
}

/// [`post_form`] with an explicit helper policy and bounds.
pub async fn post_form_with(
    url: &str,
    fields: &FieldMap,
    options: FormOptions,
) -> Result<FieldMap, HttpError> {
    post_form_with_client(&client()?, url, fields, options).await
}

/// [`post_form_with`] without the parse: the reply text.
///
/// `SynchronousRestFormsRequester.MakeRequest` answers the text
/// (`WebUtil.cs` 1227-1313), and a connector that reads the body before
/// parsing it needs that split — `PresenceServicesConnector.GetAgents`
/// (`PresenceServicesConnector.cs` 322-326) and
/// `GroupsServiceRemoteConnector` (720-721) both check the length first, where
/// an empty body is their `null` and never reaches `ParseXmlResponse`.
pub async fn post_form_text(
    url: &str,
    fields: &FieldMap,
    options: FormOptions,
) -> Result<String, HttpError> {
    post_form_with_client_text(&client()?, url, fields, options).await
}

/// A form call on a caller-supplied client. The client's redirect policy is
/// kept. A checked call fails on the final non-2xx status before the body is
/// read. Errors omit request URLs and response bodies.
pub async fn post_form_with_client(
    client: &reqwest::Client,
    url: &str,
    fields: &FieldMap,
    options: FormOptions,
) -> Result<FieldMap, HttpError> {
    let text = post_form_with_client_text(client, url, fields, options).await?;
    parse_xml_response(&text)
}

/// A form call that answers the reply text before the parse: what
/// `SynchronousRestFormsRequester.MakeRequest` returns at Pin10 — the
/// overload at `WebUtil.cs` 1227-1313, which a four-argument call reaches
/// through 1316-1319. A 200 whose `ContentLength` is absent or zero leaves it
/// empty (1280-1286, 1312), and a caller that follows the pin's connector
/// checks that length before parsing (`GroupsServiceRemoteConnector.cs`
/// 720-721), so a zero-length body is the connector's null and never reaches
/// `ParseXmlResponse`. The status policy, the bounds and the utf-8 refusal are
/// [`post_form_with_client`]'s.
///
/// The rule at 1280 is about the framing and not only the length, and it is
/// followed here: the body is read only when the reply declares a `Content-Length`
/// that is a number and is not zero. A chunked reply declares none, so
/// `respstring` keeps its `string.Empty` initialisation and 1312 returns it
/// however long the body would have been — a distinction a caller can observe,
/// because `PresenceServicesConnector.GetAgents` (`PresenceServicesConnector.cs`
/// 322-326) answers its `null` on exactly that empty text and the presence
/// module's two lists then both stay empty and nothing is sent. Every
/// `SynchronousRestFormsRequester` helper carries the same rule (1280, 1369,
/// 1519 and 1613), so it belongs in the one place all of them come through.
///
/// A reply the rule skips is not read, and not read is not buffered: nothing of
/// its body is copied, so `max_response_bytes` never engages and no bound is
/// needed for it. The connection is not returned to the pool, which is what the
/// pin's disposed `responseMessage` does as well.
pub async fn post_form_with_client_text(
    client: &reqwest::Client,
    url: &str,
    fields: &FieldMap,
    options: FormOptions,
) -> Result<String, HttpError> {
    let body = build_query_string(fields)?;
    let response = client
        .post(url)
        .timeout(options.timeout)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(form_transport)?;
    if options.status == FormStatusPolicy::Checked && !response.status().is_success() {
        return Err(HttpError::Status {
            status: response.status().as_u16(),
        });
    }
    // 1280: `responseMessage.Content.Headers.ContentLength is long contentLength`
    // is false when the header is absent, which is a chunked reply, and
    // `contentLength != 0` drops the declared-empty reply. reqwest reads the same
    // header the same way, so `None` here is the pin's null.
    let Some(declared) = response.content_length() else {
        return Ok(String::new());
    };
    if declared == 0 {
        return Ok(String::new());
    }
    let bytes = bounded_response_bytes(
        response,
        options.max_response_bytes.min(MAX_XML_CHARS),
        form_transport,
    )
    .await?;
    String::from_utf8(bytes).map_err(|_| HttpError::Xml("reply is not utf-8"))
}

/// POST informal LLSD XML and parse an informal LLSD XML reply.
pub async fn post_llsd_xml(url: &str, value: &Llsd) -> Result<Llsd, HttpError> {
    let response = client()?
        .post(url)
        .header(CONTENT_TYPE, "application/llsd+xml")
        .header(reqwest::header::ACCEPT, "application/llsd+xml")
        .body(to_xml(value))
        .send()
        .await
        .map_err(|error| HttpError::Transport(scrub(&error.to_string())))?;
    let bytes = response_bytes(response).await?;
    Ok(from_xml(&bytes)?)
}

/// POST one encoded XML-RPC `methodCall` body and answer the reply bytes.
///
/// The grid send is the one caller: `MessageTransferModule.doIMSending` (610-647
/// at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) builds an
/// `XmlRpcRequest` and hands it to `Send(reginfo.ServerURI,
/// WebUtil.GetNewGlobalHttpClient(10000))`, so the deadline is the ten seconds
/// the caller puts in [`FormOptions::timeout`] and not this client's thirty.
/// The status policy is honoured as everywhere else here, and a caller that
/// follows `doIMSending` passes [`FormOptions::unchecked`]: the pin never tests
/// the status, it casts the reply's value to a hashtable inside its `try`, so a
/// non-2xx body reaches the cast and the cast's failure is its `false`.
///
/// The reply is **not** parsed. `doIMSending` reads one member of one hashtable
/// and every other outcome is the same `false`, so the caller takes the bytes
/// and [`crate::xmlrpc::parse_response`] decides. The readout for a reply past
/// `options.max_response_bytes` is this crate's own `http.response-bytes`, the
/// same id [`post_form_with_client_text`] reports under.
pub async fn post_xmlrpc(
    url: &str,
    body: &[u8],
    options: FormOptions,
) -> Result<Vec<u8>, HttpError> {
    let response = client()?
        .post(url)
        .timeout(options.timeout)
        .header(CONTENT_TYPE, "text/xml")
        .header(reqwest::header::ACCEPT, "text/xml")
        .body(body.to_vec())
        .send()
        .await
        .map_err(form_transport)?;
    if options.status == FormStatusPolicy::Checked && !response.status().is_success() {
        return Err(HttpError::Status {
            status: response.status().as_u16(),
        });
    }
    bounded_response_bytes(
        response,
        options.max_response_bytes.min(MAX_XML_CHARS),
        form_transport,
    )
    .await
}

async fn response_bytes(response: reqwest::Response) -> Result<Vec<u8>, HttpError> {
    bounded_response_bytes(response, MAX_XML_CHARS, |error| {
        HttpError::Transport(scrub(&error.to_string()))
    })
    .await
}

fn form_transport(error: reqwest::Error) -> HttpError {
    HttpError::Transport(scrub(&error.without_url().to_string()))
}

async fn bounded_response_bytes(
    response: reqwest::Response,
    limit: usize,
    transport: impl Fn(reqwest::Error) -> HttpError,
) -> Result<Vec<u8>, HttpError> {
    let mut buf = Vec::new();
    let mut response = response;
    loop {
        let chunk = response.chunk().await.map_err(&transport)?;
        let Some(chunk) = chunk else {
            break;
        };
        let next = buf.len().saturating_add(chunk.len());
        if next > limit {
            ferroan_diag::refuse(
                HTTP_RESPONSE_BODY,
                Kind::Hard,
                limit as u64,
                next as u64,
                "reply",
            );
            return Err(HttpError::Limit {
                what: "reply",
                limit,
                got: next,
            });
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}
