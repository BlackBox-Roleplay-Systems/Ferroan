// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Services.Connectors/InstantMessage/InstantMessageServiceConnector.cs (48-114)
//   Source/OpenSim.Services.LLLoginService/LLLoginService.cs (1234-1276)
//   Source/OpenSim.Framework/Constants.cs (88-89)
//   Source/OpenSim.Framework/WebUtil.cs (283-302, the 10 s Timeout at 297 and
//     the 250 MiB MaxResponseContentBufferSize at 298; read, not copied)
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/
//     MessageTransferModule.cs (441-448, the reply's shape; read, not copied)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The god-kill sender: the `grid_instant_message` XML-RPC client the login
//! service calls when the grid user record says the agent is online and the
//! presence service has no session for them.
//!
//! `InstantMessageServiceConnector.SendInstantMessage` (48–77) builds the
//! struct `ConvertGridInstantMessageToXMLRPC` (84–114) writes, adds
//! `region_handle = 0` (51), posts a `grid_instant_message` request to the
//! region's `ServerURI` verbatim (57) on `WebUtil.GetNewGlobalHttpClient(10000)`
//! (56), casts the reply's value to a `Hashtable` (59) and answers whether
//! `success` is the string `"TRUE"` (61–64). A reply with no `success` key is
//! logged at debug and answers false (67–68); a throwing send is logged at
//! error and answers false (71–76).
//!
//! `LLLoginService.SendAgentGodKillToRegion` (1242–1276) builds the message
//! and **discards that bool** (1270), then logs the agent out and answers
//! true. So no reply, status, timeout or refusal changes the login: the
//! caller's own branch answers `AlreadyLoggedInProblem` either way
//! (519–520). What the sender answers here is therefore a readout, not a
//! decision, and [`Outcome`] names what happened for the log.
//!
//! Two things are Ferroan's own and join [D249](../../../docs/DECISIONS.md):
//!
//! - the reply is bounded at [`GOD_KILL_REPLY_BYTE_CAP`], 64 KiB, reported
//!   under `login.god-kill-reply-bytes`. The pin parses it at any size within
//!   its client's `MaxResponseContentBufferSize` of 250 MiB (`WebUtil.cs`
//!   298) and then ignores it, so the bound refuses nothing the login
//!   depends on.
//! - the request carries the pin's own fixed timeout, 10 s
//!   (`WebUtil.GetNewGlobalHttpClient(10000)` at 56, whose `Timeout` is
//!   `TimeSpan.FromMilliseconds(timeout)` at `WebUtil.cs` 297). On timeout,
//!   error or refusal the client stops waiting with nothing left running:
//!   the deadline is per request and it covers the body read and not only the
//!   headers — reqwest's `RequestBuilder::timeout` is documented as applying
//!   "from when the request starts connecting until the response body has
//!   finished", and the response body is wrapped so every frame races the same
//!   elapsed-time sleep (`TotalTimeoutBody` in `async_impl/body.rs`) — so a
//!   region that answers headers and then holds the connection open ends at
//!   the deadline with no task and no buffer behind it.
//!   [`GOD_KILL_REPLY_BYTE_CAP`] is the separate bound on what it sent by
//!   then, and it is what refuses a reply the pin's receiver would drop.
//!
//! The member order the request writes is ordinal. The pin's is a live
//! `Hashtable`'s enumeration order, which .NET randomizes per process, so no
//! recording can fix it and the wire tests fold it; `region_id` is assigned
//! twice in the pin's initializer (101 and 104) and appears once here, as it
//! does there.
//!
//! [`crates/ferroan-region/src/instant_message.rs`] holds the same field
//! spelling for the region's own outbound instant messages and the inbound
//! decision for the trusted-caller dialog 250 this message reaches. The two
//! do not share code: `ferroan-region` depends on `ferroan-services`, so the
//! login service cannot name it, and the region's takes a
//! `GridInstantMessage` the login service has no use for. The inbound side is
//! what makes this sender observable — a Ferroan region answers dialog 250
//! only from a trusted caller (`instant_message.rs` 658–675), which is the
//! grid service's own address.

use std::time::Duration;

use ferroan_diag::{self, Kind};
use ferroan_llsd::xml;
use uuid::Uuid;

/// `WebUtil.GetNewGlobalHttpClient(10000)` at `InstantMessageServiceConnector.cs`
/// 56: the pin's own fixed request timeout for the god-kill send.
pub const GOD_KILL_TIMEOUT: Duration = Duration::from_secs(10);

/// `docs/LIMITS.md`'s `login.god-kill-reply-bytes`: 64 KiB.
pub const GOD_KILL_REPLY_BYTE_CAP: usize = 64 * 1024;

/// `Constants.servicesAgentIDString` (`Constants.cs` 88), the sender of the
/// god-kill (`LLLoginService.cs` 1257), as the pin spells it.
pub const SERVICES_GOD_AGENT_ID: &str = "6571e388-6218-4574-87db-f9379718315e";

/// The same identifier as a UUID.
///
/// A constant rather than a parse: the workspace denies `unwrap` and `expect`
/// outside tests, and a silent nil fallback would send the god-kill from the
/// wrong principal. `the_god_agent_id_is_the_pins_literal` ties the two
/// together, so the pair cannot drift.
pub fn services_god_agent_id() -> Uuid {
    Uuid::from_u128(0x6571e388_6218_4574_87db_f9379718315e)
}

/// `dialog = 250, // God kick` (`LLLoginService.cs` 1262).
pub const GOD_KILL_DIALOG: u8 = 250;

/// `message = string.Format("New login detected")` (`LLLoginService.cs` 1261).
pub const GOD_KILL_MESSAGE: &str = "New login detected";

/// `fromAgentName = "GRID"` (`LLLoginService.cs` 1260).
pub const GOD_KILL_FROM_NAME: &str = "GRID";

/// The method the request names (`InstantMessageServiceConnector.cs` 53).
pub const METHOD: &str = "grid_instant_message";

/// What the send answered. Every variant leaves the login where the pin's
/// leaves it, because the pin discards the bool at 1270.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The region answered `success` as the string `"TRUE"` (61–64).
    Delivered,
    /// The region answered, and `success` was anything else (63).
    Refused,
    /// The region answered a struct with no `success` key (65–69).
    NoAnswer,
    /// The region's reply was past [`GOD_KILL_REPLY_BYTE_CAP`], reported
    /// under `login.god-kill-reply-bytes` [D249].
    ReplyPastBound,
    /// The send timed out at [`GOD_KILL_TIMEOUT`], or the transport or the
    /// reply failed; the text is the scrubbed reason (71–76).
    Failed(String),
}

impl Outcome {
    /// The pin's `SendInstantMessage` bool: true only for `Delivered`.
    pub fn delivered(&self) -> bool {
        matches!(self, Self::Delivered)
    }
}

/// The struct `ConvertGridInstantMessageToXMLRPC` (84–114) writes for the
/// god-kill, plus the `region_handle = 0` the connector adds at 51.
///
/// Every member carries the XML-RPC tag the pin's serializer writes for it,
/// which it chooses from the CLR type of the value the `Hashtable` holds:
/// sixteen are `.ToString()` texts and the connector's own `region_handle` is
/// an `int` (`InstantMessageServiceConnector.cs` 51, assigned after the
/// converter returned), so it is an `<i4>` and not a `<string>`. The tags are
/// read from `fixtures/login/flow/god-kill-request.xml`, the body the pin put
/// on the wire for a live session, captured from a loopback listener by
/// `cargo xtask login flow generate`.
///
/// `timestamp` is `(uint)Util.UnixTimeSinceEpoch()` (1259) and the caller
/// supplies it, so a recording can fix the one member that reads the clock.
/// `scope` is the message's `RegionID` (1267), which the pin spells with
/// `scopeID.Guid` — the login's scope, not the region's id.
pub fn god_kill_fields(
    agent: Uuid,
    scope: Uuid,
    timestamp: u32,
    message_key: &str,
) -> Vec<(String, String, &'static str)> {
    let god = services_god_agent_id();
    let mut fields = vec![
        ("from_agent_id".to_string(), god.to_string(), "string"),
        // "Kept for compatibility" (InstantMessageServiceConnector.cs 89).
        (
            "from_agent_session".to_string(),
            Uuid::nil().to_string(),
            "string",
        ),
        ("to_agent_id".to_string(), agent.to_string(), "string"),
        (
            "im_session_id".to_string(),
            Uuid::nil().to_string(),
            "string",
        ),
        ("timestamp".to_string(), timestamp.to_string(), "string"),
        (
            "from_agent_name".to_string(),
            GOD_KILL_FROM_NAME.to_string(),
            "string",
        ),
        (
            "message".to_string(),
            GOD_KILL_MESSAGE.to_string(),
            "string",
        ),
        ("from_group".to_string(), "FALSE".to_string(), "string"),
        ("parent_estate_id".to_string(), 0_u32.to_string(), "string"),
        ("position_x".to_string(), "0".to_string(), "string"),
        ("position_y".to_string(), "0".to_string(), "string"),
        ("position_z".to_string(), "0".to_string(), "string"),
        ("region_id".to_string(), scope.to_string(), "string"),
        ("binary_bucket".to_string(), base64_one(0), "string"),
        ("dialog".to_string(), base64_one(GOD_KILL_DIALOG), "string"),
        ("offline".to_string(), base64_one(0), "string"),
        // The one member the connector adds, and the one the serializer writes
        // as an integer: `xmlrpcdata["region_handle"] = 0;` (51).
        ("region_handle".to_string(), "0".to_string(), "i4"),
    ];
    // 110–111: the key is sent only when it is not empty.
    if !message_key.is_empty() {
        fields.push(("message_key".to_string(), message_key.to_string(), "string"));
    }
    fields.sort_by(|left, right| left.0.cmp(&right.0));
    fields
}

/// The `methodCall` body for one god-kill, in the ordinal member order the
/// wire tests fold to.
///
/// There is no line break between the declaration and the root element: the
/// body the pin posted is `fixtures/login/flow/god-kill-request.xml` with
/// that file's own rendering newlines removed, and its length is the
/// recording's `bytes` — 1723 for the keyed case. A break there parses and
/// is still two bytes the region never received.
pub fn god_kill_body(agent: Uuid, scope: Uuid, timestamp: u32, message_key: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall><methodName>");
    out.extend_from_slice(METHOD.as_bytes());
    out.extend_from_slice(b"</methodName><params><param><value><struct>");
    for (name, value, tag) in god_kill_fields(agent, scope, timestamp, message_key) {
        out.extend_from_slice(b"<member><name>");
        out.extend_from_slice(escape(&name).as_bytes());
        out.extend_from_slice(b"</name><value><");
        out.extend_from_slice(tag.as_bytes());
        out.extend_from_slice(b">");
        out.extend_from_slice(escape(&value).as_bytes());
        out.extend_from_slice(b"</");
        out.extend_from_slice(tag.as_bytes());
        out.extend_from_slice(b"></value></member>");
    }
    out.extend_from_slice(b"</struct></value></param></params></methodCall>");
    out
}

/// The transport [`send`] goes through.
///
/// The service holds this rather than a `reqwest::Client` so that a test can
/// record the POST the admission makes instead of making it: the row's
/// god-kill is one of the behaviours the admission is checked on, and the
/// region's `ServerURI` comes from a database row, so the send cannot be
/// pointed at anything real from a unit test. [`send`] stays the only
/// implementation and the blanket impl below is the only other.
pub trait GodKillSender: Send + Sync {
    /// One POST of `body` to `url`, answering an [`Outcome`].
    fn send<'a>(&'a self, url: &'a str, body: &'a [u8])
    -> super::service::LoginFuture<'a, Outcome>;
}

impl GodKillSender for reqwest::Client {
    fn send<'a>(
        &'a self,
        url: &'a str,
        body: &'a [u8],
    ) -> super::service::LoginFuture<'a, Outcome> {
        Box::pin(send(self, url, body))
    }
}

/// One POST of the god-kill to a region's `ServerURI`, bounded and timed.
///
/// The URL is the region's own `ServerURI` verbatim: the connector posts to
/// it as written (57) and trims no trailing slash, and the grid store's
/// `serverURI` already carries one.
pub async fn send(http: &reqwest::Client, url: &str, body: &[u8]) -> Outcome {
    let response = match http
        .post(url)
        .timeout(GOD_KILL_TIMEOUT)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body.to_vec())
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => return failed(&error.without_url().to_string()),
    };
    let mut buf = Vec::new();
    let mut response = response;
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(error) => return failed(&error.without_url().to_string()),
        };
        let next = buf.len().saturating_add(chunk.len());
        if next > GOD_KILL_REPLY_BYTE_CAP {
            ferroan_diag::refuse(
                ferroan_diag::LOGIN_GOD_KILL_REPLY_BYTES,
                Kind::Hard,
                GOD_KILL_REPLY_BYTE_CAP as u64,
                next as u64,
                "god-kill",
            );
            return Outcome::ReplyPastBound;
        }
        buf.extend_from_slice(&chunk);
    }
    read_reply(&buf)
}

/// The reply's `success` member (61–69): the string `"TRUE"` and nothing
/// else delivers. A document that is not a `methodResponse`, a fault, a value
/// that is not a string and a struct with no `success` key all answer
/// [`Outcome::NoAnswer`] or [`Outcome::Refused`], which the pin's own cast and
/// `ContainsKey` reach through an exception the connector catches (71–76) or
/// through the missing-key branch (65–69); the login cannot tell them apart
/// because it discards the answer.
fn read_reply(bytes: &[u8]) -> Outcome {
    let root = match xml::parse(bytes) {
        Ok(root) => root,
        Err(_) => return Outcome::NoAnswer,
    };
    if root.name != "methodResponse" {
        return Outcome::NoAnswer;
    }
    let Some(param) = root
        .child("params")
        .and_then(|params| params.elements().next())
    else {
        return Outcome::NoAnswer;
    };
    let Some(value) = param.child("value") else {
        return Outcome::NoAnswer;
    };
    // A fault carries its own structure and no struct member.
    let Some(struct_value) = value.child("struct") else {
        return Outcome::NoAnswer;
    };
    // An XML-RPC struct's members are its direct children; there is no
    // <members> wrapper (the reply MessageTransferModule.cs 441-448 writes).
    for member in struct_value.elements() {
        if member.name != "member" {
            continue;
        }
        if member.child("name").map(|name| name.text()).as_deref() != Some("success") {
            continue;
        }
        let Some(text) = member
            .child("value")
            .and_then(|value| value.child("string"))
            .map(|string| string.text())
        else {
            // 61–64: `(string)responseData["success"]` on a non-string throws,
            // which the connector catches; the login cannot see the
            // difference, so this answers the same refusal.
            return Outcome::Refused;
        };
        return if text == "TRUE" {
            Outcome::Delivered
        } else {
            Outcome::Refused
        };
    }
    Outcome::NoAnswer
}

/// The transport's own text, with its line breaks flattened and its length
/// capped at 500 bytes — the cap `ferroan_http::error::scrub` applies, which
/// is `pub(crate)` there and so cannot be named from here.
///
/// The cut is on a character boundary. The text is a `reqwest` error's own
/// and the URL it is asked to drop was the region's `ServerURI`, a database
/// row, so a non-ASCII host reaches it; `String::truncate` panics when the
/// offset is not on a boundary, and a panic on the god-kill path would take
/// the login with it for a log line.
fn failed(text: &str) -> Outcome {
    let scrubbed = text.replace(['\n', '\r'], " ");
    let mut end = scrubbed.len().min(500);
    while end > 0 && !scrubbed.is_char_boundary(end) {
        end -= 1;
    }
    Outcome::Failed(scrubbed[..end].to_string())
}

/// `Convert.ToBase64String(new byte[] { value }, Base64FormattingOptions.None)`
/// (106–107), which for one byte is its four-character base64 spelling.
fn base64_one(value: u8) -> String {
    const TABLE: [u8; 64] = *b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let first = TABLE[(value >> 2) as usize & 0x3f];
    let second = TABLE[((value & 0x03) << 4) as usize];
    format!("{}{}==", first as char, second as char)
}

/// The XML-RPC text escaping `XmlRpcRequestSerializer` writes: the three
/// entities, and a control character XML 1.0 forbids in content as an
/// uppercase hex reference — except the three XML 1.0 allows raw in content,
/// the tab, the line feed and the carriage return, which the writer leaves as
/// they are.
///
/// The spelling is fixed by a capture and not by this function.
/// `fixtures/login/flow/god-kill.json`'s `live-session-message-key-controls`
/// row is the body the pin posted, read off the wire by
/// `cargo xtask login flow generate`, for a `[Messaging] MessageKey` carrying
/// a carriage return, a line feed, a tab, a vertical tab, a form feed, a NUL,
/// a DEL, a no-break space and the three entity characters: its `message_key`
/// member holds the first three raw, spells the vertical tab, the form feed
/// and the NUL `&#xB;`, `&#xC;` and `&#x0;`, and leaves the DEL and the
/// no-break space raw. `tests/login_flow.rs` rebuilds that body from the
/// recorded inputs and compares it byte for byte. The response-side recording
/// in `fixtures/login` says the same rule — `fault-set-login-level-escapes.xml`
/// carries the carriage return, tab and line feed raw and `&#xB;`, and
/// `fault-set-login-level-escapes-controls.xml` carries `&#x0;`, `&#x8;`,
/// `&#xC;`, `&#x1F;` and a raw DEL — so the two serializers agree and the
/// request side is the one this body goes through.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            // XML 1.0 allows #x9, #xA and #xD raw in content, and the pin's
            // writer leaves them there; this arm has to come before the
            // one below, which would otherwise take all three.
            '\t' | '\n' | '\r' => out.push(ch),
            c if (c as u32) < 0x20 => out.push_str(&format!("&#x{:X};", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// `OnlineFlagIsStale` (`LLLoginService.cs` 1234–1240): true when the grid
/// user record says the agent is online but the presence service has no
/// session for them. A null presence service answers false, and so does a
/// service that answers sessions; only an empty answer makes the flag stale.
///
/// The pin's own comment is the reason the method exists: a simulator that
/// stops without logging an agent out leaves the record online, and the next
/// login was refused "already logged in" until the record was cleared.
pub fn online_flag_is_stale(sessions: Option<&[Session]>) -> bool {
    match sessions {
        None => false,
        Some(sessions) => sessions.is_empty(),
    }
}

/// One `PresenceInfo` the staleness check reads. The pin asks
/// `GetAgents(new[] { userID })` (1238) and reads only the array's length, so
/// this carries nothing the decision needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// `PresenceInfo.userID`.
    pub user_id: String,
}

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod tests {
    use super::*;

    const AGENT: &str = "00000000-0000-4000-8000-000000000001";
    const SCOPE: &str = "00000000-0000-4000-8000-000000000010";

    #[test]
    fn the_fields_are_the_pins_and_the_key_is_conditional() {
        let fields = god_kill_fields(
            Uuid::parse_str(AGENT).unwrap(),
            Uuid::parse_str(SCOPE).unwrap(),
            1796000000,
            "",
        );
        let names: Vec<&str> = fields.iter().map(|(name, _, _)| name.as_str()).collect();
        // region_id is assigned twice in the pin's initializer (94 and 101)
        // and appears once here, as it does there.
        assert_eq!(names.iter().filter(|name| **name == "region_id").count(), 1);
        assert!(!names.contains(&"message_key"), "{names:?}");
        let map: std::collections::BTreeMap<&str, (&str, &str)> = fields
            .iter()
            .map(|(name, value, tag)| (name.as_str(), (value.as_str(), *tag)))
            .collect();
        // Every member the captured body writes as a text is a text, and the
        // connector's own integer is the one that is not: a tag changed on any
        // member reddens this, not only on region_handle.
        for (name, entry) in &map {
            let expected = if *name == "region_handle" {
                "i4"
            } else {
                "string"
            };
            assert_eq!(entry.1, expected, "the tag of {name}");
        }
        assert_eq!(map["from_agent_id"].0, SERVICES_GOD_AGENT_ID);
        assert_eq!(map["from_agent_session"].0, Uuid::nil().to_string());
        assert_eq!(map["to_agent_id"].0, AGENT);
        assert_eq!(map["im_session_id"].0, Uuid::nil().to_string());
        assert_eq!(map["timestamp"].0, "1796000000");
        assert_eq!(map["from_agent_name"].0, "GRID");
        assert_eq!(map["message"].0, "New login detected");
        assert_eq!(map["from_group"].0, "FALSE");
        assert_eq!(map["parent_estate_id"].0, "0");
        assert_eq!(map["position_x"].0, "0");
        assert_eq!(map["region_id"].0, SCOPE);
        assert_eq!(map["binary_bucket"].0, "AA==");
        assert_eq!(map["dialog"].0, "+g==");
        assert_eq!(map["offline"].0, "AA==");
        // The captured body's one integer member, `<i4>0</i4>`
        // (fixtures/login/flow/god-kill-request.xml).
        assert_eq!(map["region_handle"], ("0", "i4"));
        // The key is sent only when it is not empty (110–111).
        let keyed = god_kill_fields(
            Uuid::parse_str(AGENT).unwrap(),
            Uuid::parse_str(SCOPE).unwrap(),
            1,
            "k",
        );
        assert_eq!(
            keyed.iter().find(|(name, _, _)| name == "message_key"),
            Some(&("message_key".to_string(), "k".to_string(), "string"))
        );
        assert_eq!(
            keyed.len(),
            18,
            "{:?}",
            keyed.iter().map(|(n, _, _)| n).collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_body_is_a_grid_instant_message_call() {
        let body = String::from_utf8(god_kill_body(
            Uuid::parse_str(AGENT).unwrap(),
            Uuid::parse_str(SCOPE).unwrap(),
            1796000000,
            "k",
        ))
        .unwrap();
        assert!(body.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall>"));
        // The capture carries no line break at all: `god-kill-request.xml`
        // is the pin's body re-rendered, and its length with the rendering's
        // newlines removed is the recording's `bytes`.
        assert!(
            !body.contains("\r\n") && !body.contains('\n'),
            "the body carries a line break the pin's does not"
        );
        assert!(body.contains("<methodName>grid_instant_message</methodName>"));
        assert!(
            body.contains(
                "<member><name>dialog</name><value><string>+g==</string></value></member>"
            )
        );
        assert!(body.contains(
            "<member><name>message_key</name><value><string>k</string></value></member>"
        ));
        // The captured body's one integer member. Written as a `<string>` it
        // would still parse as text by a receiver that reads it, which is
        // exactly why the recording — and not a reading of the serializer —
        // is what fixes the tag.
        assert!(
            body.contains("<member><name>region_handle</name><value><i4>0</i4></value></member>")
        );
        assert!(!body.contains("<member><name>region_handle</name><value><string>"));
        assert_eq!(body.matches("<member><name>").count(), 18);
        assert!(body.ends_with("</struct></value></param></params></methodCall>"));

        // Without the key the body carries the seventeen members the converter
        // and the connector write, which is what the recording's no-key case
        // holds.
        let unkeyed = String::from_utf8(god_kill_body(
            Uuid::parse_str(AGENT).unwrap(),
            Uuid::parse_str(SCOPE).unwrap(),
            1796000000,
            "",
        ))
        .unwrap();
        assert_eq!(unkeyed.matches("<member><name>").count(), 17);
        assert!(!unkeyed.contains("message_key"));
    }

    #[test]
    fn a_failure_text_is_capped_on_a_character_boundary() {
        // Three-byte characters: 500 bytes is not on a boundary here, because
        // the characters fall at every third byte, and `truncate` would panic
        // at that offset.
        let long = "世".repeat(400);
        assert_eq!(long.len(), 1200);
        let Outcome::Failed(text) = failed(&long) else {
            panic!("a failure text answers Failed");
        };
        // 166 whole characters are 498 bytes; the 167th would end at 501.
        assert_eq!(
            text.len(),
            498,
            "the cap is not the byte count it should be"
        );
        assert!(text.is_char_boundary(text.len()));
        assert_eq!(text.chars().count(), 166, "a partial character was kept");

        // Line breaks are flattened first, so the cap is over the text the
        // operator reads and not over the one the transport wrote.
        let Outcome::Failed(broken) = failed(&"a\r\nb".repeat(400)) else {
            panic!("a failure text answers Failed");
        };
        assert!(!broken.contains('\n') && !broken.contains('\r'));
        assert!(broken.len() <= 500);
    }

    /// The rule `fixtures/login/flow/god-kill.json`'s
    /// `live-session-message-key-controls` row measures: the three entities,
    /// the tab, the line feed and the carriage return raw, every other control
    /// below 0x20 as an uppercase hex reference with no padding, and the DEL
    /// and the no-break space raw. The byte-for-byte comparison against the
    /// capture is in `tests/login_flow.rs`; this is the spelling on its own.
    #[test]
    fn the_escaping_is_the_serializers() {
        assert_eq!(escape("a&b<c>d"), "a&amp;b&lt;c&gt;d");
        assert_eq!(escape("a\r\nb"), "a\r\nb", "the pin posts CR and LF raw");
        assert_eq!(escape("a\tb"), "a\tb", "the pin posts a tab raw");
        assert_eq!(
            escape("\u{b}\u{c}\u{0}\u{1}\u{8}\u{1f}"),
            "&#xB;&#xC;&#x0;&#x1;&#x8;&#x1F;",
            "the forbidden controls go out as unpadded uppercase references"
        );
        assert_eq!(
            escape("\u{7f}\u{a0}e\u{301}"),
            "\u{7f}\u{a0}e\u{301}",
            "the DEL, the no-break space and everything above 0x20 stay raw"
        );
    }

    #[test]
    fn a_reply_delivers_only_on_the_string_true() {
        let reply = |inner: &str| {
            format!(
                "<?xml version=\"1.0\"?><methodResponse><params><param><value><struct>{inner}</struct></value></param></params></methodResponse>"
            )
        };
        let member = |text: &str| {
            format!("<member><name>success</name><value><string>{text}</string></value></member>")
        };
        assert_eq!(
            read_reply(reply(&member("TRUE")).as_bytes()),
            Outcome::Delivered
        );
        assert_eq!(
            read_reply(reply(&member("FALSE")).as_bytes()),
            Outcome::Refused
        );
        assert_eq!(
            read_reply(reply(&member("true")).as_bytes()),
            Outcome::Refused
        );
        // No success key: the connector's 65–69 branch.
        assert_eq!(
            read_reply(
                reply("<member><name>other</name><value><string>x</string></value></member>")
                    .as_bytes()
            ),
            Outcome::NoAnswer
        );
        // A fault, a non-struct value and a non-document all answer NoAnswer.
        assert_eq!(
            read_reply(
                b"<methodResponse><fault><value><struct></struct></value></fault></methodResponse>"
            ),
            Outcome::NoAnswer
        );
        assert_eq!(read_reply(b"<methodCall/>"), Outcome::NoAnswer);
        assert_eq!(read_reply(b"not xml at all"), Outcome::NoAnswer);
    }

    #[test]
    fn the_stale_flag_reads_only_the_array_length() {
        // 1234–1240: a null presence service answers false, and an empty
        // array is the only answer that makes the flag stale.
        assert!(!online_flag_is_stale(None));
        assert!(online_flag_is_stale(Some(&[])));
        assert!(!online_flag_is_stale(Some(&[Session {
            user_id: AGENT.to_string()
        }])));
    }

    #[test]
    fn the_god_agent_id_is_the_pins_literal() {
        assert_eq!(services_god_agent_id().to_string(), SERVICES_GOD_AGENT_ID);
    }

    #[test]
    fn the_base64_of_one_byte_is_the_pins_four_characters() {
        // Convert.ToBase64String(new byte[] { 250 }) is "+g==".
        assert_eq!(base64_one(250), "+g==");
        assert_eq!(base64_one(0), "AA==");
        assert_eq!(base64_one(19), "Ew==");
    }

    /// A loopback region answering `/big` with a body one byte past
    /// `login.god-kill-reply-bytes` and any other path with the reply that
    /// delivers. The task is aborted when the test ends, so nothing is left
    /// listening behind it.
    async fn region() -> (u16, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the loopback listener");
        let port = listener.local_addr().expect("its address").port();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let mut head = Vec::new();
                let mut buffer = [0u8; 1024];
                // The request head only: the bound is over the reply, and a
                // client that stopped reading would hang the test.
                while !head.windows(4).any(|window| window == b"\r\n\r\n") {
                    match tokio::io::AsyncReadExt::read(&mut socket, &mut buffer).await {
                        Ok(0) | Err(_) => break,
                        // Only the n bytes that arrived — the buffer's rest is
                        // NULs or the previous chunk's, and a split head must
                        // not fuse the request line's tokens.
                        Ok(n) => head.extend_from_slice(&buffer[..n]),
                    }
                    if head.len() > 8192 {
                        break;
                    }
                }
                let request = String::from_utf8_lossy(&head).to_string();
                let body: Vec<u8> = if request.contains("POST /big ") {
                    vec![b'x'; GOD_KILL_REPLY_BYTE_CAP + 1]
                } else {
                    b"<?xml version=\"1.0\"?><methodResponse><params><param><value><struct><member><name>success</name><value><string>TRUE</string></value></member></struct></value></param></params></methodResponse>"
                        .to_vec()
                };
                let mut response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .into_bytes();
                response.extend_from_slice(&body);
                let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, &response).await;
                let _ = tokio::io::AsyncWriteExt::shutdown(&mut socket).await;
            }
        });
        (port, handle)
    }

    /// `login.god-kill-reply-bytes`, measured over the reply's bytes and not
    /// over a count: the bound is what stops the wait, and the answer the
    /// login sees does not change, because the connector discards the send's
    /// result at `LLLoginService.cs` 1270.
    #[tokio::test]
    async fn a_reply_past_the_bound_refuses_and_one_under_it_parses() {
        let (port, handle) = region().await;
        let client = reqwest::Client::new();
        // A reference, because the closure runs twice and each run's future
        // would otherwise move the client out of its environment.
        let http = &client;
        let post = |path: &'static str| {
            let url = format!("http://127.0.0.1:{port}{path}");
            async move { send(http, &url, b"<methodCall/>").await }
        };
        // One byte past the bound is the refusal, and the buffer stops there
        // rather than growing to the body's length.
        assert_eq!(post("/big").await, Outcome::ReplyPastBound);
        // The reply under the bound parses, so a cap of one byte — or of the
        // body's own length — would not answer this pair.
        assert_eq!(post("/ok").await, Outcome::Delivered);
        handle.abort();

        // The bound and the id docs/LIMITS.md's row names are the same pair,
        // so neither can be dropped without the other.
        assert_eq!(GOD_KILL_REPLY_BYTE_CAP, 64 * 1024);
        assert_eq!(
            ferroan_diag::LOGIN_GOD_KILL_REPLY_BYTES,
            "login.god-kill-reply-bytes"
        );
    }
}
