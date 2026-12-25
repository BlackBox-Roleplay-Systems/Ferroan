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
//   Source/OpenSim.Services.Connectors/Authentication/AuthenticationServicesConnector.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Authentication/RemoteAuthenticationServiceConnector.cs
//   Source/OpenSim.Services.Interfaces/IAuthenticationService.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's authentication-service client (P5.76a2, Q694b).
//!
//! The pin reaches the authentication service the way it reaches every other
//! Robust service it holds a remote connector for: a form-urlencoded `POST` to
//! `{AuthenticationServerURI}/auth/plain` and a `text/xml` reply parsed into a
//! dictionary of strings (`AuthenticationServicesConnector.cs` 90-110). This
//! module is that client's Ferroan shape — the section and key the region reads,
//! the two calls the region's client offers, the deadline and the reply bound
//! each call carries, and the answer a missing, slow or nonsense service gives.
//! It ports no user command: `admin_authenticate_user` is P5.76a5's (Q694e) body
//! over `RemoteAdminPlugin.cs`'s `XmlRpcAuthenticateUserMethod` (1493-1592) and
//! `admin_create_user`'s password step is P5.76a3's (Q694c) over `CreateUser`
//! (2561-2629), and both call what is here.
//!
//! # The section and the key
//!
//! `[AuthenticationService] AuthenticationServerURI`, read at
//! `AuthenticationServicesConnector.Initialise` 61-81, whose `GetString` is at
//! 70. The shipped region ini points it at the grid's **private** port:
//! `config-include/GridCommon.ini.example` 176-180 sets
//! `AuthenticationServerURI = "${Const|PrivURL}:${Const|PrivatePort}"`, and
//! `RegionServer.ini.example` 70, 56 and 77 expand that to
//! `http://<host>:8003`. The value carries its own scheme. Nothing here reads
//! the public login port, and nothing here falls back to one when the key is
//! absent: an absent key means no client, which is what a standalone region
//! gets, because the shipped `config-include/Standalone.ini` 63-64 fills the
//! same section with `LocalServiceModule` and no URI, and the pin's own module
//! logs and returns rather than refusing the region
//! (`RemoteAuthenticationServiceConnector.cs` 66-71).
//!
//! The pin's connector itself throws on both faces — a missing section at
//! 63-68 and an empty URI at 73-77 — but it only runs once
//! `[Modules] AuthenticationServices` has named it (58-65), and the module that
//! loads it is the thing that returns. Ferroan reads the key the way it reads
//! the region's other optional service URIs, through `crate::config`'s
//! `optional_uri`, and refuses nothing at startup: a stock standalone ini
//! carries no URI, and refusing there would break the one configuration the
//! shipped files actually ship.
//!
//! # The two calls
//!
//! `IAuthenticationService` (33-102) declares `Authenticate`, `Verify`,
//! `Release`, `SetPassword`, `GetAuthInfo` and `SetAuthInfo`. A region's remote
//! client offers two of them, and the two are not symmetric:
//!
//! * [`AuthClient::authenticate`] posts `METHOD=authenticate` and answers the
//!   token, the pin's `String.Empty` for a reply whose `Result` is not
//!   `Success` (106-107), and a throw everywhere else.
//! * [`AuthClient::set_password`] answers `false` **without opening a socket**,
//!   because `AuthenticationServicesConnector.cs` 155-159 is
//!   `// nope, we don't do this` and `return false`. `setpassword` is a
//!   server-side method the region never emits: the handler accepts it only
//!   under `AllowSetPassword`, whose default is false
//!   (`AuthenticationServerPostHandler.cs` 50 and 136-138), so even a perfectly
//!   configured grid cannot have a region set a password over HTTP at this pin.
//!
//! The mirror image belongs to the other connector and is why no single
//! configuration does both: `LocalAuthenticationServiceConnector` 139-150
//! delegates `SetPassword` and answers `string.Empty` from both
//! `Authenticate` overloads, "Not implemented at the regions". Ferroan's region
//! holds no local authentication store to delegate to, so it carries the remote
//! shape and the asymmetry with it; [D-Q694b](../../../docs/decisions/D-Q694b-the-region-auth-client-offers-the-pins-asymmetry.md)
//! records the decision and [docs/found/Q694b.md](../../../docs/found/Q694b.md)
//! the readings. P5.76a3's own list of the six region clients it needs names
//! `setpassword` among them (TASKS.md 972); this is the client that answers it,
//! and the answer is the pin's.
//!
//! `Verify` (112-130) and `Release` (132-153) are the connector's other two
//! wire calls and this module does not carry them: no remote-admin body reaches
//! them, and a later row that ports one adds it here rather than growing a
//! second client.
//!
//! # The deadline and the reply bound
//!
//! The connector calls `SynchronousRestFormsRequester.MakeRequest` with four
//! arguments (99-101), so `timeoutsecs` is the `-1` default of the signature at
//! `WebUtil.cs` 1227-1228, and `GetNewGlobalHttpClient` turns that into
//! `timeout > 0 ? timeout : 30000` at 295-299 — a 30 second whole-call deadline
//! that is an accident of a default and not a configuration key. There is no
//! retry, no backoff and no circuit breaker in the path (1288-1292 rethrows),
//! and the reply buffer's own cap there is 250 MiB. [`AUTH_CALL_TIMEOUT`] is
//! that 30 seconds made explicit, and the reply bound is the one this crate's
//! other service clients already carry, [`crate::grid`]'s
//! [`MAX_SERVICE_REPLY`](crate::grid::MAX_SERVICE_REPLY), 1 MiB, which reports
//! `http.response-bytes`. The posted form is bounded on the way out by
//! `http.built-bytes`, 2 MiB, and the password it carries by that and by
//! `remote-admin.request-body` at the listener; this module adds no bound of
//! its own and so owes no limit id of its own.
//!
//! # How the wait stays off the frame
//!
//! The pin's call is synchronous and blocking, and it stays off the region frame
//! only because the frame is a thread of its own (`Scene.cs` 455 and
//! 1685-1686) while every XML-RPC body runs on an HTTP worker task
//! (`HttpClientContext.cs` 208). Ferroan needs no such separation for this call
//! and gets it anyway: the remote-admin path is already async end to end
//! ([`crate::remote_admin::RemoteAdmin::handle`], whose doc records Q688's
//! reason), the listener runs on tokio, and the frame is a thread of its own
//! ([D6](../../../docs/DECISIONS.md)). An `.await` on this client therefore
//! parks the caller's task and nothing else, and the deadline bounds it.
//! `the_wait_parks_the_call_and_leaves_the_runtime_running` below is the run that
//! witnesses it: a ticker on the same runtime keeps counting while the call is
//! parked on a slow service, which a synchronous read on that runtime would stop.
//!
//! Two things the pin does here are **not** reproduced, both recorded in
//! [docs/found/Q694b.md](../../../docs/found/Q694b.md). The pin holds a
//! process-wide `m_requestLock` (`RemoteAdminPlugin.cs` 54) across the auth call
//! at 1172, 1353 and 1501, so a 30 second hang on the service stalls every other
//! remote-admin method for the same 30 seconds; Ferroan starts no lock, no task
//! and no thread per call, and a slow call parks one listener task. And the pin
//! dumps the whole outgoing form at `WebUtil.cs` 1269-1270 whenever
//! `DebugLevel >= 5`, which is the plaintext password in a log line; Ferroan's
//! client logs nothing on any path, and the tests below capture every line a
//! call writes to prove it.
//!
//! # The password
//!
//! No variant of [`AuthError`] carries a request body, a reply document or a
//! password: [`HttpError`]'s own text is scrubbed of URL userinfo and capped
//! (`ferroan_http`'s `scrub`), its status variant carries the final status code
//! alone, and the two Ferroan variants carry a fixed sentence. `set_password`
//! never puts the password on the wire at all. The tests capture the log while
//! each error path runs and read the password out of every error's `Display`
//! and `Debug`.

use std::time::Duration;

use ferroan_http::{Field, FieldMap, FormOptions, HttpError, post_form_with};
use uuid::Uuid;

use crate::grid::MAX_SERVICE_REPLY;

/// One authentication call's deadline: the 30 seconds the pin's four-argument
/// `MakeRequest` reaches through `WebUtil.cs` 295-299's
/// `timeout > 0 ? timeout : 30000`. See the module doc.
const AUTH_CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// The wire `METHOD` the connector posts at `AuthenticationServicesConnector.cs`
/// 97. Lowercase, as the handler's dispatch reads it
/// (`AuthenticationServerPostHandler.cs` 111-122 and 136).
const METHOD_AUTHENTICATE: &str = "authenticate";

/// What one call answers when the service did answer.
///
/// The three faces are the connector's own. A throw is [`AuthError`]; a reply
/// whose `Result` is not `Success` is the `String.Empty` at 106-107, which the
/// pin's callers read through `String.IsNullOrEmpty`
/// (`RemoteAdminPlugin.cs` 1568), so an empty token and a refusal are one answer
/// to them and two to this client.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// The call produced no usable reply: a transport fault, a final non-2xx
    /// status (`WebUtil.cs` 1277-1278, `EnsureSuccessStatusCode`), the deadline,
    /// or a reply past [`MAX_SERVICE_REPLY`]. The pin throws here too, and
    /// `WebUtil.cs` 1288-1292 rethrows it, so the message reaches the XML-RPC
    /// caller's `error` member through the plugin's catch at 232-239. The text
    /// carries no request body, no reply document and no password.
    #[error(transparent)]
    Http(#[from] HttpError),
    /// The reply carried no `Result` cell: it was not XML at all, it was empty,
    /// or its root was not `ServerResponse`. `ServerUtils.ParseXmlResponse`
    /// 509-526 swallows a parse error and answers an empty dictionary, so the
    /// connector's `replyData["Result"]` at 106 throws a key-not-found rather
    /// than reporting the document — a nonsense reply and a missing one are the
    /// same answer, which is what the tests below pin.
    #[error("authentication service reply has no Result")]
    NoResult,
    /// `Result` was `Success` and the reply carried no `Token` cell, so the
    /// connector's `replyData["Token"]` at 109 throws the same key-not-found.
    #[error("authentication service reply has no Token")]
    NoToken,
}

/// The region's client for the grid's authentication service.
///
/// Construct one per region from
/// [`RegionConfig::authentication_server_uri`](crate::config::RegionConfig::authentication_server_uri),
/// and hold it as `None` when that key is empty — the pin's
/// `Scene.AuthenticationService` is null when no module registered
/// (`Scene.cs` 342 and 713-720, the registration at
/// `RemoteAuthenticationServiceConnector.cs` 99), and
/// `XmlRpcAuthenticateUserMethod` answers the pin's own
/// `no authentication module loaded` there (1560-1565) while `CreateUser`
/// skips its password step without even a warning (2585).
#[derive(Clone)]
pub struct AuthClient {
    uri: String,
}

impl AuthClient {
    /// A client for `uri`, verbatim.
    ///
    /// The pin assigns the configured text to `m_ServerURI` without normalising
    /// it (`AuthenticationServicesConnector.cs` 78), and its URI *constructor*
    /// at 50-53 — the one a test or an embedded host uses — is the only place
    /// that trims. The concatenation at 100 is therefore verbatim too: a
    /// configured URI with a trailing slash posts to a doubled one. The shipped
    /// ini carries no slash, and [docs/found/Q694b.md](../../../docs/found/Q694b.md)
    /// records what the doubled path answers.
    pub fn new(uri: &str) -> Self {
        Self {
            uri: uri.to_owned(),
        }
    }

    /// The configured `[AuthenticationService] AuthenticationServerURI`.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// `IAuthenticationService.Authenticate` (`IAuthenticationService.cs` 66),
    /// which the connector implements at 90-110.
    ///
    /// `lifetime` is sent as the pin sends it, `lifetime.ToString()` at 93, with
    /// no clamp and no default: the server clamps anything above 30 to 30 and
    /// reads an absent `LIFETIME` as 30 (`AuthenticationServerPostHandler.cs`
    /// 102-109), and the plugin refuses a lifetime above 30 before it calls
    /// (`RemoteAdminPlugin.cs` 1552-1558). A caller that has not done that check
    /// posts the number it was given.
    ///
    /// `Ok(None)` is the pin's `String.Empty` at 106-107. `Ok(Some(token))` is
    /// 109, and the token is the empty string for `<Token/>`, which
    /// `ScanXmlResponse` 471-474 stores as `""` and which is therefore
    /// indistinguishable from a refusal to `String.IsNullOrEmpty` at 1568 —
    /// the two are told apart here and not folded, because folding would hide
    /// the difference from a caller that wants it.
    pub async fn authenticate(
        &self,
        principal: Uuid,
        password: &str,
        lifetime: i32,
    ) -> Result<Option<String>, AuthError> {
        self.authenticate_within(principal, password, lifetime, AUTH_CALL_TIMEOUT)
            .await
    }

    /// [`authenticate`](Self::authenticate) with the caller's own deadline.
    ///
    /// Zero is not "no deadline": a zero `Duration` reaches reqwest as unlimited,
    /// which is the one answer the pin's 30 second default cannot give.
    pub async fn authenticate_within(
        &self,
        principal: Uuid,
        password: &str,
        lifetime: i32,
        timeout: Duration,
    ) -> Result<Option<String>, AuthError> {
        // The connector's dictionary, in its insertion order: LIFETIME,
        // PRINCIPAL, PASSWORD, METHOD (93-97). `ServerUtils.BuildQueryString`
        // 355-414 preserves it, and the order is what the wire carries. The
        // two protocol-version fields this crate's other service clients post
        // are **not** here: the auth connector does not extend the form those
        // clients use, and posting them would put two fields on the wire the
        // pin never sends.
        let mut fields = FieldMap::new();
        fields.insert("LIFETIME".into(), Field::Str(lifetime.to_string()));
        fields.insert("PRINCIPAL".into(), Field::Str(principal.to_string()));
        fields.insert("PASSWORD".into(), Field::Str(password.to_owned()));
        fields.insert("METHOD".into(), Field::Str(METHOD_AUTHENTICATE.to_owned()));
        // 100: `m_ServerURI + "/auth/plain"`, verbatim, as the module doc says.
        let endpoint = format!("{}/auth/plain", self.uri);
        // 99-101: `MakeRequest`, which is `EnsureSuccessStatusCode` and then the
        // reply text; `post_form_with` parses it, and a document it cannot read
        // answers an empty map exactly as `ParseXmlResponse` 509-526 does.
        let reply = post_form_with(
            &endpoint,
            &fields,
            FormOptions::checked(timeout, MAX_SERVICE_REPLY),
        )
        .await?;
        // Every cell `ScanXmlResponse` stores is a string (ServerUtils.cs 477),
        // so the comparison at 106 reads the text cell; a cell of any other
        // shape is not `Success` and cannot be, and 106's `!=` answers it as a
        // miss only when the cell is there at all.
        let Some(Field::Str(result)) = reply.get("Result") else {
            return Err(AuthError::NoResult);
        };
        if result != "Success" {
            return Ok(None);
        }
        match reply.get("Token") {
            Some(Field::Str(token)) => Ok(Some(token.clone())),
            _ => Err(AuthError::NoToken),
        }
    }

    /// `IAuthenticationService.SetPassword` (`IAuthenticationService.cs` 98).
    ///
    /// The region's remote connector answers `false` without posting:
    /// `AuthenticationServicesConnector.cs` 155-159, whose comment is
    /// `// nope, we don't do this`. The method is synchronous and opens nothing,
    /// so it carries no deadline, bounds nothing, cannot park a task and cannot
    /// put the password on a wire. Both arguments are the interface's and not
    /// the connector's, which is why they are named for their callers and unused
    /// here; a caller ports `CreateUser` 2585-2591 or `ChangeUserPassword`
    /// 2647-2655 and gets the pin's warning line, which names the account and
    /// not the password.
    pub fn set_password(&self, _principal: Uuid, _password: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A password the tests put on the wire and then look for everywhere else.
    const SECRET: &str = "hunter2-the-password-not-in-any-log";

    /// The principal the pin's callers parse from the request (`UUID` at 1526).
    fn principal() -> Uuid {
        Uuid::parse_str("00000694-0000-4000-8000-0000000000b1").expect("a literal uuid")
    }

    /// A token the recorded replies carry.
    fn token() -> Uuid {
        Uuid::parse_str("00000694-0000-4000-8000-0000000000c2").expect("a literal uuid")
    }

    fn success_with_token() -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <Result>Success</Result>\n  <Token>{}</Token>\n</ServerResponse>",
            token()
        )
    }

    const FAILURE: &str =
        "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <Result>Failure</Result>\n</ServerResponse>";

    /// One posted request, as the recording keeps it: the path, the content type
    /// and the raw body, in that order, so a test can read the wire the way the
    /// pin's own `BuildQueryString` wrote it.
    #[derive(Clone, Debug)]
    struct Posted {
        path: String,
        content_type: String,
        body: String,
    }

    /// A one-path stub that answers what a queue hands it and keeps every
    /// request it took. Port 0 on every test, so no two lanes and no two tests
    /// in a run contend for one port.
    struct Stub {
        base: String,
        posted: std::sync::Arc<std::sync::Mutex<Vec<Posted>>>,
        serving: tokio::task::JoinHandle<()>,
    }

    impl Stub {
        /// A stub that answers `replies` in order and then the last one forever.
        async fn start(replies: Vec<(u16, String)>) -> Self {
            Self::start_after(Duration::ZERO, replies).await
        }

        /// The same stub holding each connection for `delay` before it answers,
        /// so a caller whose deadline is shorter sees the pin's throw and not a
        /// reply. The pin has no retry, no backoff and no breaker to fall back
        /// on (`WebUtil.cs` 1288-1292), and the service gets its own budget at
        /// 295-299, so a slow service is a deadline and nothing else.
        async fn start_after(delay: Duration, replies: Vec<(u16, String)>) -> Self {
            let queue = std::sync::Arc::new(std::sync::Mutex::new(replies));
            let posted = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let taken = posted.clone();
            let served = queue.clone();
            let app = axum::Router::new().fallback(
                move |uri: axum::http::Uri, headers: axum::http::HeaderMap, body: String| {
                    let taken = taken.clone();
                    let served = served.clone();
                    async move {
                        taken.lock().expect("the posted log").push(Posted {
                            path: uri.path().to_owned(),
                            content_type: headers
                                .get(axum::http::header::CONTENT_TYPE)
                                .and_then(|value| value.to_str().ok())
                                .unwrap_or_default()
                                .to_owned(),
                            body,
                        });
                        // Recorded before the hold, so a caller that times out
                        // still leaves the request on the log.
                        if !delay.is_zero() {
                            tokio::time::sleep(delay).await;
                        }
                        let (status, text) = {
                            let mut served = served.lock().expect("the reply queue");
                            if served.len() > 1 {
                                served.remove(0)
                            } else {
                                served[0].clone()
                            }
                        };
                        (
                            axum::http::StatusCode::from_u16(status).expect("a recorded status"),
                            [(axum::http::header::CONTENT_TYPE, "application/xml")],
                            text,
                        )
                    }
                },
            );
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("a loopback port");
            let base = format!("http://{}", socket.local_addr().expect("the bound address"));
            let serving =
                tokio::spawn(
                    async move { axum::serve(socket, app).await.expect("the stub served") },
                );
            Self {
                base,
                posted,
                serving,
            }
        }

        fn requests(&self) -> Vec<Posted> {
            self.posted.lock().expect("the posted log").clone()
        }
        /// The fields the stub took, decoded, in the order the body carried them.
        fn fields(&self, index: usize) -> Vec<(String, String)> {
            let body = &self.requests()[index].body;
            ferroan_http::parse_query_string(body)
                .expect("a posted form")
                .into_iter()
                .map(|(key, field)| {
                    let text = match field {
                        Field::Str(text) | Field::Uuid(text) => text,
                        Field::Bool(value) => value.to_string(),
                        Field::Int(value) => value.to_string(),
                        Field::List(items) => items.join(","),
                        Field::Map(_) => "<map>".to_owned(),
                        Field::Null => String::new(),
                    };
                    (key, text)
                })
                .collect()
        }
    }

    /// `Drop` aborts the stub's server, so a test needs no teardown call and no
    /// `mut` binding: the port is released when the stub goes out of scope.
    impl Drop for Stub {
        fn drop(&mut self) {
            self.serving.abort();
        }
    }

    /// Every line the process logs, as one buffer the test reads afterwards.
    #[derive(Clone)]
    struct CapturedLines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .expect("the captured lines")
                .extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;
        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    /// Run `body` with every line this thread logs captured, and answer the
    /// captured text. A thread-local install, as `crate::grid`'s own capture is,
    /// so it stays out of the binary's other tests.
    ///
    /// The level is `TRACE` on purpose: the claim under test is that a password
    /// is in no log line at any level, and the loudest setting is the one that
    /// would show it. That also captures what the dependencies log, which is
    /// why `ferroan_lines` reads the targets out before a test says the client
    /// itself logged nothing.
    async fn captured_logs<F, Fut>(body: F) -> String
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let capture = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(CapturedLines(std::sync::Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(capture);
        body().await;
        String::from_utf8_lossy(&lines.lock().expect("the captured lines")).into_owned()
    }

    /// The captured lines a Ferroan target wrote, as against a dependency's. The
    /// fmt layer prints `<timestamp> <LEVEL> <target>: <message>`, so the target
    /// is the third whitespace field and carries a trailing colon.
    fn ferroan_lines(logs: &str) -> Vec<String> {
        logs.lines()
            .filter(|line| {
                line.split_whitespace()
                    .nth(2)
                    .is_some_and(|target| target.starts_with("ferroan_"))
            })
            .map(str::to_owned)
            .collect()
    }

    /// The client's own three answers, and the wire each one puts out.
    ///
    /// The recorded form is the pin's: `fixtures/remote-admin/auth-service.json`
    /// is written by `tools/remote-admin-oracle` from the compiled
    /// `AuthenticationServicesConnector` at Pin10, and the expectations below
    /// are read off that recording's `posted` block rather than off this file's
    /// own builder, so a field this module invents or drops reddens here.
    #[tokio::test]
    async fn the_posted_form_is_the_pins_and_the_token_comes_back() {
        let stub = Stub::start(vec![(200, success_with_token())]).await;
        let client = AuthClient::new(&stub.base);
        let expected_token = token().to_string();
        let logs = captured_logs(|| async {
            let answer = client
                .authenticate(principal(), SECRET, 30)
                .await
                .expect("a token");
            assert_eq!(answer.as_deref(), Some(expected_token.as_str()));
        })
        .await;
        let requests = stub.requests();
        assert_eq!(requests.len(), 1, "one call posts once");
        assert_eq!(requests[0].path, "/auth/plain", "the connector's own path");
        assert_eq!(
            requests[0].content_type, "application/x-www-form-urlencoded",
            "WebUtil.cs 1272-1274"
        );
        assert_eq!(
            requests[0].body,
            format!(
                "LIFETIME=30&PRINCIPAL={}&PASSWORD={SECRET}&METHOD=authenticate",
                principal()
            ),
            "the recorded body: four fields in the connector's order"
        );
        // The key set read back off the wire, so the absence of the two
        // protocol-version fields this crate's other service clients post is a
        // claim about the bytes and not about the builder.
        let fields = stub.fields(0);
        let keys: Vec<&str> = fields.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["LIFETIME", "PRINCIPAL", "PASSWORD", "METHOD"]);
        // Not one Ferroan line at TRACE, which is the level at which the pin's
        // own `WebUtil` dumps the outgoing form (`WebUtil.cs` 1269-1270,
        // `DebugLevel >= 5`, truncated to 200 bytes at 561-570) and so puts the
        // plaintext password in a log line. Ferroan does not carry that dump
        // over, and this assertion is what reddens if it ever does.
        assert_eq!(
            ferroan_lines(&logs),
            Vec::<String>::new(),
            "a successful call logs nothing at all: {logs}"
        );
        assert!(
            !logs.contains(SECRET),
            "a successful call logs nothing carrying the password: {logs}"
        );
    }

    /// `set_password` answers the pin's `false` and posts nothing at all.
    #[tokio::test]
    async fn set_password_answers_the_pins_false_and_posts_nothing() {
        let stub = Stub::start(vec![(200, success_with_token())]).await;
        let client = AuthClient::new(&stub.base);
        let logs = captured_logs(|| async {
            assert!(
                !client.set_password(principal(), SECRET),
                "AuthenticationServicesConnector.cs 155-159"
            );
        })
        .await;
        assert!(
            stub.requests().is_empty(),
            "the connector opens no socket for SetPassword"
        );
        assert!(!logs.contains(SECRET), "nothing logs the password: {logs}");
    }

    /// A reply whose `Result` is not `Success` is the pin's empty string, and a
    /// reply that is not XML at all is the pin's key-not-found. The two are
    /// different answers and the fixture names both.
    #[tokio::test]
    async fn a_refused_reply_and_a_nonsense_reply_are_two_answers() {
        let stub = Stub::start(vec![
            (200, FAILURE.to_owned()),
            (200, "<html>nope</html>".to_owned()),
        ])
        .await;
        let client = AuthClient::new(&stub.base);
        let logs = captured_logs(|| async {
            assert_eq!(
                client
                    .authenticate(principal(), SECRET, 30)
                    .await
                    .expect("a refusal answers"),
                None,
                "106-107"
            );
            assert!(matches!(
                client.authenticate(principal(), SECRET, 30).await,
                Err(AuthError::NoResult)
            ));
        })
        .await;
        assert!(
            !logs.contains(SECRET),
            "neither path logs the password: {logs}"
        );
    }

    /// `Success` with no `Token` cell is the pin's second key-not-found, and
    /// `Success` with an empty one is the empty string, which
    /// `ScanXmlResponse` 471-474 stores and 109 returns.
    #[tokio::test]
    async fn a_success_without_a_token_and_a_success_with_an_empty_one_differ() {
        let stub = Stub::start(vec![
            (
                200,
                "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <Result>Success</Result>\n</ServerResponse>"
                    .to_owned(),
            ),
            (
                200,
                "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <Result>Success</Result>\n  <Token/>\n</ServerResponse>"
                    .to_owned(),
            ),
        ])
        .await;
        let client = AuthClient::new(&stub.base);
        assert!(matches!(
            client.authenticate(principal(), SECRET, 30).await,
            Err(AuthError::NoToken)
        ));
        assert_eq!(
            client
                .authenticate(principal(), SECRET, 30)
                .await
                .expect("an empty token"),
            Some(String::new()),
            "<Token/> is the empty string, not a miss"
        );
    }

    /// A service that is not there, a service that is slow and a service that
    /// answers a non-2xx are the pin's throw, and none of the three puts the
    /// password anywhere but the posted form.
    #[tokio::test]
    async fn a_missing_slow_or_refusing_service_throws_and_logs_no_password() {
        // A port nothing listens on: the pin's `new Uri` accepts it and the
        // connect fails, which is the throw at WebUtil.cs 1288-1292.
        let closed = {
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("a loopback port");
            let address = socket.local_addr().expect("the bound address");
            drop(socket);
            format!("http://{address}")
        };
        let stub = Stub::start(vec![(503, String::new())]).await;
        let client = AuthClient::new(&stub.base);
        let missing = AuthClient::new(&closed);

        let logs = captured_logs(|| async {
            assert!(
                matches!(
                    missing.authenticate(principal(), SECRET, 30).await,
                    Err(AuthError::Http(_))
                ),
                "a service that is not there throws"
            );
            assert!(
                matches!(
                    client.authenticate(principal(), SECRET, 30).await,
                    Err(AuthError::Http(_))
                ),
                "a non-2xx status throws before the body is read (1277-1278)"
            );
            // A service that holds the connection far past the caller's deadline
            // is the slow service: the throw is the deadline's, not the reply's.
            let slow =
                Stub::start_after(Duration::from_secs(30), vec![(200, success_with_token())]).await;
            let late = AuthClient::new(&slow.base);
            let started = std::time::Instant::now();
            assert!(
                matches!(
                    late.authenticate_within(principal(), SECRET, 30, Duration::from_millis(150))
                        .await,
                    Err(AuthError::Http(_))
                ),
                "a deadline throws"
            );
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the deadline is the caller's and not the 30 second default"
            );
            assert_eq!(
                slow.requests().len(),
                1,
                "the slow service took the one posted form"
            );
            assert!(
                slow.requests()[0].body.contains(SECRET),
                "the deadline came after the password reached the wire"
            );
        })
        .await;

        // The client logs nothing on any path at any level: no Ferroan line at
        // all, and the password nowhere in what the dependencies logged either.
        assert_eq!(
            ferroan_lines(&logs),
            Vec::<String>::new(),
            "the client logs nothing on an error path: {logs}"
        );
        assert!(
            !logs.contains(SECRET),
            "the password is in no captured line, ours or a dependency's: {logs}"
        );
        // The posted form is the one place the password goes, and it went to the
        // service the configuration named.
        let requests = stub.requests();
        assert_eq!(requests.len(), 1, "the refusing service took one request");
        assert!(
            requests[0].body.contains(SECRET),
            "the password reached the wire and nowhere else"
        );
    }

    /// No error's text carries the password, in `Display` or in `Debug`, for
    /// every variant the client can answer.
    #[test]
    fn no_error_text_carries_the_password() {
        let errors = [
            AuthError::Http(HttpError::Status { status: 503 }),
            AuthError::Http(HttpError::Transport("connection refused".to_owned())),
            AuthError::Http(HttpError::Limit {
                what: "reply",
                limit: MAX_SERVICE_REPLY,
                got: MAX_SERVICE_REPLY + 1,
            }),
            AuthError::NoResult,
            AuthError::NoToken,
        ];
        for error in errors {
            let displayed = error.to_string();
            let debugged = format!("{error:?}");
            assert!(
                !displayed.contains(SECRET) && !debugged.contains(SECRET),
                "{displayed} / {debugged}"
            );
        }
    }

    /// The reply bound is the crate's own service-reply bound, so a service that
    /// answers an unbounded document is refused with a readout rather than read.
    ///
    /// The error that comes back is the attributed witness: it is this call's own
    /// answer, only `bounded_response_bytes` returns it, and it reports under
    /// `http.response-bytes` on the way out (`ferroan-http`'s `client.rs`). The
    /// counter is corroboration and not proof, because the counter is
    /// process-wide and another test in this binary can refuse the same id inside
    /// the window — which is why the assertion is `>` and not `+ 1`, the form
    /// `crate::experience`'s own bound test takes.
    #[tokio::test]
    async fn an_unbounded_reply_is_refused_and_reported() {
        let before = limit_refusals("http.response-bytes");
        let stub = Stub::start(vec![(200, "x".repeat(MAX_SERVICE_REPLY + 1))]).await;
        let client = AuthClient::new(&stub.base);
        match client.authenticate(principal(), SECRET, 30).await {
            Err(AuthError::Http(HttpError::Limit { what, limit, got })) => {
                assert_eq!(what, "reply", "the refusal names what crossed the cap");
                assert_eq!(
                    limit, MAX_SERVICE_REPLY,
                    "the cap that bound the read is the crate's service-reply bound"
                );
                assert!(got > limit, "the observed size is past the cap: {got}");
            }
            other => panic!("an unbounded reply is refused, not answered: {other:?}"),
        }
        let after = limit_refusals("http.response-bytes");
        assert!(
            after > before,
            "the refusal reported itself under http.response-bytes: {before} before, \
             {after} after"
        );
    }

    /// The wait parks the caller's task and leaves the runtime running, which is
    /// the whole of "how the remote-admin path waits for a service without
    /// blocking the region frame": the listener's task and the frame's thread are
    /// both free while one call is in flight.
    ///
    /// The runtime here is the current-thread one `#[tokio::test]` builds, so a
    /// synchronous read of the service would not merely be slow, it would starve
    /// the ticker below and the count would stay at zero. The tick bound is five
    /// against a 500 ms hold at 5 ms intervals, which is an order of magnitude
    /// below what the run actually reports, so a loaded host reddens nothing.
    #[tokio::test]
    async fn the_wait_parks_the_call_and_leaves_the_runtime_running() {
        let slow = Stub::start_after(
            Duration::from_millis(500),
            vec![(200, success_with_token())],
        )
        .await;
        let client = AuthClient::new(&slow.base);
        let ticks = std::sync::Arc::new(std::sync::Mutex::new(0usize));
        let counted = std::sync::Arc::clone(&ticks);
        let ticker = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(5)).await;
                *counted.lock().expect("the ticker") += 1;
            }
        });

        let answer = client.authenticate(principal(), SECRET, 30).await;
        ticker.abort();

        assert!(
            answer.is_ok(),
            "a service that answers inside the deadline still answers: {answer:?}"
        );
        let ran = *ticks.lock().expect("the ticker");
        assert!(
            ran > 5,
            "the runtime ran other work while the call was parked: {ran} ticks"
        );
    }

    /// Count the refusals one limit id has reported. The diag metrics are a
    /// process-wide counter, so a test snapshots the count before and after.
    fn limit_refusals(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }
}
