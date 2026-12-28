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
//! 70. The pin's shipped region config points it at the grid's **private**
//! port. Every ini named in this paragraph is under the pin's
//! `Source/OpenSim.Server.RegionServer/AppData/`:
//! `config-include/GridCommon.ini.example` 176-180 sets
//! `AuthenticationServerURI = "${Const|PrivURL}:${Const|PrivatePort}"`, and
//! `RegionServer.ini.example` 70, 56 and 77 expand that to
//! `http://<host>:8003`. The value carries its own scheme. Nothing here reads
//! the public login port, and nothing here falls back to one when the key is
//! absent: an absent or empty key means no client, which is what a standalone
//! region gets, because the shipped `config-include/Standalone.ini` 63-64
//! fills the section with `LocalServiceModule` and no URI, and line 11 names
//! the local connector, so the remote one never runs on that grid.
//!
//! The pin's base connector throws on both faces — a missing section at
//! 63-68 and an absent or empty URI at 73-77 — but it only runs once
//! `[Modules] AuthenticationServices` has named it (58-65), and the module
//! that loads it answers one face of the two itself: a missing section is
//! logged at 69 and returned from at 70 with `m_Enabled` still false, while an
//! empty URI is not answered there, because the module sets `m_Enabled` at 73
//! and delegates at 75 and the base throws at 76. Ferroan refuses nothing on
//! either face, reading the key the way it reads the region's other optional
//! service URIs through `crate::config`'s `optional_uri`, which answers an
//! empty string for an absent or empty cell and refuses only a malformed one:
//! a stock standalone ini carries no URI, and refusing there would break the
//! one configuration the shipped files actually ship.
//!
//! # The two calls
//!
//! `IAuthenticationService` (59-122) declares `Authenticate` twice (67-68),
//! `Verify` (78), `Release` (87), `SetPassword` (98), `GetAuthInfo` (100) and
//! `SetAuthInfo` (102). A region's remote client offers two of them, and the
//! two are not symmetric:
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
//! configuration does both: `LocalAuthenticationServiceConnector` answers
//! `string.Empty` from both `Authenticate` overloads, "Not implemented at the
//! regions" (139-150), and delegates `SetPassword` to the store it holds
//! (162-165). Ferroan's region holds no local authentication store to delegate
//! to, so it carries the remote shape and the asymmetry with it;
//! [D-Q694b](../../../docs/decisions/D-Q694b-the-region-auth-client-offers-the-pins-asymmetry.md)
//! records the decision and [docs/found/Q694b.md](../../../docs/found/Q694b.md)
//! the readings. P5.76a3's own list of the six region clients it needs names
//! `setpassword` among them (TASKS.md 973); this is the client that answers it,
//! and the answer is the pin's.
//!
//! `Verify` (112-133) and `Release` (135-153) are the connector's other two
//! wire calls and this module does not carry them: no remote-admin body reaches
//! them, and a later row that ports one adds it here rather than growing a
//! second client.
//!
//! # The deadline and the reply bound
//!
//! The connector calls `SynchronousRestFormsRequester.MakeRequest` with four
//! arguments (99-101), which is the overload at `WebUtil.cs` 1315-1319: it
//! forwards `timeoutsecs: -1` to the signature at 1227-1228, whose own default
//! is the same `-1`, and `GetNewGlobalHttpClient` turns that into
//! `timeout > 0 ? timeout : 30000` at 297, inside the client construction at
//! 295-299 — a 30 second whole-call deadline that is an accident of a default
//! and not a configuration key. There is no retry, no backoff and no circuit
//! breaker in the path (1288-1292 rethrows), and the reply buffer's own cap in
//! that same construction is 250 MiB (298). [`AUTH_CALL_TIMEOUT`] is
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
//! process-wide `m_requestLock` (`RemoteAdminPlugin.cs` 54) across all three
//! remote-admin bodies that reach the authentication service, so a slow service
//! stalls every other remote-admin method behind it: 1501 wraps
//! `XmlRpcAuthenticateUserMethod` and the `Authenticate` at 1567 that can hang
//! for the whole deadline, while 1172 and 1353 wrap `CreateUser`'s and
//! `ChangeUserPassword`'s `SetPassword` (2587 and 2648), which at this pin
//! answers `false` without a socket (155-159) and so cannot hang today.
//! Ferroan starts no lock, no task and no thread per call, and a slow call
//! parks one listener task. And the pin dumps the outgoing form at
//! `WebUtil.cs` 1269-1270 whenever `DebugLevel >= 5`, truncated to 200
//! characters, so the plaintext password is in a log line for any password
//! inside those 200; Ferroan's client logs nothing on any path, and the tests
//! below capture every line a call writes to prove it.
//!
//! # The password
//!
//! No variant of [`AuthError`] carries a request body, a reply document or a
//! password: [`HttpError`]'s own text is scrubbed of URL userinfo and capped
//! (`ferroan_http`'s `scrub`), its status variant carries the final status code
//! alone, and the two Ferroan variants carry a fixed sentence. `set_password`
//! never puts the password on the wire at all. The tests capture the log while
//! each error path runs and read the password out of every error's `Display`
//! and `Debug`, and `no_error_text_carries_the_password` drives all seven
//! faces the client can answer through a call that really carried the password
//! and requires each stubbed call's posted form to carry it too, so neither
//! half of that sentence can hold on a literal or on a call that sent nothing.

use std::time::Duration;

use ferroan_http::{Field, FieldMap, FormOptions, HttpError, post_form_with};
use uuid::Uuid;

use crate::grid::MAX_SERVICE_REPLY;

/// One authentication call's deadline: the 30 seconds the pin's four-argument
/// `MakeRequest` reaches through `WebUtil.cs` 297's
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
    /// ini carries no slash, no case in the recording posts one, and
    /// [docs/found/Q694b.md](../../../docs/found/Q694b.md) records that face as
    /// unmeasured and left open rather than normalised.
    ///
    /// "Verbatim" is about the slash and not about whitespace. The pin's ini
    /// parser trims the spaces around a cell's value and keeps a trailing
    /// slash, so a file carrying `  http://host:8003  ` reaches the connector as
    /// `http://host:8003`; the recording's `config_from_file` block is that
    /// witness, taken through the compiled pin on the route
    /// `ConfigurationLoader.cs` 307 uses. [`crate::config`]'s `optional_uri`
    /// trims the same whitespace, so the two agree on the route a grid owner
    /// takes and this constructor adds no normalisation of its own.
    pub fn new(uri: &str) -> Self {
        Self {
            uri: uri.to_owned(),
        }
    }

    /// The configured `[AuthenticationService] AuthenticationServerURI`.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// `IAuthenticationService.Authenticate` (`IAuthenticationService.cs` 67),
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
    /// indistinguishable from a refusal to `String.IsNullOrEmpty`
    /// (`RemoteAdminPlugin.cs` 1568) —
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

    /// The principal a region posts. The pin's own caller does not parse one out
    /// of the request: `XmlRpcAuthenticateUserMethod` looks the account up by
    /// name (`RemoteAdminPlugin.cs` 1526) and posts its `PrincipalID` (1567),
    /// and the service parses that cell back with `UUID.TryParse`
    /// (`AuthenticationServerPostHandler.cs` 121).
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

    /// A loopback URL with nothing listening on it, and the socket that keeps it
    /// so.
    ///
    /// Two tests here ask for a service that is not there. The missing-service
    /// face is the one with no stub, so the only way to ask for it is a number
    /// nobody listens on, and that number used to be a bind of port 0 whose
    /// socket was dropped — port 0 on every test, on the reasoning that keeps
    /// the stubs apart. It does not keep two draws apart: an operating system
    /// offers a dropped number to the next bind, and a run of this binary runs its
    /// tests at the same time (#297's race, and a loaded host makes it common).
    ///
    /// It goes wrong from either end. A stub of another test can be given the
    /// drawn number, so the connect succeeds and the missing-service face reads
    /// whatever that stranger answers instead of the transport text of a connect
    /// nothing accepted. And a stub of this test can be given a number another
    /// test had drawn and dropped, so the client of that test connects here and
    /// a stub owed one request keeps two.
    ///
    /// Holding the socket closes both doors. A socket that bound and never
    /// listens answers a connect with a refusal, and no bind is given the number
    /// while it is held.
    ///
    /// [`probe_refusal`] asks this host what a connect to the held number is
    /// answered with, and the draw acts on the answer rather than on the
    /// silence: **stops** where the host answers with something other than a
    /// refusal, because an answer means something else holds the number and
    /// listens on it, and **draws again** where the host has not answered inside
    /// its waits, because the client this test points at the URL is about to make
    /// the same connect to the same endpoint, and a number this host has just
    /// refused to answer is a number whose refusal has not been seen.
    ///
    /// A number the host has not refused is not handed out **held**: its holder
    /// goes with it and a fresh number is drawn, which is not #297's race,
    /// because no connect of this test draws on a number nothing of this test's
    /// uses, so a stranger taking it cannot answer for the refusal the test asks
    /// for. Handing one out held anyway left the exchange dependent on the host
    /// refusing after all, and the two tests then read whatever the silent
    /// endpoint gave them at their own deadlines rather than the transport text
    /// of a connect nothing accepted.
    ///
    /// A host that refuses **nothing** it is asked about is not one the draw
    /// stops on, because holding is what makes such a number unrefusable: a
    /// socket bound and never listened on is not a closed port on every host,
    /// and TASKS.md's R41 row records macOS as one, where that row's own connect
    /// timed out while a port with nothing bound was refused on Linux, macOS and
    /// Windows alike. So once the draws are exhausted the number comes back with
    /// **nothing holding it** — the shape this family used before the port was
    /// held, and the one that row records as refused on all three. The window
    /// that leaves is a stranger taking the number between the drop and the
    /// test's connect: #297's race, and the one no held socket can close on a
    /// host that will not refuse it.
    ///
    /// The caller keeps the holder, which is `None` on that path, to the end of
    /// its test, past every connect that draws on the URL.
    fn closed_upstream() -> (String, Option<tokio::net::TcpSocket>) {
        closed_upstream_where(probe_refusal)
    }

    /// The draw with what the host answers supplied, so that both paths that
    /// hand a number out are proved and not only the first: the number handed
    /// out held, and the number handed out with nothing holding it.
    /// [`closed_upstream`] is this with [`probe_refusal`], which on every host
    /// CI runs per pull request refuses at once and so never reaches the second.
    fn closed_upstream_where(
        refused: impl Fn(std::net::SocketAddr) -> bool,
    ) -> (String, Option<tokio::net::TcpSocket>) {
        for _ in 0..32 {
            let socket = tokio::net::TcpSocket::new_v4().expect("a loopback socket");
            socket
                .bind("127.0.0.1:0".parse().expect("a loopback address"))
                .expect("a bound port");
            let address = socket.local_addr().expect("the bound address");
            if refused(address) {
                return (format!("http://{address}"), Some(socket));
            }
            // Not handed out held, and the holder goes with it: nothing of this
            // test's draws on a number this host did not refuse.
            drop(socket);
        }
        // The host refused none of them, so holding is what keeps a number from
        // being refused on it, and the draw gives the holder up rather than hand
        // out an endpoint its own connect would run out of time on.
        let socket = tokio::net::TcpSocket::new_v4().expect("a loopback socket");
        socket
            .bind("127.0.0.1:0".parse().expect("a loopback address"))
            .expect("a bound port");
        let address = socket.local_addr().expect("the bound address");
        drop(socket);
        (format!("http://{address}"), None)
    }

    /// How many times a connect that has not answered inside its wait is asked
    /// again before the draw stops asking. The first connect to a number this
    /// process has just bound can be spent on the bind still being seen by the
    /// host, so one unanswered probe is not yet an answer, and a host that has
    /// still not answered by the last one is one this helper will not hand out
    /// held: the draw takes a fresh number, and a host that will not refuse any
    /// of them is given a number nothing holds.
    const PROBE_ATTEMPTS: usize = 3;

    /// Ask this host what a connect to `address` is answered with: `true` where
    /// it refused, which is the answer this family's tests are asked to end on,
    /// and `false` where it had not answered inside its waits.
    ///
    /// A refusal comes back at once from the loopback. The wait is short and is
    /// only ever spent on a host that does not answer at once; it is not a bound
    /// on anything that comes from outside.
    ///
    /// A host that answers otherwise is not worked around. Something else holds
    /// the number and may be listening on it, so the draw fails here and names
    /// the address and the answer instead. A host that does not answer at all is
    /// `false`, and its caller draws a fresh number rather than handing out an
    /// endpoint it has watched fail to answer: the connect the test's client
    /// makes is the same connect, and a number that has not refused once is not
    /// a number whose refusal is on offer. A host that answers that way to every
    /// draw is one whose holder is given up, because on it holding is what keeps
    /// the number from being refused.
    fn probe_refusal(address: std::net::SocketAddr) -> bool {
        let wait = Duration::from_secs(1);
        for attempt in 1..=PROBE_ATTEMPTS {
            match std::net::TcpStream::connect_timeout(&address, wait) {
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => return true,
                Err(error) if error.kind() == std::io::ErrorKind::TimedOut => continue,
                answered => panic!(
                    "the closed port {address} was answered with {answered:?} on probe \
                     attempt {attempt} of {PROBE_ATTEMPTS}, so something other than a held \
                     socket answers a connect to a number this process bound, and the draw \
                     will not hand out a number it cannot reserve"
                ),
            }
        }
        false
    }

    /// A host that refuses none of the numbers it is asked about is not stopped:
    /// it is given a number with nothing holding it, because holding is what
    /// makes such a number unrefusable, and the unheld number is the shape
    /// TASKS.md's R41 row records as refused on every platform.
    #[test]
    fn a_host_that_refuses_nothing_is_given_a_number_nothing_holds() {
        let asked = std::sync::Mutex::new(Vec::new());
        let (url, hold) = closed_upstream_where(|candidate| {
            asked
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(candidate);
            false
        });
        assert_eq!(
            asked
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .len(),
            32,
            "the draw gave the holder up before it ran out of numbers"
        );
        assert!(
            hold.is_none(),
            "a host that refuses none was given a number something holds"
        );
        // Free, which is what the fallback promises and what makes the number a
        // refused one where a held socket draws silence. Given up at once, so
        // this proof is not the number's next holder.
        let port = url
            .strip_prefix("http://127.0.0.1:")
            .expect("the URL is a loopback address and a port");
        let free = std::net::TcpListener::bind(format!("127.0.0.1:{port}"))
            .expect("the number the fallback handed out is not free");
        drop(free);
    }

    /// The URL handed out names the number this host refused, and a number it did
    /// not refuse is passed over for a fresh draw and not given out.
    #[test]
    fn the_draw_passes_over_a_number_the_host_did_not_refuse() {
        let asked = std::sync::Mutex::new(Vec::new());
        let (url, hold) = closed_upstream_where(|candidate| {
            let mut asked = asked.lock().unwrap_or_else(|poison| poison.into_inner());
            asked.push(candidate);
            asked.len() > 1
        });
        let asked = asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(asked.len(), 2, "the silent number was asked for again");
        assert_eq!(
            url,
            format!("http://{}", asked[1]),
            "the URL is not the refused one"
        );
        let error = std::net::TcpStream::connect(asked[1]).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::ConnectionRefused);
        drop(hold);
    }

    /// A one-path stub that answers what a queue hands it and keeps every
    /// request it took. Port 0 on every test, and the listener it bound stays
    /// with the task that serves it, so the number it drew is not released
    /// while that task runs.
    ///
    /// That does not keep two *draws* apart. A test which binds port 0 and
    /// drops the socket hands its number to the next bind, and this stub can be
    /// given one: [`closed_upstream`] holds against both ends of that.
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
            Self::start_raw(
                delay,
                replies
                    .into_iter()
                    .map(|(status, text)| (status, text.into_bytes()))
                    .collect(),
            )
            .await
        }

        /// The same stub answering raw reply bytes, which is the only way to
        /// force a reply that is not utf-8: a `String` cannot hold one, and
        /// `ferroan_http` refuses those bytes before its parse runs, so the
        /// face is reachable only from here.
        async fn start_raw(delay: Duration, replies: Vec<(u16, Vec<u8>)>) -> Self {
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
                        let (status, bytes) = {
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
                            axum::body::Body::from(bytes),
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
    /// The literals below are this file's own, and the tests at the end of this
    /// module replay
    /// `fixtures/remote-admin/auth-service.json` — written by
    /// `tools/remote-admin-oracle` from the compiled
    /// `AuthenticationServicesConnector` at Pin10 — against this same client, so
    /// a field the builder invents or drops reddens there rather than here.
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
        // Not one Ferroan line at TRACE, the finest level this capture is set to,
        // so no Ferroan line can hide above it. The pin's own outgoing-form dump
        // is gated on a different counter, `WebUtil.DebugLevel`
        // (`WebUtil.cs` 1269-1270 at `>= 5`, truncated to `MaxRequestDiagLength`,
        // 200 characters, declared at 129 and applied at 561-570), and so puts
        // the plaintext password in a log line for any password inside those 200
        // characters. Ferroan does not carry that dump over, and this assertion is
        // what reddens if it ever does.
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

    /// A reply whose `Result` is not `Success` is the pin's empty string, and a
    /// reply that is not XML at all is the pin's key-not-found. The two are
    /// different answers, and the recording's `answers` block carries one case
    /// of each (`<Result>Failure</Result>` and a reply that is not well-formed
    /// XML); the literals this test posts are this file's own, and the replay
    /// test at the end of the module is the one that compares against the
    /// recording's bytes.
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
        // connect fails, which is the throw at WebUtil.cs 1288-1292. The holder
        // is kept to the end of the test, past the connect and past the stub
        // started below it, so neither can be given the number.
        let (closed, _hold) = closed_upstream();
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

    /// Which face of the client an error is, one word per error it can answer.
    /// The match is exhaustive over [`AuthError`], so a variant added without a
    /// face here does not compile and cannot slip past the test below. The last
    /// three arms are not reachable from this client — the posted form is four
    /// short fields and nothing here parses LLSD — and are present only to keep
    /// that exhaustiveness.
    fn face(error: &AuthError) -> &'static str {
        match error {
            AuthError::Http(HttpError::Transport(_)) => "transport",
            AuthError::Http(HttpError::Status { .. }) => "status",
            // The bound's own name, so a refusal says which bound it hit and
            // not merely that one was hit.
            AuthError::Http(HttpError::Limit { what, .. }) => what,
            AuthError::Http(HttpError::Xml(_)) => "not utf-8",
            AuthError::Http(HttpError::Query(_)) => "query",
            AuthError::Http(HttpError::Unsupported(_)) => "unsupported media type",
            AuthError::Http(HttpError::Llsd(_)) => "llsd",
            AuthError::NoResult => "no result cell",
            AuthError::NoToken => "no token cell",
        }
    }

    /// Assert an error the client answered carries the password nowhere, in
    /// `Display` or in `Debug`.
    fn no_password_in(error: &AuthError, label: &str) {
        let shown = format!("{error} {error:?}");
        assert!(
            !shown.contains(SECRET),
            "{label}: the error carries the password: {shown}"
        );
    }

    /// No error the client answers carries the password, in `Display` or in
    /// `Debug`, and every face is a call that really carried [`SECRET`] rather
    /// than an error built beside the assertion.
    ///
    /// Seven faces, seven causes: a port nothing listens on, a 503, a reply
    /// past [`MAX_SERVICE_REPLY`], a reply that is not utf-8, a reply nested
    /// past the depth bound, a reply with no `Result` cell and a `Success`
    /// reply with no `Token` cell. Each is matched to the face the production
    /// call returned, so a face that stops being reachable reddens here instead
    /// of quietly widening another face's assertion, and [`face`] is exhaustive
    /// so an eighth cannot be added unwitnessed.
    ///
    /// **The two guards against vacuity point in opposite directions.** An
    /// error built from a literal proves nothing, because a literal that does
    /// not contain [`SECRET`] satisfies the assertion for any `Display` and
    /// `Debug` and the test could not fail; and neither does a call whose
    /// password never reached the service, which leaves the error text with
    /// nothing to leak. So every face is driven through
    /// [`AuthClient::authenticate`] with [`SECRET`] as its password, and every
    /// stubbed face's recorded posted form is required to carry it. The body is
    /// measured and not printed on failure, because printing it would put the
    /// password in the test's own output.
    ///
    /// The missing-service face is the one with no stub, so nothing records its
    /// body; what it witnesses is the transport text `ferroan_http`'s `scrub`
    /// answers from a driver's own error. The log capture is the same one
    /// `a_missing_slow_or_refusing_service_throws_and_logs_no_password` takes,
    /// over all seven faces: a password in no line at `TRACE`, ours or a
    /// dependency's.
    #[tokio::test]
    async fn no_error_text_carries_the_password() {
        // The service that is not there, drawn before any stub of this test so
        // that the stubs below cannot be given a number this test had already
        // dropped. The holder is kept to the end of the test.
        let (closed, _hold) = closed_upstream();
        // Seventy levels of nesting against a depth bound of 64, well formed
        // and well inside the reply bound, so the refusal is the parse's own
        // and not the reader's. The nesting is `type="List"` at every level
        // because that is the only element the counter advances for
        // (`ferroan_http`'s `xml.rs` 539-543): seventy plain `<a>` elements
        // inside a `ServerResponse` parse as one cell and answer the missing
        // `Result` face instead, so they never reach this one.
        let deep = format!(
            "<ServerResponse>{}{}</ServerResponse>",
            "<a type=\"List\">".repeat(70),
            "</a>".repeat(70)
        );
        // A label the assertions name the case by, the reply that forces the
        // face, and the face the call must answer.
        type Case = (&'static str, (u16, Vec<u8>), &'static str);
        let cases: Vec<Case> = vec![
            ("a service that answers 503", (503, Vec::new()), "status"),
            (
                "a service that answers a reply past the bound",
                (200, vec![b'x'; MAX_SERVICE_REPLY + 1]),
                "reply",
            ),
            (
                "a service that answers a reply that is not utf-8",
                (200, vec![0xff, 0xfe, 0xfd, 0xfc]),
                "not utf-8",
            ),
            (
                "a service that answers a reply nested past the depth bound",
                (200, deep.into_bytes()),
                "xml depth",
            ),
            (
                "a service that answers a reply with no Result cell",
                (
                    200,
                    format!(
                        "<ServerResponse>\n  <Token>{}</Token>\n</ServerResponse>",
                        token()
                    )
                    .into_bytes(),
                ),
                "no result cell",
            ),
            (
                "a service that answers Success with no Token cell",
                (
                    200,
                    "<ServerResponse>\n  <Result>Success</Result>\n</ServerResponse>"
                        .as_bytes()
                        .to_vec(),
                ),
                "no token cell",
            ),
        ];

        let logs = captured_logs(|| async {
            let missing = AuthClient::new(&closed)
                .authenticate(principal(), SECRET, 30)
                .await
                .expect_err("a service that is not there is not an answer");
            assert_eq!(
                face(&missing),
                "transport",
                "a service that is not there is the transport face"
            );
            no_password_in(&missing, "a service that is not there");

            for (label, reply, expected) in cases {
                let stub = Stub::start_raw(Duration::ZERO, vec![reply]).await;
                let error = AuthClient::new(&stub.base)
                    .authenticate(principal(), SECRET, 30)
                    .await
                    .expect_err(&format!("{label} is not an answer"));
                assert_eq!(face(&error), expected, "{label} answers its own face");
                no_password_in(&error, label);
                let requests = stub.requests();
                assert_eq!(requests.len(), 1, "{label} took one request");
                let body = &requests[0].body;
                assert!(
                    body.contains(SECRET),
                    "{label}: the call never put the password on the wire, so \
                     its error text proves nothing; the posted form was {} bytes",
                    body.len()
                );
            }
        })
        .await;

        assert_eq!(
            ferroan_lines(&logs),
            Vec::<String>::new(),
            "the client logs nothing on any error path: {logs}"
        );
        assert!(
            !logs.contains(SECRET),
            "the password is in no captured line, ours or a dependency's: {logs}"
        );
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

    // ---- the recording, replayed ------------------------------------------------
    //
    // Every expectation the tests below make is read off
    // `fixtures/remote-admin/auth-service.json`, written by
    // `tools/remote-admin-oracle` from the compiled
    // `AuthenticationServicesConnector` at Pin10. None of them is decoded from
    // a reply this module produced, and none comes from the builder above: the
    // recording is what makes a field this module invents or drop redden.

    /// The compiled pin's recording of this client.
    const RECORDING: &str = include_str!("../../../fixtures/remote-admin/auth-service.json");

    /// One ini case, as the recording keeps it. The two lists differ in how the
    /// cells were loaded and not in what they record, so one shape reads both:
    /// `config` set them through Nini's `Set`, `config_from_file` wrote them to
    /// a real ini and loaded it the way `ConfigurationLoader.cs` 307 does.
    #[derive(Debug, serde::Deserialize)]
    struct RecordedConfig {
        label: String,
        built: bool,
        server_uri: Option<String>,
        error: Option<String>,
        logs: Vec<RecordedLog>,
        /// The ini text the recording wrote, on the `config_from_file` cases
        /// only.
        #[serde(default)]
        file: Option<String>,
        /// The section and the cells, on the `config` cases only.
        #[serde(default)]
        section: Option<String>,
        #[serde(default)]
        cells: Vec<(String, String)>,
    }

    /// A log line the pin's connector wrote for one case.
    #[derive(Debug, serde::Deserialize)]
    struct RecordedLog {
        level: String,
        text: String,
    }

    /// The pin's two constructors and what each leaves in `m_ServerURI`.
    #[derive(Debug, serde::Deserialize)]
    struct RecordedUri {
        uri: String,
        server_uri: String,
    }

    #[derive(Debug, serde::Deserialize)]
    struct Recorded {
        revision: String,
        section: String,
        key: String,
        principal: String,
        lifetime: i32,
        password: String,
        config: Vec<RecordedConfig>,
        config_from_file: Vec<RecordedConfig>,
        string_constructor: RecordedUri,
        wire: RecordedWire,
    }

    #[derive(Debug, serde::Deserialize)]
    struct RecordedWire {
        path: String,
        content_type: String,
        body: String,
        set_password: RecordedSetPassword,
        answers: Vec<RecordedAnswer>,
    }

    #[derive(Debug, serde::Deserialize)]
    struct RecordedSetPassword {
        answer: bool,
        posts: usize,
        logs: Vec<RecordedLog>,
    }

    #[derive(Debug, serde::Deserialize)]
    struct RecordedAnswer {
        label: String,
        reply: String,
        posts: usize,
        answer: Option<String>,
        throws: Option<String>,
        logs: Vec<RecordedLog>,
    }

    fn recording() -> Recorded {
        serde_json::from_str(RECORDING).expect("the auth-service fixture")
    }

    /// The recording is the compiled pin's, at the revision this row names, and
    /// it carries the section and key the region reads.
    #[test]
    fn the_recording_is_at_the_pin_and_names_the_section_and_key() {
        let recorded = recording();
        assert_eq!(
            recorded.revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording is not at the pin"
        );
        assert_eq!(recorded.section, "AuthenticationService");
        assert_eq!(recorded.key, "AuthenticationServerURI");
        assert_eq!(recorded.lifetime, 30);
        assert!(!recorded.config.is_empty() && !recorded.config_from_file.is_empty());
        assert_eq!(recorded.wire.answers.len(), 5);
    }

    /// The region's own config read over every ini case the recording carries on
    /// the route a grid owner's file takes. Where the pin builds a connector,
    /// Ferroan reads the same text to the same URI; where the pin refuses, the
    /// recording's refusals are covered below and Ferroan carries no client.
    #[test]
    fn the_region_reads_the_section_and_key_the_pin_reads() {
        let recorded = recording();
        let regions = regions_config();
        for case in &recorded.config_from_file {
            let server = server_config(&case.file.clone().expect("a file case carries its text"));
            let config = crate::config::RegionConfig::from_configs(&server, &regions)
                .expect("a configuration the pin reads");
            assert_eq!(
                config.authentication_server_uri,
                case.server_uri.clone().expect("a built case carries a URI"),
                "{}",
                case.label
            );
            assert!(case.built, "{}: the pin built a connector", case.label);
        }
    }

    /// The three ways the pin refuses, and what Ferroan does instead: it carries
    /// no client and starts the region. Only one of the three is the region's
    /// own — the missing section, which the module that would have loaded the
    /// connector logs at 69 and returns from at 70 rather than throwing
    /// (`RemoteAuthenticationServiceConnector.cs` 66-71); the absent key and
    /// the empty one reach the base, which throws at 76. Ferroan refuses
    /// neither, so all three answers are the same here.
    #[test]
    fn a_region_the_pin_refuses_gets_no_client_and_still_starts() {
        let recorded = recording();
        let regions = regions_config();
        let refusals: Vec<&RecordedConfig> =
            recorded.config.iter().filter(|case| !case.built).collect();
        assert_eq!(refusals.len(), 3, "the recording carries three refusals");
        for case in refusals {
            let mut text = String::new();
            if let Some(section) = &case.section {
                text.push_str(&format!("[{section}]\n"));
                for (key, value) in &case.cells {
                    text.push_str(&format!("    {key} = {value}\n"));
                }
            }
            let server = server_config(&text);
            let config = crate::config::RegionConfig::from_configs(&server, &regions)
                .expect("a configuration the pin reads");
            assert!(
                config.authentication_server_uri.is_empty(),
                "{}: Ferroan carries no client rather than refusing the region",
                case.label
            );
            assert!(
                case.error
                    .as_deref()
                    .is_some_and(|error| error.ends_with("Authentication connector init error")),
                "{}: the pin's own exception",
                case.label
            );
            assert_eq!(
                case.logs.len(),
                1,
                "{}: one line before the throw",
                case.label
            );
            assert_eq!(case.logs[0].level, "Error", "{}: at Error", case.label);
            assert!(
                !case.logs[0].text.contains(&recorded.password),
                "{}: the refusal's log line carries the password",
                case.label
            );
        }
    }

    /// The two normalisation routes and the one Ferroan took. The pin's ini
    /// parser trims the spaces around a cell's value and keeps a trailing slash;
    /// the pin's `(string)` constructor is the only place that trims a slash,
    /// and the region's route is `Initialise`, which does not.
    #[test]
    fn the_parser_trims_and_the_region_s_route_keeps_the_slash() {
        let recorded = recording();
        let padded = recorded
            .config
            .iter()
            .find(|case| {
                case.server_uri
                    .as_deref()
                    .is_some_and(|uri| uri != uri.trim())
            })
            .expect("the recording carries a padded cell");
        assert_eq!(
            padded.server_uri.as_deref(),
            Some("  http://127.0.0.1:9000  "),
            "the cell set through Nini's Set keeps its spaces, because Set bypasses the parser"
        );
        let from_file = recorded
            .config_from_file
            .iter()
            .find(|case| {
                case.file
                    .as_deref()
                    .is_some_and(|file| file.contains("  http://127.0.0.1:9000  "))
            })
            .expect("the recording carries the same cell in a file");
        assert_eq!(
            from_file.server_uri.as_deref(),
            Some("http://127.0.0.1:9000"),
            "the parser trims it, and that is the route Ferroan's Config::parse takes"
        );
        let slash = recorded
            .config_from_file
            .iter()
            .find(|case| case.server_uri.as_deref() == Some("http://127.0.0.1:9000/"))
            .expect("the recording carries a trailing slash");
        assert!(slash.built, "{}", slash.label);
        assert!(
            recorded.string_constructor.uri.ends_with('/'),
            "the constructor's argument carries a slash"
        );
        assert!(
            !recorded.string_constructor.server_uri.ends_with('/'),
            "the constructor trims it and Initialise does not, so Ferroan carries Initialise"
        );
        assert_eq!(
            AuthClient::new("http://127.0.0.1:9000/").uri(),
            "http://127.0.0.1:9000/",
            "the slash reaches the client, as it reaches the pin's m_ServerURI"
        );
    }

    /// The endpoint and the form, byte for byte, including the field order the
    /// pin's dictionary enumeration wrote.
    #[tokio::test]
    async fn the_posted_form_is_the_recording_s_byte_for_byte() {
        let recorded = recording();
        let principal = Uuid::parse_str(&recorded.principal).expect("the recorded principal");
        let stub = Stub::start(vec![(200, recorded.wire.answers[0].reply.clone())]).await;
        let client = AuthClient::new(&stub.base);
        let answer = client
            .authenticate(principal, &recorded.password, recorded.lifetime)
            .await
            .expect("the pin answered this reply");
        assert_eq!(
            answer.as_deref(),
            recorded.wire.answers[0].answer.as_deref(),
            "{}",
            recorded.wire.answers[0].label
        );
        let requests = stub.requests();
        assert_eq!(requests.len(), 1, "one call posts once");
        assert_eq!(requests[0].path, recorded.wire.path);
        assert_eq!(requests[0].content_type, recorded.wire.content_type);
        assert_eq!(requests[0].body, recorded.wire.body);
    }

    /// Every reply the recording feeds the compiled connector and the answer
    /// each gives. The recording's `throws` is one exception type for all three
    /// faces it covers; Ferroan names which cell was missing, and
    /// [D-Q694b](../../../docs/decisions/D-Q694b-the-region-auth-client-offers-the-pins-asymmetry.md)
    /// records the split, because the recording cannot tell them apart.
    #[tokio::test]
    async fn every_recorded_reply_answers_what_the_pin_answered() {
        let recorded = recording();
        let principal = Uuid::parse_str(&recorded.principal).expect("the recorded principal");
        let replies: Vec<(u16, String)> = recorded
            .wire
            .answers
            .iter()
            .map(|answer| (200u16, answer.reply.clone()))
            .collect();
        let stub = Stub::start(replies).await;
        let client = AuthClient::new(&stub.base);

        let logs = captured_logs(|| async {
            for expected in &recorded.wire.answers {
                let answer = client
                    .authenticate(principal, &recorded.password, recorded.lifetime)
                    .await;
                match (expected.answer.as_deref(), expected.throws.as_deref()) {
                    (Some(text), None) => {
                        let got = answer.unwrap_or_else(|error| {
                            panic!(
                                "{}: the pin answered and Ferroan threw {error}",
                                expected.label
                            )
                        });
                        if text.is_empty() {
                            assert!(
                                got.is_none(),
                                "{}: the pin's String.Empty is Ferroan's None",
                                expected.label
                            );
                        } else {
                            assert_eq!(got.as_deref(), Some(text), "{}", expected.label);
                        }
                    }
                    (None, Some(thrown)) => {
                        let error = match answer {
                            Ok(token) => panic!(
                                "{}: the pin threw {thrown} and Ferroan answered {token:?}",
                                expected.label
                            ),
                            Err(error) => error,
                        };
                        let shown = format!("{error} {error:?}");
                        assert!(
                            !shown.contains(&recorded.password),
                            "{}: the error carries the password: {shown}",
                            expected.label
                        );
                    }
                    (Some(_), Some(_)) => {
                        panic!(
                            "{}: the recording carries both an answer and a throw",
                            expected.label
                        )
                    }
                    (None, None) => panic!("{}: the recording carries neither", expected.label),
                }
            }
        })
        .await;

        let requests = stub.requests();
        assert_eq!(
            requests.len(),
            recorded.wire.answers.len(),
            "one call per reply"
        );
        for (index, expected) in recorded.wire.answers.iter().enumerate() {
            assert_eq!(expected.posts, 1, "{}: the pin posted once", expected.label);
            assert_eq!(
                requests[index].path, recorded.wire.path,
                "{}",
                expected.label
            );
            assert_eq!(
                requests[index].content_type, recorded.wire.content_type,
                "{}",
                expected.label
            );
            assert_eq!(
                requests[index].body, recorded.wire.body,
                "{}: the form is the pin's byte for byte",
                expected.label
            );
            for line in &expected.logs {
                assert!(
                    !line.text.contains(&recorded.password),
                    "{}: the pin's own log line carries the password",
                    expected.label
                );
            }
        }
        for line in logs.lines() {
            assert!(
                !line.contains(&recorded.password),
                "a captured log line carries the password: {line}"
            );
        }
    }

    /// `SetPassword` is the pin's unconditional `false` and opens no socket, so
    /// the recording posts nothing for it and logs nothing.
    #[tokio::test]
    async fn set_password_answers_the_recording_s_false_and_posts_nothing() {
        let recorded = recording();
        let principal = Uuid::parse_str(&recorded.principal).expect("the recorded principal");
        let stub = Stub::start(vec![(200, recorded.wire.answers[0].reply.clone())]).await;
        let client = AuthClient::new(&stub.base);
        let logs = captured_logs(|| async {
            assert_eq!(
                client.set_password(principal, &recorded.password),
                recorded.wire.set_password.answer,
                "the pin's own answer"
            );
        })
        .await;
        assert_eq!(
            recorded.wire.set_password.posts, 0,
            "the recording posted nothing"
        );
        assert!(
            recorded.wire.set_password.logs.is_empty(),
            "and logged nothing"
        );
        assert!(
            stub.requests().is_empty(),
            "Ferroan posted {} times",
            stub.requests().len()
        );
        for line in logs.lines() {
            assert!(
                !line.contains(&recorded.password),
                "a captured log line carries the password: {line}"
            );
        }
    }

    /// The server block `RegionConfig::from_configs` needs beside the recorded
    /// section, which is appended verbatim: `[GridService] GridServerURI` is the
    /// one key it refuses a config without, and the rest is what
    /// `crate::config`'s own tests carry.
    fn server_config(recorded_text: &str) -> ferroan_config::Config {
        ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             {recorded_text}\n[Map]\nGenerateMaptiles=false\n"
        ))
        .expect("the recorded ini")
    }

    /// The one region block, as `crate::config`'s own tests carry it.
    fn regions_config() -> ferroan_config::Config {
        ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .expect("the region block")
    }
}
