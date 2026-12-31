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
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//   Source/OpenSim.Services.Interfaces/IUserAccountService.cs
//   Source/OpenSim.Services.Interfaces/IGridService.cs
//   Source/OpenSim.Services.Interfaces/IGridUserService.cs
//   Source/OpenSim.Services.Interfaces/IAuthenticationService.cs
//   Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs
//   Source/OpenSim.Services.Connectors/GridUser/GridUserServicesConnector.cs
//   Source/OpenSim.Services.Connectors/Authentication/AuthenticationServicesConnector.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/UserAccounts/RemoteUserAccountServiceConnector.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/UserAccounts/UserAccountCache.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Grid/RegionGridServiceConnector.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Grid/RegionInfoCache.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Framework/Util.cs
//   Source/OpenSim.Server.RegionServer/AppData/config-include/Grid.ini
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `admin_update_user` body (P5.76a4, Q694d): `XmlRpcUpdateUserAccountMethod`
//! (`RemoteAdminPlugin.cs` 1345–1459) and the `ChangeUserPassword` helper behind
//! its password step (2637–2663), at Pin10 `7dbaf74dd6`. One name registers to the
//! one method (147), so there is no alias face as the create body has.
//!
//! The flow runs in the pin's order and answers the pin's messages, every one of
//! them from `fixtures/remote-admin/update-user.json`, which
//! `tools/remote-admin-oracle` recorded from the pinned C#: the two names alone,
//! the four faces of the password step, the two the `(string)` cast at 1378
//! refuses, the home written and the home not found, the two coordinates each on
//! its own, the three `Convert.ToUInt32` refuses, the account that is not there,
//! the two names the check at 1358–1360 refuses and the plugin's own password
//! check. The account, grid and grid-user calls are the clients [`crate::grid`]
//! already carries and the password is [`crate::authentication::AuthClient`]'s.
//!
//! # What this body does not do
//!
//! It checks two names and nothing else: `user_password` and the two coordinates
//! are presence tests at 1378–1382, so a request that carries neither is not
//! refused and asks for no password step and no home move, which is the first
//! thing that separates it from [`crate::create_user`]. It has no name-taken face:
//! 1404 looks the name up and 1406–1407 throws when no row holds it, the opposite
//! of the create's. It discards both answers it could act on — the password
//! helper's `false` at 1412 and `SetHome`'s at 1435 — so the reply says success
//! whether the password was set and whether the account was homes. And it writes
//! no home of its own when the grid holds no region at the position: 1432–1433
//! warns and moves on, where the create body falls back to the grid's default
//! regions and then to the scene's own (1203–1205, 2596–2604).
//!
//! `UpdateUserAppearance` at 1442 is Q695's (P5.76c) and writes no reply member,
//! so the update reply is byte-identical without it. The request lock at 1353 is
//! not carried over, as Q694b recorded for every body. Every divergence this row
//! takes is recorded in [docs/found/Q694d.md](../../../docs/found/Q694d.md).

use uuid::Uuid;

use crate::create_region::{NULL_REFERENCE, cast_string, check_strings, convert_to_u32, member};
use crate::remote_admin::{AdminServices, Value};

/// The tracing target the listener and its methods log under.
const LOG: &str = "ferroan::remote-admin";

/// `UUID.Zero.ToString()` (1453), the avatar the catch answers on every throw.
const ZERO_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// `RegionInfoCache.HANDLEMASK` (`RegionInfoCache.cs` 42), the mask a region's
/// handle is stored and looked up under: the low byte of each of the two packed
/// coordinates cleared, so a position anywhere inside a 256 m region names the
/// region that holds it.
const HANDLEMASK: u64 = 0xffff_ff00_ffff_ff00;

/// `RegionInfoCache.HANDLECOORDMASK` (`RegionInfoCache.cs` 43), the mask one
/// coordinate of a looked-up position is reduced by before it is packed
/// (422–424).
const HANDLECOORDMASK: u64 = 0xffff_ff00;

/// `RegionGridServiceConnector.cs` 262–265, the region-info cache read that
/// precedes every grid service call.
///
/// `AddRegion` (144–157) builds a `GridRegion` from the running scene's own
/// `RegionInfo` and caches it through `CacheLocal` (153), which is
/// `AddOrUpdate(rinfo, 100000)` (`RegionInfoCache.cs` 164–167). That keys the
/// entry on `rinfo.RegionHandle & HANDLEMASK` (121) and stores it in
/// `m_byHandler` (136); `RegionHandle` itself is
/// `Util.UIntsToLong(RegionLocX, RegionLocY)` (`IGridService.cs` 496–498), the
/// two base coordinates in metres packed one per 32-bit half — which is exactly
/// what [`crate::config::RegionConfig::handle`] computes from `[RegionInfo]`
/// `Location`, so [`AdminServices::region_handle`] is the same number the pin
/// stored.
///
/// The lookup side rebuilds the key the same way. `TryGet(uint x, uint y)`
/// computes `(x & HANDLECOORDMASK) << 32 | (y & HANDLECOORDMASK)` (422–424) and
/// reads `m_byHandler` (426); the range checks at 433–456 belong to the
/// `m_innerHandles` fallback a 256 m region never populates (507–508 returns
/// when both sizes are under 257), and the scope is not part of the key at all —
/// `Get(scopeID, x, y, out inCache)` (345–349) drops it. So the whole of the
/// cache a Ferroan region must reproduce for this body is the one entry
/// `AddRegion` puts there, and the comparison is against a single `u64`: nothing
/// is allocated from the request, nothing is retained between requests and no
/// size from outside enters it, which is why it adds no bound and no
/// `docs/limits/` row.
///
/// `addToInner` (502–527) is **not** carried over. It indexes the handles inside
/// a region larger than 256 m, and the number of entries it would add is the
/// region's size in metres per 256, squared — a size that comes from the
/// configuration and that nothing in Ferroan bounds, so reproducing it would mean
/// adding a limit and a diagnostic for a cache this body does not read.
/// [docs/found/Q694d.md](../../../docs/found/Q694d.md) records the divergence.
fn home_region(services: &AdminServices, world_x: i32, world_y: i32) -> Option<Uuid> {
    let key = ((world_x as u32 as u64) & HANDLECOORDMASK) << 32
        | (world_y as u32 as u64 & HANDLECOORDMASK);
    (key == services.region_handle & HANDLEMASK).then_some(services.region_id)
}

/// `XmlRpcUpdateUserAccountMethod` (1345–1459), with the `ChangeUserPassword`
/// helper (2637–2663) behind its password step. `members` is the request struct
/// the auth already checked; `thrown` is the reply's member list, which the
/// parameter checks push `accepted` false into before they refuse (2431–2446) and
/// the catch pushes the zero avatar into before it rethrows. `Ok` carries the
/// success members the body pushes at 1444–1445.
pub async fn admin_update_user(
    services: Option<&AdminServices>,
    members: &[(String, Value)],
    thrown: &mut Vec<(String, Value)>,
) -> Result<Vec<(String, Value)>, String> {
    // 1347–1348: the request line and the warning the pin writes on every request
    // that reaches the body, both before the request lock and before the body's
    // try. A request the password check at 227 refuses never reaches them, and a
    // body that throws has already written both.
    tracing::info!(target: LOG, "UpdateUserAccount: new request");
    tracing::warn!(target: LOG, "This method needs update for 0.7");
    match update_user_body(services, members, thrown).await {
        Ok(rows) => Ok(rows),
        // 1451–1455: the catch sets the avatar to the zero id on every throw and
        // rethrows. `invoke` then writes `success` false and the message over the
        // members the body and the checks left, so the zero avatar stands beside
        // them rather than replacing one.
        Err(message) => {
            thrown.push((
                "avatar_uuid".to_owned(),
                Value::String(ZERO_UUID.to_owned()),
            ));
            Err(message)
        }
    }
}

/// The body the request lock wraps (1355–1457): the checks, the conversions, the
/// account, the password step, the home move and the success members. Every `Err`
/// here is an exception the pin's catch at 1451 answers with the zero avatar.
async fn update_user_body(
    services: Option<&AdminServices>,
    members: &[(String, Value)],
    thrown: &mut Vec<(String, Value)>,
) -> Result<Vec<(String, Value)>, String> {
    // 1358–1360: the two names, in the order the array lists them, and the only
    // two this body checks. There is no `CheckIntegerParams` call here at all, so
    // a request carrying neither a password nor a coordinate is not refused.
    let checked = check_strings(members, thrown, &["user_firstname", "user_lastname"])?;
    let [first, last] = <[&str; 2]>::try_from(checked)
        .map_err(|_| "internal: the checked strings do not match the names asked")?;
    // 1366 and 1378: the password, `String.Empty` while the request carries no
    // `user_password`, the member's text when it does, and the cast fault for a value
    // that is neither text nor nil. The nil the cast boxes as null, and so does the
    // empty member: the deserializer answers the nil a `<nil/>` boxes as for an
    // `<string></string>` whose text it captured none of (`remote_admin.rs`
    // 4486-4489), which is what `update-user.json`'s two cases record and what makes
    // them answer alike. Both collapse into `None` with the absent member, because
    // 1409 tests the guard and not the member; the empty-text arm is the same
    // belt-and-braces `check_strings` carries for the two names, and no member the
    // deserializer answers reaches it.
    let password = match member(members, "user_password") {
        None | Some(Value::Nil) => None,
        Some(Value::String(text)) if text.is_empty() => None,
        Some(Value::String(text)) => Some(text.as_str()),
        Some(other) => return Err(cast_string(other)),
    };
    // 1379–1382: the two coordinates, each a presence test and then
    // `Convert.ToUInt32`, which answers the recorded refusal for a value it cannot
    // convert. One alone leaves its half null, and 1428 then asks the grid for
    // nothing at all.
    let region_x = member(members, "start_region_x")
        .map(convert_to_u32)
        .transpose()?;
    let region_y = member(members, "start_region_y")
        .map(convert_to_u32)
        .transpose()?;
    // 1402–1403: the scene's scope. A listener built without services is the pin's
    // scene manager holding no scene, `CurrentOrFirstScene` is then null, and 1403
    // throws the runtime's null-reference text. Unlike `XmlRpcAuthenticateUserMethod`
    // at 1517–1523 this body has no guard of its own for that scene.
    let Some(services) = services else {
        return Err(NULL_REFERENCE.to_owned());
    };
    let scope = services.scope_id;
    // 1404–1407: the account, or null when no row holds the name. A failed call
    // reads as the same null — the connector's catch answers it
    // (`UserAccountServicesConnector.cs` 382–400) — so a name no account holds and
    // an account service that does not answer are one face here, as Q694a recorded
    // for the exists body, and both throw.
    //
    // The lookup is the connector's override and not the bare post:
    // [`AdminServices::account_named`] reads the cache `Grid.ini` 19's connector
    // builds when it starts and posts only on a miss, so a repeat update of a name
    // looked up moments earlier — inside this request at 2643 or across two
    // requests — reaches the home write instead of throwing here (Q694d).
    let account = match services.account_named(scope, first, last).await {
        Ok(Some(principal)) => principal,
        _ => return Err(format!("avatar {first} {last} does not exist")),
    };
    // 1409–1413: the password step, and the `false` its helper answers is discarded
    // — the reply says success at 1444 whether the password was set or not.
    if let Some(password) = password {
        tracing::debug!(
            target: LOG,
            "UpdateUserAccount: updating password for avatar {first} {last}"
        );
        change_user_password(services, first, last, password).await;
    }
    // 1428–1438: the home, asked for only when both halves of the position are
    // there. The pin never compares the region it is given with the position it was
    // asked for; it reads the row's id.
    if let (Some(region_x), Some(region_y)) = (region_x, region_y) {
        // `Util.RegionToWorldLoc` shifts the region coordinate left by eight
        // (`Util.cs` 450–453), unchecked as the pin's `uint` is, and the `(int)`
        // cast at 1431 wraps as its own.
        let world_x = region_x.wrapping_shl(8) as i32;
        let world_y = region_y.wrapping_shl(8) as i32;
        // 262–265: the region-info cache first, and a hit returns before the
        // local service at 267 and the remote one at 276–278 are reached at all.
        // The one entry the pin guarantees is the running region's own, which
        // `AddRegion` caches at `RegionGridServiceConnector.cs` 152–153, so a
        // home move to the region this request was made to is resolved here and
        // posts nothing — the face a region whose grid is unreachable would
        // otherwise lose silently, warning at 1433 and answering success at 1444
        // with no home written (Q694d).
        let found = match home_region(services, world_x, world_y) {
            Some(home) => Ok(Some(home)),
            None => {
                services
                    .grid
                    .region_id_by_position(scope, world_x, world_y)
                    .await
            }
        };
        match found {
            Ok(Some(home)) => {
                // 1435: `SetHome` with the two fixed vectors, and its answer
                // discarded — the create body warns on a false (2606–2609) and this
                // one does not. A transport failure reads as the same discard: the
                // connector catches it and answers false
                // (`GridUserServicesConnector.cs` 199–204), so an `Err` here is the
                // pin's false and not a throw.
                let user_id = account.to_string();
                let _ = services
                    .grid_user
                    .set_home(&user_id, home, [128.0, 128.0, 0.0], [0.0, 1.0, 0.0])
                    .await;
                // 1436: the region id the row carried, not the position asked for.
                tracing::debug!(
                    target: LOG,
                    "Set home region {home} for updated user account {first} {last}"
                );
            }
            // 1432–1433: a null home warns and writes nothing. A failed call reads
            // as null here too, the connector's catch (`GridServicesConnector.cs`
            // 285–289).
            _ => {
                tracing::warn!(
                    target: LOG,
                    "Unable to set home region for updated user account {first} {last}"
                );
            }
        }
    }
    // 1442: `UpdateUserAppearance` is Q695's (P5.76c). It writes no reply member
    // — the appearance it establishes is the avatar's, not the reply's — so the
    // update reply is byte-identical without it (docs/found/Q694c.md).
    // 1444–1445: the success members, in the order the pin writes them.
    let rows = vec![
        ("success".to_owned(), Value::Boolean(true)),
        ("avatar_uuid".to_owned(), Value::String(account.to_string())),
    ];
    // 1447–1449: the updated line.
    tracing::info!(
        target: LOG,
        "UpdateUserAccount: account for user {first} {last} updated, UUID {account}"
    );
    // 1457: the completion line, after the body and on the success path alone; a
    // throw rethrows past it.
    tracing::info!(target: LOG, "UpdateUserAccount: request complete");
    Ok(rows)
}

/// `ChangeUserPassword` (2637–2663): the password step's own helper. It re-reads
/// the scene and asks the account service for the name a second time — at
/// `UUID.Zero`, and not at the scope the body's own lookup used (2643) — and then
/// asks the authentication service for the set.
///
/// The second lookup is a second call on the **interface** and not a second call
/// over the wire. `Grid.ini` 19 ships `RemoteUserAccountServicesConnector`, whose
/// by-name override consults its cache before it reaches the base
/// (`RemoteUserAccountServiceConnector.cs` 145–158), and that cache is keyed on
/// the account's name and not on any scope (`UserAccountCache.cs` 86, 91 and 116)
/// — so the two lookups return the same principal and the second posts nothing.
/// [`AdminServices::account_named`] is that override, and its cache lives on the
/// configured connector and not on this request, so the hit is the one 1404's own
/// lookup stored however long before;
/// [`fixtures/remote-admin/update-user.json`] records the post count beside the
/// two interface calls so the replay can tell the two readings apart (Q694d).
///
/// What the cache does *not* remove is the difference in the `ScopeID` cell the
/// base would post (`UserAccountServicesConnector.cs` 97): an accounts service
/// reached directly can answer the two differently. Nor does the cache key an entry
/// on the name the request asked for — it stores under the reply's own name
/// (`UserAccountCache.cs` 86 and 91) — so a service answering a differently spelled
/// pair leaves the entry where 2643's zero-scope lookup never looks. That lookup
/// misses, the base posts again, and a second post that fails is the null at
/// `UserAccountServicesConnector.cs` 382–400, which draws the `LogError` at 2660. The
/// line therefore does have a path from [`admin_update_user`], and
/// `the_entry_is_keyed_on_the_reply_s_name_and_a_different_one_costs_a_post`
/// (`remote_admin.rs` 10515) witnesses the miss's own cost: one post becomes two.
/// What 1404's row guarantees is narrower than a hit at 2643 — that the *first*
/// lookup answered, a null there throwing at 1406–1407 before the step runs — and no
/// recorded case reaches the second lookup's miss, all 23 of them answering the name
/// the request asked for; the test module below drives it. The line is kept because
/// the pin has it and because the helper's contract is the pin's and not the caller's.
/// The pin's own local service cannot be in the state either: its scoped query is
/// `ScopeID`, `FirstName`, `LastName` and falls back to the zero scope
/// (`UserAccountService.cs` 179–190), while its zero-scope query is `FirstName` and
/// `LastName` with no scope at all (191–196), so the second is the broader of the
/// two.
///
/// Its answer is discarded at 1412, so nothing here can fail the request: the two
/// failures it has are a log line and a `false` the caller never reads.
async fn change_user_password(services: &AdminServices, first: &str, last: &str, password: &str) {
    // 2643: the lookup at the zero scope, through the connector's name cache, whose
    // one entry 1404's lookup filled under the name that lookup's *reply* carried. A
    // null is the `LogError` at 2660 — a name no row holds at this scope, or a call
    // that never reached a server, which the connector answers the same null from
    // (382–400). Two ways draw it here: 1404's reply carried a differently spelled
    // pair, so the cache holds nothing under the pair asked and this lookup posts
    // again; or that second post fails. A null at 1404 cannot reach this line,
    // 1406–1407 throwing before the step runs. No recorded case draws either, all 23
    // of them answering the name asked for; the test module below drives both ways.
    let found = match services.account_named(Uuid::nil(), first, last).await {
        Ok(Some(principal)) => Some(principal),
        _ => None,
    };
    let Some(found) = found else {
        tracing::error!(target: LOG, "No such user");
        return;
    };
    // 2646–2655: `success` starts false and is set only when the scene carries an
    // authentication service, so a scene with none warns exactly as one whose
    // service answers false. That is not the create body's step at 2585–2591, where
    // the warning sits inside the null check and a scene with no service warns of
    // nothing; the two bodies do not answer the same scene the same way, and
    // `update-user.json` carries the face only this one has.
    //
    // [`crate::authentication::AuthClient::set_password`] is the pin connector's own
    // faithful answer of false and posts nothing
    // (`AuthenticationServicesConnector.cs` 155–159), so the warning is drawn
    // whenever the client is there. The password itself is never logged.
    let set = services
        .auth
        .as_ref()
        .is_some_and(|auth| auth.set_password(found, password));
    if !set {
        tracing::warn!(target: LOG, "Unable to set password for account {first} {last}.");
    }
}

/// The miss branch of [`change_user_password`] and the two ways the pin draws it.
///
/// `crates/ferroan-region/tests/update_user.rs` replays the 23 recorded cases and
/// every one of them answers the name the request asked for, so 1404's row fills
/// the connector's cache under a key 2643's zero-scope lookup finds and the
/// `LogError` at 2660 never runs in the replay. These drive it from a stub that
/// answers the two reads of one request differently, which an accounts service
/// reached directly is free to do: `UserAccountServicesConnector.cs` 97 carries the
/// scope in the post and not in the cache key, and the cache stores under the
/// reply's own name (`UserAccountCache.cs` 86 and 91).
///
/// The stub, the services and the capture writer are this module's own and not
/// `crate::remote_admin`'s test module's, and the reason is citations rather than
/// design: that file's line numbers are file-and-range pairs held by a dozen
/// documents, so anything inserted into it moves them and moves citations this
/// crate is not allowed to rewrite. This module is appended after the last line
/// any document cites.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote_admin::AccountNameCache;
    use std::sync::{Arc, Mutex};

    /// The fmt lines a captured run writes, under a lock. The registering thread's
    /// default decides what the shared callsites register, so the subscriber is set
    /// before the body runs; `ferroan_testkit::log_capture` registers the
    /// always-interested dispatchers that keep a line from being lost to another
    /// test's thread (Q817).
    #[derive(Clone)]
    struct CapturedLines(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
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

    /// The row the stub answers, carrying the three cells `Program.cs` 5380–5389
    /// writes and `crate::grid::account_row_by_name` reads.
    fn recorded_row(first: &str, last: &str, seed: u128) -> String {
        format!(
            "<ServerResponse><result type=\"List\"><PrincipalID>{principal}</PrincipalID>\
             <FirstName>{first}</FirstName><LastName>{last}</LastName></result></ServerResponse>",
            principal = Uuid::from_u128(seed)
        )
    }

    /// A loopback accounts service answering `getaccount` with one reply per call
    /// and holding the forms it was given. The replies are answered in the order
    /// they are given and the last one repeats once they run out, so the index
    /// comes off the post count and the two reads of one request are answered in
    /// the order the body makes them. `crate::remote_admin`'s own account tests
    /// stand up a stub answering every call with one reply; this test needs the two
    /// answered differently and does not reach for that one, for the citation
    /// reason this module's doc gives.
    async fn accounts_stub(
        replies: Vec<String>,
    ) -> (String, tokio::task::JoinHandle<()>, Arc<Mutex<Vec<String>>>) {
        let posts = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&posts);
        let app = axum::Router::new().route(
            "/accounts",
            axum::routing::post(move |body: String| {
                let call = {
                    let mut held = seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    held.push(body);
                    held.len()
                };
                let reply = match replies.get(call - 1) {
                    Some(reply) => reply.clone(),
                    None => replies.last().cloned().unwrap_or_default(),
                };
                async move { (axum::http::StatusCode::OK, reply) }
            }),
        );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a free loopback port");
        let base = format!("http://{}", socket.local_addr().expect("the bound address"));
        let serving =
            tokio::spawn(async move { axum::serve(socket, app).await.expect("the stub served") });
        (base, serving, posts)
    }

    /// The services [`admin_update_user`] reads. Only the account one is reached:
    /// the request carries no coordinate, so 1428's home move is not asked for and
    /// neither the grid nor the grid-user client is posted to. There is no
    /// authentication service, which is what makes the warning at 2652 the witness
    /// of the return at 2661.
    fn services(base: &str, scope: Uuid) -> AdminServices {
        AdminServices {
            accounts_uri: base.to_owned(),
            scope_id: scope,
            grid_user: crate::grid::GridUserClient::new(base),
            auth: None,
            grid: crate::grid::GridClient::from_base(base),
            inventory: None,
            region_id: Uuid::nil(),
            region_handle: 0,
            map_image: crate::map_upload::MapImageService::off(),
            accounts_cache: Arc::new(AccountNameCache::new()),
        }
    }

    /// 1404's read answers `Beta Body` for a request asking `Alpha Avatar`, so the
    /// entry lands under `beta body` and the zero-scope read 2643 makes posts
    /// again; that second post answers a null account, the reply
    /// `crate::grid`'s `the_account_lookup_separates_a_failed_call_from_a_miss`
    /// already pins as `Ok(None)` at 3399, C#'s `ParseXmlResponse` never throwing
    /// and `UserAccountServicesConnector.cs` 382–400 handing the caller a null.
    ///
    /// What the branch does is witnessed twice, because its two effects are a line
    /// and a return. The line is captured. The return is witnessed by the *absence*
    /// of the warning 2646–2655 writes when the scene carries no authentication
    /// service: this one carries none, so a fall-through would warn and the branch
    /// would not. A port that keyed the entry on the requested name reddens both
    /// halves at once, the second read hitting the cache instead of posting.
    #[tokio::test]
    async fn the_zero_scope_miss_draws_the_pins_line_and_still_answers_success() {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let _guard = ferroan_testkit::log_capture::set_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_writer(CapturedLines(Arc::clone(&lines)))
                .finish(),
        );
        let (base, serving, posts) = accounts_stub(vec![
            recorded_row("Beta", "Body", 4),
            "<ServerResponse><result>null</result></ServerResponse>".to_owned(),
        ])
        .await;
        let services = services(&base, Uuid::from_u128(23));
        // The three members the body needs to reach the password step: the two
        // names 1358–1360 checks and a password, 1409's guard being the member and
        // not the request. No coordinate is carried, so 1428 asks for nothing.
        let members = vec![
            (
                "user_firstname".to_owned(),
                Value::String("Alpha".to_owned()),
            ),
            (
                "user_lastname".to_owned(),
                Value::String("Avatar".to_owned()),
            ),
            (
                "user_password".to_owned(),
                Value::String("s3cret-pass".to_owned()),
            ),
        ];
        let mut thrown = Vec::new();
        let rows = admin_update_user(Some(&services), &members, &mut thrown)
            .await
            .expect("1412 discards the helper's answer, so the miss cannot fail the request");
        serving.abort();

        // Two posts: 1404's read and the one the differently spelled reply cost.
        assert_eq!(
            posts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len(),
            2,
            "the scoped read and the zero-scope one it cost"
        );
        // The parameter checks push into `thrown` before they refuse (2431–2446)
        // and the catch pushes the zero avatar before it rethrows (1451–1455);
        // neither happened, so all three members were accepted.
        assert!(
            thrown.is_empty(),
            "no member was refused or thrown, {thrown:?}"
        );
        // 1444–1445: the success members, and the avatar 1404's read answered —
        // not the zero id the catch would have pushed.
        assert_eq!(
            rows,
            vec![
                ("success".to_owned(), Value::Boolean(true)),
                (
                    "avatar_uuid".to_owned(),
                    Value::String(Uuid::from_u128(4).to_string())
                ),
            ],
            "the request answers success with the account 1404 found"
        );
        let text = String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone(),
        )
        .expect("the captured lines are utf-8");
        // 2660's line. The subscriber builds at INFO and the line is above it.
        assert!(
            text.contains("No such user"),
            "the pin's LogError at 2660 is absent from the captured lines:\n{text}"
        );
        // 2661's return, before 2646–2655. This scene carries no authentication
        // service, so a fall-through answers false at 2655 and warns.
        assert!(
            !text.contains("Unable to set password"),
            "the miss fell through to 2646–2655, which a scene with no service \
             warns of:\n{text}"
        );
    }
}
