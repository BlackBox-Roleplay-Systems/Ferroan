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
//   Source/OpenSim.Framework.Servers.HttpServer/JsonRpcRequestManager.cs (47-122,
//     124-184)
//   Source/OpenSim.Framework/WebUtil.cs (107, 113, 143-273, 278-285, 511-514,
//     584-696, 706-743, 869-877)
//   Source/OpenSim.Framework/ExpiringCacheOS.cs (34-68, 101-144, 168-199,
//     286-323)
//   Source/OpenSim.Framework/UserProfiles.cs (70-86, 126-138)
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//     (48, 59, 64, 275-315, 1918-1934)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The JSON writer and reader are the LLSD-JSON layer of
// `crates/ferroan-services/src/profiles/wire`, measured against
// `fixtures/profiles/scalars.json` and `fixtures/profiles/members.json`, both
// recorded by `tools/profiles-oracle` at that revision. Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's profile service connector and its profile cache (Q860, row
//! P5.107): `UserProfileModule`'s `rpc` field and its `m_profilesCache`, as the
//! client side of the JSON-RPC profiles route the grid already runs
//! (`crates/ferroan-services/src/profiles`, P1.11a–e).
//!
//! The module holds one `JsonRpcRequestManager` (64) and one
//! `ExpiringCacheOS<UUID, UserProfileCacheEntry>(60000)` (59). Both overloads of
//! `JsonRpcRequest` are here: the model-object overload the notes and the pick
//! info calls use, and the raw-OSD overload the classifieds and the picks list
//! calls use. They differ in what they do with the reply and nothing else — the
//! request envelope, the transport and the three reads after it are the same code
//! in the pin (`JsonRpcRequestManager.cs` 65-122 and 142-184), and so are they
//! here.
//!
//! `GetUserProfileServerURI` (1918-1934) has two halves. The local one returns
//! the configured `ProfileServerUri` and `false`; the foreign one asks the user
//! management module for the avatar's own `ProfileServerURI` and returns `true`.
//! This connector reads the local half only, so [`ProfilesClient::server_uri`] is
//! the configured endpoint and [`ProfilesClient::is_local`] is true while the
//! connector is registered. The four profile writes read **both** halves:
//! `profile_writes.rs`'s `Services::endpoint` is 1920's `IsLocalGridUser`
//! (`UserManagementModule.cs` 1312-1335) read over `grid::account_name`, the call
//! 1326 makes, with 1323-1324's empty-URI answer as its empty-URI branch, beside
//! 1922-1926's resolution. The foreign half's URI is the sender's own arriving
//! circuit's: `SimulationState::circuit_service_url` reads the `ProfileServerURI`
//! the arrival retained and `ferroan_config::grid_info::HostUri` runs it through
//! the pin's `OSHHTPHost` grammar, because 1922's `GetUserServerURL` would fetch
//! from the home grid's user-agent service the very dictionary
//! `LLLoginService.cs` 1107-1133 put on the circuit on the way here. A stranger
//! whose circuit carried no such key, or carried one `OSHHTPHost` refuses, is
//! blank and silent as before; one that resolved gets its three writes posted to
//! its home grid and 834-838's modal instead of a classified delete.
//! `UserManagementModule` is itself still not ported — neither the pin's
//! `m_userCacheByID` nor its `UserAgentServiceConnector` is — and
//! [docs/found/Q861.md](../../../docs/found/Q861.md) records the two divergences
//! that leaves; [docs/found/Q860.md](../../../docs/found/Q860.md) records the
//! split as this row left it. The hypergrid leg of `PickInfoRequest` (1071-1107)
//! is on the far side of it.
//!
//! The cache is the pin's, with two bounds the pin does not have.
//! `ExpiringCacheOS`'s constructor argument is a **purge interval in
//! milliseconds**, not a capacity (`ExpiringCacheOS.cs` 55-62): 60000 is the
//! sixty seconds between sweeps, and a sweep drops an entry whose expiry —
//! `AddOrUpdate(key, value, 300)` at `UserProfileModule.cs` 603, 952 and 1118 —
//! is strictly before now. The dictionary itself is unbounded, keyed by the
//! avatar ids that asked. Ferroan keeps the interval and the expiry and caps both
//! the entries and the text they hold, because a viewer can drive the key count
//! and every entry's text came from a service reply
//! ([`PROFILE_CACHE_CAP`] and [`PROFILE_CACHE_TEXT_CAP`]). A refused insert
//! caches nothing and the reply still goes out, which is the pin's own shape —
//! its cache never gates a reply either — and the precedent
//! `ParcelInfoCache` in `crates/ferroan-scene/src/parcels/info.rs` sets.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_client::SceneGroupMembership;
use ferroan_config::Config;
use ferroan_diag::{self, Kind};
use ferroan_services::profiles::wire::{
    JsonError, MAX_RPC_DEPTH, Osd, OsdMembers, deserialize_json, serialize_json_string,
};
use ferroan_services::profiles::{UserClassifiedAdd, UserProfilePick, UserProfileProperties};
use uuid::Uuid;

use crate::config::{RegionConfigError, check_uri, value};

/// `PROFILECACHEEXPIRE` (`UserProfileModule.cs` 48): the three hundred seconds
/// `AddOrUpdate(targetID, uce, PROFILECACHEEXPIRE)` gives an entry, which
/// `ExpiringCacheOS.AddOrUpdate(key, value, expireSeconds)` (168-177) turns into
/// milliseconds because the constructor's sweep interval is in milliseconds.
pub const PROFILE_CACHE_EXPIRE: Duration = Duration::from_secs(300);

/// The purge interval `new ExpiringCacheOS<UUID, UserProfileCacheEntry>(60000)`
/// (59) sets: `MINEXPIRECHECK` is 500 and 60000 is above it, so `m_expire` is
/// 60000 milliseconds and `CheckTimer` arms a one-shot timer that re-arms itself
/// every sixty seconds while entries remain (`ExpiringCacheOS.cs` 65-68 and
/// 101-144).
pub const PROFILE_CACHE_PURGE: Duration = Duration::from_secs(60);

/// Ferroan's cap on the entries the cache holds. The pin's is unbounded.
///
/// One entry is one avatar's classifieds list, picks list and pick records, and
/// a region can be asked for any avatar's. A thousand covers the avatars one
/// region holds at once with room for the ones that logged out inside the five
/// minutes an entry lives; the thousand-and-first is refused with a readout and
/// caches nothing, so its own reply still goes out and the next request for that
/// avatar asks the service again.
pub const PROFILE_CACHE_CAP: usize = 1024;

/// Ferroan's cap on the text the held entries charge, in bytes.
///
/// [`PROFILE_CACHE_CAP`] alone bounds the key count and not what each entry
/// holds: every string came from a service reply, and one reply may carry a
/// megabyte of it. Sixteen mebibytes is sixteen replies' worth at
/// [`MAX_PROFILE_REPLY`], so the cache cannot hold more text than sixteen full
/// answers while the entry cap cannot be reached by text alone; either refusal
/// caches nothing and reports.
pub const PROFILE_CACHE_TEXT_CAP: u64 = 16 * 1024 * 1024;

/// The bound on one service reply. `WebUtil.ServiceOSDRequest` (654-664) reads
/// the whole body through a thirty-second cancellation source and caps nothing;
/// Ferroan caps it at the service's own request bound, one mebibyte
/// (`ferroan_services::profiles::wire::MAX_RPC_BODY_BYTES`), and reports a body
/// past it.
pub const MAX_PROFILE_REPLY: usize = 1024 * 1024;

/// The most viewers one cached avatar may hold in `ClientsWaitingProps`
/// (`UserProfileModule.cs` 1685-1697), Q921.
///
/// The pin's set is unbounded and keyed by `IClientAPI`, so a viewer that asks
/// for the same absent avatar twice is refused by the `Contains` test at 1687
/// while a hundred different viewers asking for it each take a slot. Ferroan
/// holds agent ids in the entry, so the entry's own text charge grows with the
/// list and [`PROFILE_CACHE_TEXT_CAP`] would bound it eventually -- sixteen
/// mebibytes is a great many ids -- but the pin's real gate is that a waiting
/// viewer is answered by the worker that resolves the avatar and then dropped,
/// and a list that never drains is a leak the cache's expiry only reaches after
/// five minutes. Eight is the count one region's worth of profile pages needs:
/// the avatars one region holds are bounded by the agent capacity, and a viewer
/// that finds its id already in the list is refused exactly as 1687-1688 refuses
/// it, so the cap costs a repeat ask and nothing else.
pub const MAX_PROFILE_WAITERS: usize = 8;

/// The classified ids one region's two books hold, Q921.
///
/// `m_classifiedCache` and `m_classifiedInterest` (`UserProfileModule.cs` 57-58)
/// are two plain dictionaries and the pin caps neither, so the count is bounded
/// only by what viewers ask to see: `ClassifiedsRequest` adds one entry per row
/// it reads (533-542 over a cached list and 585-594 over a fresh one) and
/// `ClassifiedInfoRequest` removes one per (43) whose interest reaches zero
/// (620-626), which means an id a viewer was shown and never clicked stays
/// forever. `RemoveRegion` (344-352) clears both, and nothing else does.
///
/// Ferroan keeps both books and caps them at the profile cache's own thousand.
/// The two are companion state — the books answer a (43) for a classified a
/// viewer has just been shown by a (42), and a region holding more distinct
/// classified ids than avatars is holding ids nobody asked about twice — so one
/// figure for the pair is the honest one and [`PROFILE_CACHE_CAP`] is already
/// that figure. The thousand-and-first id is not tracked and is reported under
/// [region.classified-interest](../../../docs/limits/region.classified-interest.md);
/// the cost is that a (43) for it finds no book entry and therefore targets the
/// asker, which is the pin's own answer for an id the books never saw (611), and
/// not a wrong record.
pub const MAX_CLASSIFIED_IDS: usize = 1024;

/// `JsonRpcRequest`'s `WebUtil.PostToService(uri, request, 10000, true)`
/// (`JsonRpcRequestManager.cs` 90 and 158): the ten seconds
/// `GetNewGlobalHttpClient(timeout)` gives the whole call, timeouts included.
pub const PROFILE_RPC_TIMEOUT: Duration = Duration::from_secs(10);

/// `MaxAutomaticRedirections` on the shared handler `GetNewGlobalHttpClient`
/// builds (`WebUtil.cs` 213-214), which is the handler `PostToService`'s client
/// runs on (601 into 278-285) with `AllowAutoRedirect = true`: the pin follows a
/// service's redirect and stops at the tenth hop. A configured URL that answers a
/// 307 to the profile route is therefore answered at the route, POST and body and
/// all, and disabling redirects here — as this did until Q860's review — loses
/// all four reads for exactly the deployment the redirect exists for. The ceiling
/// is the pin's and not a bound Ferroan added, and a chain past it is refused and
/// reported under
/// [region.profile-redirects](../../../docs/limits/region.profile-redirects.md).
///
/// The ceiling is half of the handler's redirect behaviour and the other half is a
/// rule the runtime applies under it: a hop that leaves HTTPS for a scheme that is
/// not HTTPS is not followed either. That is
/// [`region.profile-redirect-scheme`](../../../docs/limits/region.profile-redirect-scheme.md),
/// and the two are composed by [`profile_redirects`] rather than read off the same
/// const.
pub const PROFILE_REDIRECTS: usize = 10;

/// Whether one hop of a profile service's redirect chain is a hop the pin's runtime
/// refuses: a chain that was secure leaving it for a scheme that is not secure.
///
/// The rule is measured and not read out of `WebUtil.cs`. `tools/profiles-oracle
/// redirects` drives the pin's own `WebUtil.PostToService` into
/// `ServiceOSDRequest` (`WebUtil.cs` 511-514 into 584-696) against loopback sources
/// the probe owns, five scheme pairs and two endless chains, and
/// [`fixtures/profiles/redirects.json`](../../../fixtures/profiles/redirects.json)
/// records what the caller was handed and what each destination received: a secure
/// source answering a 307 whose `Location` is cleartext leaves the cleartext
/// destination with **nothing** — `received_by_destination: 0` with
/// `destination_failures: 0`, so refused and not unreachable — and hands the caller
/// the 307 back, while an ordinary hop, an upgrade to HTTPS and a same-scheme hop
/// are all followed with the POST and its 56-byte body. So the rule is the change of
/// scheme and not the start of the call, and only downward: an upgrade is followed.
///
/// A third scheme is refused by the same rule. The measurement covers HTTP and
/// HTTPS, which are the two `new OSHTTPURI(ProfileServiceURL, true)` accepts
/// (`UserProfileModule.cs` 297), and `reqwest` will not follow a `Location` naming
/// any other either — that is a URL error with no readout, where this rule leaves
/// the operator the one at
/// [region.profile-redirect-scheme](../../../docs/limits/region.profile-redirect-scheme.md).
fn leaves_tls(from: &reqwest::Url, to: &reqwest::Url) -> bool {
    from.scheme() == "https" && to.scheme() != "https"
}

/// The redirect policy the profile client runs on: the pin's ceiling and the pin's
/// runtime's rule, both of them, on every hop.
///
/// [`Policy::limited`](reqwest::redirect::Policy::limited) alone counts hops the way
/// `MaxAutomaticRedirections = 10` counts them — `previous` holds the configured URL
/// and every hop, so ten are followed and the eleventh is refused with
/// `Error::is_redirect` — and follows whatever scheme the `Location` names, which is
/// the half the pin's runtime does not do. The two are composed here rather than one
/// wrapped in the other, because `Policy::custom` does not handle a loop for itself.
///
/// The scheme rule is asked first: a chain that both loops and downgrades is
/// reported at the hop that asked for it, and not at the ceiling. A hop refused here
/// is **stopped** and not errored, which hands the caller the 3xx exactly as the pin
/// hands it back (`EnsureSuccessStatusCode`, `WebUtil.cs` 652) and leaves
/// `Error::is_redirect` false, so this readout and
/// [region.profile-redirects](../../../docs/limits/region.profile-redirects.md)
/// cannot both fire on one call.
fn profile_redirects(attempt: reqwest::redirect::Attempt) -> reqwest::redirect::Action {
    let Some(from) = attempt.previous().last() else {
        // Unreachable, and delegating is what an unreachable arm should do here
        // rather than unwrapping a slice this crate does not build: `reqwest` 0.12.28
        // `src/redirect.rs` starts `TowerRedirectPolicy` with an empty `urls` and
        // pushes the URL the 3xx came from *before* it calls the policy (305-318), so
        // the first call already sees one — the configured URL, which is the URL the
        // chain was secure at.
        return reqwest::redirect::Policy::limited(PROFILE_REDIRECTS).redirect(attempt);
    };
    if leaves_tls(from, attempt.url()) {
        ferroan_diag::refuse(
            ferroan_diag::REGION_PROFILE_REDIRECT_SCHEME,
            Kind::Hard,
            attempt.previous().len() as u64,
            1,
            "profiles",
        );
        return attempt.stop();
    }
    reqwest::redirect::Policy::limited(PROFILE_REDIRECTS).redirect(attempt)
}

/// The client every profile call goes through, composed here and nowhere else so
/// that a test can hand **this** client a trust anchor and not a copy of it.
/// `roots` is empty in production, which leaves `webpki-roots` in place; a test
/// that stands up a secure source of its own passes that source's certificate.
/// Nothing else differs between the two — the timeout, the redirect policy and the
/// transport are the ones a real region gets — so the policy composed here is the
/// one `a_secure_redirect_down_to_cleartext_reaches_nothing` exercises, and a
/// mutation of it is red there and not only in [`profile_redirects`]'s own unit
/// test. A root does not replace the built-in store: `reqwest` 0.12.28
/// `src/async_impl/client.rs` 686-694 empties a store, adds the roots it was
/// given and then extends it with `webpki-roots`, so a production call with no
/// roots is untouched.
fn profile_client(roots: &[reqwest::Certificate]) -> Result<reqwest::Client, reqwest::Error> {
    let mut builder = reqwest::Client::builder()
        .timeout(PROFILE_RPC_TIMEOUT)
        .redirect(reqwest::redirect::Policy::custom(profile_redirects));
    for root in roots {
        builder = builder.add_root_certificate(root.clone());
    }
    builder.build()
}

/// `CanonicalizeResults`' two bare-word bodies (`WebUtil.cs` 717-725): the
/// service may answer the literal text `true` or `false` instead of a JSON map,
/// and both are compared case-insensitively.
fn bare_word(body: &str) -> Option<bool> {
    let lowered = body.trim();
    if lowered.eq_ignore_ascii_case("true") {
        Some(true)
    } else if lowered.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// Why a JSON-RPC call answered nothing. Every variant is the pin's `false`
/// return from `JsonRpcRequestManager.JsonRpcRequest`: the caller answers the
/// same empty reply for all of them, and the variant says which readout to
/// write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileError {
    /// The POST failed, or the service answered a non-2xx status
    /// (`EnsureSuccessStatusCode`, `WebUtil.cs` 652).
    Transport,
    /// The reply body is past [`MAX_PROFILE_REPLY`].
    Body(u64),
    /// The reply body is not JSON, or is not the map the pin's reads want.
    Malformed,
    /// The reply carried an `error` member (`JsonRpcRequestManager.cs` 106-111
    /// and 174-180).
    Remote,
}

impl std::fmt::Display for ProfileError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport => formatter.write_str("the profile service call failed"),
            Self::Body(bytes) => write!(
                formatter,
                "the profile service reply is {bytes} bytes, past the {MAX_PROFILE_REPLY} bound"
            ),
            Self::Malformed => {
                formatter.write_str("the profile service reply is not a JSON-RPC result")
            }
            Self::Remote => formatter.write_str("the profile service answered an error"),
        }
    }
}

/// One cached avatar, `UserProfileCacheEntry` (`UserProfiles.cs` 126-138).
/// `picksList` and `classifiedsLists` are C# `Dictionary<UUID, string>`, and the
/// two replies that carry them iterate in insertion order, so they are held as
/// vectors of pairs. `picks` is the `Dictionary<UUID, UserProfilePick>`
/// `PickInfoRequest` reads by id. The six Q921 fields are the rest of the row:
/// `props` is the `UserProfileProperties` `RequestAvatarProperties` reads on a
/// cache hit at 1664 and `ProcessRequest` writes at 164, `null` until a worker
/// has answered and cleared again by `AvatarPropertiesUpdate` (1780); `born`,
/// `membershipType` and `flags` are the three the account read fills beside it
/// (128-142, written at 165-167); `avatarGroups` is `GetMembershipData`'s answer
/// (155-157, written at 170); and `waiting` is `ClientsWaitingProps`, the set of
/// viewers asking about this avatar while no worker has answered (1685-1697,
/// taken at 168-169).
///
/// One of the pin's fields is not carried. `ClientsWaitingProps` is a
/// `HashSet<IClientAPI>` here a `Vec<Uuid>`: the pin's iteration order is the
/// set's and Ferroan's is the order the viewers asked, which a test can name and
/// the pin's cannot. `classifieds` was the second until Q921, and it is carried
/// now: `ClassifiedInfoRequest` (635-645) reads it by id on the (43) route, so
/// the field the classifieds management path fills is no longer one no read
/// reaches.
#[derive(Clone, Debug, Default)]
pub struct ProfileCacheEntry {
    pub picks_list: Option<Vec<(Uuid, String)>>,
    pub picks: Option<HashMap<Uuid, UserProfilePick>>,
    pub classifieds_lists: Option<Vec<(Uuid, String)>>,
    /// `uce.classifieds` (`UserProfiles.cs` 132), the records behind
    /// `classifieds_lists`, keyed on the record's **own** id: 676 writes
    /// `uce.classifieds[ad.ClassifiedId]`, and `ad` is the model the service
    /// replaced at 663, so the key is the answer's id and not the id the (43)
    /// asked about. `None` until a (43) has answered one, and nulled by both
    /// flushes — `ClassifiedUpdate` at 813 and `ClassifiedDelete` at 856, beside
    /// `classifiedsLists` in each.
    pub classifieds: Option<HashMap<Uuid, UserClassifiedAdd>>,
    /// `UserProfileModule.cs` 164's `uce.props`, `null` until a worker answers.
    pub props: Option<UserProfileProperties>,
    /// `uce.born` (165): `Util.ToDateTime(acc.Created).ToString("M/d/yyyy",
    /// InvariantCulture)` at 137-139, and the empty string when `Created` is
    /// zero (138).
    pub born: Option<String>,
    /// `uce.membershipType` (166): the account's title as bytes when it has one
    /// (135) and otherwise the one byte `(UserFlags & 0x0f00) >> 8` (133).
    pub membership_type: Option<Vec<u8>>,
    /// `uce.flags` (167): `acc.UserFlags & 0xff` (130), before the online bit
    /// `ProcessRequest` (174-177) sets and the cache hit (1665-1670) recomputes.
    pub flags: u32,
    /// `uce.avatarGroups` (170): `GetMembershipData`'s rows, `None` when the
    /// worker could not read the account or the properties, and the reason the
    /// (173) goes out or does not (186-187, 198-199 and 210-211, and the cache
    /// hit's at 1679-1680).
    pub avatar_groups: Option<Vec<SceneGroupMembership>>,
    /// `ClientsWaitingProps` (`UserProfiles.cs` 137), bounded by
    /// [`MAX_PROFILE_WAITERS`].
    pub waiting: Vec<Uuid>,
}

/// The text one entry charges, in bytes: the ids' sixteen bytes each and every
/// string's UTF-8 length. The same measure [`ProfileCache::insert`] commits and
/// [`ProfileCache::refusal`] tests, so a decision and its commit cannot disagree.
fn entry_charge(entry: &ProfileCacheEntry) -> u64 {
    let mut total = 0u64;
    for rows in [&entry.picks_list, &entry.classifieds_lists]
        .into_iter()
        .flatten()
    {
        total += rows.len() as u64 * 16;
        total += rows.iter().map(|(_, name)| name.len() as u64).sum::<u64>();
    }
    if let Some(picks) = &entry.picks {
        total += picks.len() as u64 * 16;
        total += picks.values().map(pick_charge).sum::<u64>();
    }
    // Q921: the classified records behind `classifieds_lists`, on the same
    // measure as `picks`. They are the one part of an entry a (43) writes and
    // 813 or 856 nulls, so they are also the part [`ProfileCache::clear_classifieds`]
    // has to give back.
    if let Some(classifieds) = &entry.classifieds {
        total += classifieds.len() as u64 * 16;
        total += classifieds.values().map(classified_charge).sum::<u64>();
    }
    // Q921's six fields, charged on the same measure as the three above: every
    // id sixteen bytes, every string its UTF-8 length, and the waiting list's
    // ids with it. A worker's reply is text that came back from a service, so it
    // counts against [`PROFILE_CACHE_TEXT_CAP`] exactly as a classifieds list
    // does.
    if let Some(props) = &entry.props {
        total += props_charge(props);
    }
    if let Some(born) = &entry.born {
        total += born.len() as u64;
    }
    if let Some(membership) = &entry.membership_type {
        total += membership.len() as u64;
    }
    if let Some(groups) = &entry.avatar_groups {
        total += groups.len() as u64 * 16;
        total += groups.iter().map(group_charge).sum::<u64>();
    }
    total += entry.waiting.len() as u64 * 16;
    total
}

/// One `UserProfileProperties`' text, the six string fields of
/// `UserProfiles.cs` 51-66 plus the four ids' sixteen bytes each. `publish` and
/// the two masks are numbers and carry nothing.
fn props_charge(props: &UserProfileProperties) -> u64 {
    16 * 4
        + props.web_url.len() as u64
        + props.want_to_text.len() as u64
        + props.skills_text.len() as u64
        + props.language.len() as u64
        + props.about_text.len() as u64
        + props.first_life_text.len() as u64
}

/// One membership row's text: the three ids the (173) carries as keys
/// (`LLClientView.cs` 4194-4200) plus the group's name and its title.
fn group_charge(row: &SceneGroupMembership) -> u64 {
    16 * 3 + row.group_name.len() as u64 + row.group_title.len() as u64
}

/// One pick record's text, the seven string fields of `UserProfilePick`
/// (`UserProfiles.cs` 70-86) plus its id.
fn pick_charge(pick: &UserProfilePick) -> u64 {
    16 + pick.name.len() as u64
        + pick.original_name.len() as u64
        + pick.desc.len() as u64
        + pick.parcel_name.len() as u64
        + pick.sim_name.len() as u64
        + pick.global_pos.len() as u64
        + pick.gatekeeper.len() as u64
}

/// One classified record's text: the four ids `UserProfiles.cs` 33-49 carries as
/// UUIDs plus its five strings. The nine numbers — two dates, a category, a
/// parent estate, a price, a flag byte and the two the model does not hold — carry
/// nothing and are not counted, as `pick_charge`'s `top_order` and `enabled` are
/// not.
///
/// `description` is the one that decides: it is the (44) `Desc`, a `Variable 2`
/// field the pin writes through the one-argument `Utils.StringToBytes` at
/// `LLClientView.cs` 4333, so a record a service answers with a long description
/// charges a long record and [`PROFILE_CACHE_TEXT_CAP`] is what bounds it.
fn classified_charge(row: &UserClassifiedAdd) -> u64 {
    16 * 4
        + row.name.len() as u64
        + row.description.len() as u64
        + row.sim_name.len() as u64
        + row.global_pos.len() as u64
        + row.parcel_name.len() as u64
}

#[derive(Clone)]
struct Entry {
    value: ProfileCacheEntry,
    expires: Instant,
    /// The highest admission generation this entry has been written over by, or
    /// `0` when no fetch has settled it. A generation is handed out by
    /// [`ProfileCache::add_waiting`] and counted by [`ProfileCache::admissions`],
    /// and [`ProfileCache::settle_props`] refuses an answer whose generation this
    /// one has already reached, so a fetch admitted before a later one cannot
    /// write the older page over the newer.
    ///
    /// It is a property of the **key's history** and not of the value, which is
    /// why [`ProfileCache::insert`] carries it over when a picks or classifieds
    /// write replaces the entry: those writes do not fetch, and an entry they
    /// rebuilt must still refuse the stale answer. It is not charged by
    /// [`entry_charge`] and so moves no bound.
    settled: u64,
}

/// The pin's `m_profilesCache` (`UserProfileModule.cs` 59): an expiring cache of
/// profile entries, owned by the connector and shared by every request bridge, so
/// it is behind a mutex and every critical section is a clone out or an insert in
/// with no `await` inside one.
///
/// The sweep is lazy. The pin arms a `System.Threading.Timer` that fires every
/// sixty seconds; Ferroan has no timer thread for a cache the frame does not own,
/// so [`ProfileCache::sweep`] runs at the head of every `get` and `insert`
/// against the same sixty seconds and drops what the pin's `Purge` would have
/// dropped. A cache nothing touches is never swept and holds what it was given,
/// which is the one difference a reader can see: an entry past its expiry but
/// before the sweep still answers, exactly as the pin's does, because
/// `TryGetValue` never tests the expiry either (`ExpiringCacheOS.cs` 286-294).
/// The five fields one worker writes into an entry, `ProcessRequest`'s 124-169
/// condensed: the profile the service answered, the birth text and the membership
/// bytes the account read filled, the account's own flags, and the membership
/// rows `GetMembershipData` answered.
///
/// A struct and not a [`ProfileCacheEntry`] because the entry's other four fields
/// are the ones an earlier classifieds or picks request cached beside the answer,
/// and 163-164's `TryGetValue` hands back a reference into the cache: the worker
/// assigns five fields over the instance that lies there and never sees the
/// other four. A whole-entry value would have to be read, edited and written back
/// to say the same thing, and would then race a concurrent classifieds write for
/// the same key.
#[derive(Clone, Debug, Default)]
pub struct SettledProfile {
    /// `uce.props` (165), the `UserProfileProperties` `GetProfileData` filled or
    /// the one carrying 150-151's not-available text.
    pub props: Option<ferroan_services::profiles::UserProfileProperties>,
    /// `uce.born` (166), `""` when `Created` is zero (137).
    pub born: Option<String>,
    /// `uce.membershipType` (167), `[0]` when the account read answered nothing.
    pub membership_type: Option<Vec<u8>>,
    /// `uce.flags` (168), `acc.UserFlags & 0xff` and the online bit 174-177 has
    /// not yet touched: that assignment lands on the local `flags` after the
    /// lock block, so the entry holds the account's own bits.
    pub flags: u32,
    /// `uce.avatarGroups` (169), `None` when the groups module is not held or
    /// the worker could not read the account or the properties (157-158).
    pub avatar_groups: Option<Vec<ferroan_client::SceneGroupMembership>>,
}

#[derive(Default)]
pub struct ProfileCache {
    entries: HashMap<Uuid, Entry>,
    text_bytes: u64,
    purge_at: Option<Instant>,
    /// The generations [`ProfileCache::add_waiting`] has handed out, one added per
    /// admitted ask and starting at zero, so the first admitted ask is `1`.
    admissions: u64,
}

impl ProfileCache {
    /// `TryGetValue(targetID, out uce)` (`ExpiringCacheOS.cs` 286-294): a present
    /// key answers a copy and refreshes nothing. The three-argument
    /// `ContainsKey(key, expireMS)` extends the expiry and this path never uses
    /// it; the module's three readers all call the two-argument `TryGetValue`.
    pub fn get(&mut self, id: Uuid, now: Instant) -> Option<ProfileCacheEntry> {
        self.sweep(now);
        self.entries.get(&id).map(|entry| entry.value.clone())
    }

    /// `AddOrUpdate(targetID, uce, PROFILECACHEEXPIRE)` (603, 952, 1118): the
    /// entry replaces whatever the key held and its expiry is now plus
    /// [`PROFILE_CACHE_EXPIRE`]. A refused insert caches nothing
    /// ([`ProfileCache::refusal`]) and the caller's reply still goes out.
    pub fn insert(&mut self, id: Uuid, value: ProfileCacheEntry, now: Instant) {
        self.sweep(now);
        let charge = entry_charge(&value);
        if let Some((limit, observed)) = self.refusal(&id, charge) {
            ferroan_diag::refuse(
                ferroan_diag::REGION_PROFILE_CACHE,
                Kind::Hard,
                limit,
                observed,
                "profiles",
            );
            return;
        }
        self.text_bytes = self.total_if_inserted(&id, charge);
        // The admission stamp is the key's history and not the value's, so a
        // picks or classifieds write that rebuilds the entry carries it over:
        // those two fetch nothing, and an entry they replaced must still refuse
        // the stale answer [`ProfileCache::settle_props`] would otherwise let in.
        // A key that holds nothing carries `0`, which is a fresh entry's own.
        let carried = self.entries.get(&id).map_or(0, |entry| entry.settled);
        self.entries.insert(
            id,
            Entry {
                value,
                expires: now + PROFILE_CACHE_EXPIRE,
                settled: carried,
            },
        );
        if self.purge_at.is_none() {
            self.purge_at = Some(now + PROFILE_CACHE_PURGE);
        }
    }

    /// The write-back `PickInfoRequest` runs (1111-1119): the cached entry's pick
    /// records with `pick` set under its own id, or a fresh entry holding that
    /// one record. The pin's `uce.picks ??= new
    /// Dictionary<UUID, UserProfilePick>();` keeps the lists an earlier request
    /// cached beside it, and so does this.
    pub fn merge_pick(&mut self, id: Uuid, pick: UserProfilePick, now: Instant) {
        let mut entry = self.get(id, now).unwrap_or_default();
        entry
            .picks
            .get_or_insert_with(HashMap::new)
            .insert(pick.pick_id, pick);
        self.insert(id, entry, now);
    }

    /// The write-back `ClassifiedInfoRequest` runs (671-679), Q921: the cached
    /// entry's classified records with `record` set under **its own** id, or a
    /// fresh entry holding that one record.
    ///
    /// The key is `record.classified_id` and not the id the (43) asked about,
    /// because 676 is `uce.classifieds[ad.ClassifiedId] = ad` and `ad` at that
    /// point is the model the service replaced at 663 — `ad = (UserClassifiedAdd)
    /// Adobject`. A service that answers a different record than the one asked
    /// for therefore caches it under the id it came back with, and 635's
    /// `ContainsKey(queryClassifiedID)` will not find it on the next ask. That is
    /// the pin's behaviour and it is kept; [`merge_pick`] keys the same way for
    /// the same reason.
    ///
    /// The pin's `uce.classifieds ??= new Dictionary<…>()` (675) keeps whatever
    /// the entry already held beside the record, and so does this. The
    /// `AddOrUpdate(target, uce, PROFILECACHEEXPIRE)` at 678 is
    /// [`ProfileCache::insert`], so the entry's expiry is refreshed here exactly
    /// as it is at 603 and 952 — which is the divergence [`ProfileCache::insert`]
    /// records for the classifieds-list flush and not a new one.
    pub fn merge_classified(&mut self, id: Uuid, record: UserClassifiedAdd, now: Instant) {
        let mut entry = self.get(id, now).unwrap_or_default();
        entry
            .classifieds
            .get_or_insert_with(HashMap::new)
            .insert(record.classified_id, record);
        self.insert(id, entry, now);
    }

    /// 851-859's flush: both of the entry's classified fields cleared **where they
    /// lie**, `classifieds` and `classifiedsLists` as 856-857 nulls them. The
    /// pin's `UserProfileCacheEntry` is a class, so its two-argument `TryGetValue`
    /// (`ExpiringCacheOS.cs` 286-294, no purge and no expiry test) hands back a
    /// reference into the cache and nulling two fields there moves nothing but the
    /// fields. A re-insert of the edited copy would do the pin's work and more:
    /// [`ProfileCache::insert`] sets the expiry to now plus
    /// [`PROFILE_CACHE_EXPIRE`], so a classified delete would keep whatever picks
    /// the entry holds alive for five minutes past its own deadline.
    ///
    /// The charge is committed here rather than left to the next insert. The text
    /// the list held is gone, and with it the record behind each row and the
    /// strings that record holds; a bound that counts bytes it no longer holds
    /// would refuse a later insert the cap could have taken, and [`entry_charge`]
    /// measures both sides so the commit and the measure cannot disagree.
    /// [`PROFILE_CACHE_TEXT_CAP`] is the bound this lowers and it can only go down,
    /// so no refusal changes and nothing new is reported.
    ///
    /// The sweep runs as it does at the head of [`ProfileCache::get`], standing in
    /// for the pin's sixty-second timer, which would have purged an expired entry
    /// before this one could clear it. `false` when the key holds nothing, which
    /// 854's failed `TryGetValue` answers the same way and its `if` skips.
    pub fn clear_classifieds(&mut self, id: Uuid, now: Instant) -> bool {
        self.sweep(now);
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        let before = entry_charge(&entry.value);
        entry.value.classifieds_lists = None;
        entry.value.classifieds = None;
        let after = entry_charge(&entry.value);
        if before != after {
            self.text_bytes = self.text_bytes.saturating_sub(before).saturating_add(after);
        }
        true
    }

    /// `RequestAvatarProperties`' 1685-1701: put the asker in the entry's
    /// `ClientsWaitingProps`, creating the entry when the key holds nothing.
    ///
    /// `Some(generation)` when the asker is now in the list and the caller must
    /// fetch, carrying the generation this admission was handed, and `None` when
    /// it is not and the caller must fetch nothing and send nothing: 1689-1690's
    /// `Contains` test answers a second ask about an avatar already being fetched
    /// with no packet and no request, and 1697-1701's `AddOrUpdate` answers a key
    /// the cache refused for the same reason, since an entry that holds nothing is
    /// never settled and no one would ever be told.
    ///
    /// The generation is what the caller hands back to
    /// [`ProfileCache::settle_props`], and it stands in for the pin's lock rather
    /// than adding a bound: `ProcessLocalRequests` (`UserProfileModule.cs` 82-94)
    /// holds `m_asyncLocalRequestsLock` across each complete drain, so a fetch and
    /// its 160-172 cache write are one critical section and two reads of one
    /// avatar are never in flight beside each other. Ferroan's fetch is a future
    /// and [`MAX_PROFILE_FETCHES`] admits several at a time, so the ordering is
    /// restored on the **write** instead: an answer admitted before the one that
    /// last settled an entry is refused there. Nothing is serialized, so a viewer
    /// is never held behind a fetch that will not answer — which is what
    /// `a_second_ask_during_the_first_fetch_fans_the_pair_out_to_the_waiting_viewer`
    /// in `src/main.rs` requires, the second request finishing while the first
    /// stays parked.
    ///
    /// The list is bounded by [`MAX_PROFILE_WAITERS`], which the pin's set is
    /// not, and the ninth viewer's refusal is reported under
    /// `region.avatar-profile-waiters`;
    /// [docs/limits/region.avatar-profile-waiters.md](../../../docs/limits/region.avatar-profile-waiters.md)
    /// records the divergence and the figure.
    pub fn add_waiting(&mut self, id: Uuid, avatar: Uuid, now: Instant) -> Option<u64> {
        self.sweep(now);
        if self.entries.contains_key(&avatar) {
            if self
                .entries
                .get(&avatar)
                .is_some_and(|entry| entry.value.waiting.contains(&id))
            {
                // 1689-1690: the viewer is already waiting on this avatar, so no
                // second request is pushed and the first one's packets are the
                // only ones this ask ever raises.
                return None;
            }
            if self
                .entries
                .get(&avatar)
                .is_some_and(|entry| entry.value.waiting.len() >= MAX_PROFILE_WAITERS)
            {
                let observed = self.entries.get(&avatar).map_or(0u64, |entry| {
                    u64::try_from(entry.value.waiting.len() + 1).unwrap_or(u64::MAX)
                });
                ferroan_diag::refuse(
                    ferroan_diag::REGION_AVATAR_PROFILE_WAITERS,
                    Kind::Hard,
                    MAX_PROFILE_WAITERS as u64,
                    observed,
                    "avatar-properties",
                );
                return None;
            }
            self.rewrite(&avatar, |entry| entry.waiting.push(id));
            return Some(self.next_generation());
        }
        // 1697-1700: the key held nothing, so the entry is new, the set it holds
        // is a fresh one holding this one viewer, and `AddOrUpdate` sets the
        // expiry. The cache's own caps are tested here rather than left to
        // [`ProfileCache::insert`] so that a refusal reports the same route the
        // other inserts do and answers as 1690 answers it.
        let mut value = ProfileCacheEntry::default();
        value.waiting.push(id);
        if let Some((limit, observed)) = self.refusal(&avatar, entry_charge(&value)) {
            ferroan_diag::refuse(
                ferroan_diag::REGION_PROFILE_CACHE,
                Kind::Hard,
                limit,
                observed,
                "profiles",
            );
            return None;
        }
        self.insert(avatar, value, now);
        Some(self.next_generation())
    }

    /// The generation the next admitted ask carries: [`ProfileCache::admissions`]
    /// added to one, so the first admitted ask is `1` and no admission is ever
    /// `0`, which is a fresh [`Entry`]'s own `settled`.
    ///
    /// `saturating_add` because the counter is unbounded and a bound on it would
    /// be a bound nobody reported. At `u64::MAX` — two to the sixty-fourth
    /// admitted ask — generations stop advancing and [`ProfileCache::settle_props`]
    /// then refuses every answer against an entry already settled at `MAX`, which
    /// is the safe direction: a viewer hears nothing rather than hearing a page
    /// that may be stale.
    fn next_generation(&mut self) -> u64 {
        self.admissions = self.admissions.saturating_add(1);
        self.admissions
    }

    /// `ProcessRequest`'s 165-167: the waiting list taken out of the entry and
    /// left empty, so the next ask about this avatar takes the cache-hit path at
    /// 1663 rather than waiting again. `None` when the key holds nothing, which
    /// 164's failed `TryGetValue` reaches with a null `clients` and 186's
    /// `clients is null` branch answers by sending to the asker alone.
    pub fn take_waiting(&mut self, avatar: Uuid, now: Instant) -> Option<Vec<Uuid>> {
        self.sweep(now);
        let entry = self.entries.get_mut(&avatar)?;
        let before = entry_charge(&entry.value);
        let waiting = std::mem::take(&mut entry.value.waiting);
        // The charge is committed here as [`ProfileCache::clear_classifieds`]
        // commits it: the ids are gone from the entry, and a bound that counted
        // bytes it no longer held would refuse a later insert the cap could have
        // taken.
        let after = entry_charge(&entry.value);
        self.text_bytes = self.text_bytes.saturating_sub(before).saturating_add(after);
        Some(waiting)
    }

    /// `ProcessRequest`'s 165-171: the worker's answer written over the entry the
    /// waiting list belongs to, its expiry reset by the `AddOrUpdate` at 171, and
    /// the waiting list returned for the caller to fan out over.
    ///
    /// The five fields are assigned over the entry the key holds and the other
    /// four are left where they lie, because 163-164's two-argument `TryGetValue`
    /// (`ExpiringCacheOS.cs` 286-294, no purge and no expiry test) hands back a
    /// reference into the cache and the lock block edits that instance: a
    /// classifieds list or a picks list an earlier request cached beside the
    /// answer is the same object's and survives. [`ProfileCache::insert`] would
    /// store the caller's value whole and lose them.
    ///
    /// A key that holds nothing by the time the answer lands — it expired in the
    /// five minutes the fetch took, or the cache refused the entry the waiting
    /// list went into — takes 163's `!TryGetValue` arm and a fresh entry, which
    /// is the cap-checked [`ProfileCache::insert`].
    ///
    /// `generation` is the admission [`ProfileCache::add_waiting`] handed this
    /// answer's caller, and an entry already settled at or past it is **not**
    /// written: `None` comes back, the waiting list is left where it lies, and
    /// nothing is sent. That is the pin's lock, restored on the write. At the pin
    /// `ProcessLocalRequests` (`UserProfileModule.cs` 82-94) holds
    /// `m_asyncLocalRequestsLock` across each complete drain, so a fetch and its
    /// 160-172 cache write are one critical section and the ordering the viewer
    /// sees is the ordering the reads were admitted in. Here several fetches are
    /// in flight at once under [`MAX_PROFILE_FETCHES`], and without this an answer
    /// to a read started **before** an edit lands after the answer to the read
    /// that followed it, replacing the refreshed page with the old one for the
    /// rest of [`PROFILE_CACHE_EXPIRE`]. The asker is still answered with its own
    /// fetched page — `avatar_properties.rs` builds the reply from `settled` and
    /// not from the entry — so what the refusal withholds is the cache write and
    /// the 200-215 fan-out, and the fan-out is withheld because the settle that
    /// stamped the entry higher already raised it.
    pub fn settle_props(
        &mut self,
        avatar: Uuid,
        settled: SettledProfile,
        generation: u64,
        now: Instant,
    ) -> Option<Vec<Uuid>> {
        // Ahead of the take, so a refused answer leaves the waiting list standing
        // for whoever else is on it rather than emptying a list it will not fan
        // out over. A fresh entry's `settled` is `0` and no generation is, so the
        // first answer to an entry always writes.
        if self
            .entries
            .get(&avatar)
            .is_some_and(|entry| entry.settled >= generation)
        {
            return None;
        }
        // The list comes out through [`ProfileCache::take_waiting`], which folds
        // the removal's charge back into `text_bytes` the way
        // [`ProfileCache::clear_props`] and [`ProfileCache::rewrite`] fold every
        // other edit's. Taking the ids with `std::mem::take` and letting
        // [`ProfileCache::settle_in_place`] measure `before` from the entry
        // *after* the take cancels the fold: the ids are gone from what it
        // measures, so every settled fetch strands the list's charge for good and
        // [`PROFILE_CACHE_TEXT_CAP`] drifts up until it refuses an insert for bytes
        // the cache no longer holds. The asker is already on the list when the
        // answer lands — `avatar_properties.rs` pushes the asker's own id before
        // the fetch — so this is every settle and not only a coalesced one.
        let waiting = self.take_waiting(avatar, now);
        // The five fields 165-171's lock block writes over the entry the key holds.
        // The four a settled answer carries no value for are `Default` in the value
        // built here, which is what the `insert` arm below stores whole, and are
        // left where they lie by [`ProfileCache::settle_in_place`], which copies
        // only these five over an entry that already holds.
        let value = ProfileCacheEntry {
            props: settled.props,
            born: settled.born,
            membership_type: settled.membership_type,
            flags: settled.flags,
            avatar_groups: settled.avatar_groups,
            ..ProfileCacheEntry::default()
        };
        if self.entries.contains_key(&avatar) {
            self.settle_in_place(&avatar, value, generation, now);
        } else {
            self.insert(avatar, value, now);
            self.set_settled(&avatar, generation);
        }
        waiting
    }

    /// `AvatarPropertiesUpdate`'s 1620-1623: the cached entry's properties and its
    /// waiting list cleared where the entry lies, so the refresh
    /// `RequestAvatarProperties` raises at 1626 asks the service again and the
    /// viewers already waiting on it wait for that refresh rather than for an
    /// answer that will never come. `false` when the key holds nothing, which
    /// 1620's failed `TryGetValue` skips and whose `if` then does nothing.
    ///
    /// The four other fields are left alone. 1621-1622 names two assignments and
    /// the pin's entry is a class, so `born`, `membershipType`, `flags` and
    /// `avatarGroups` keep the values the last worker wrote — which is why the
    /// refresh at 1626 rewrites all five and the cache-hit path at 1663 tests
    /// `uce.props` alone.
    pub fn clear_props(&mut self, avatar: Uuid, now: Instant) -> bool {
        self.sweep(now);
        let Some(entry) = self.entries.get_mut(&avatar) else {
            return false;
        };
        let before = entry_charge(&entry.value);
        entry.value.props = None;
        entry.value.waiting.clear();
        let after = entry_charge(&entry.value);
        self.text_bytes = self.text_bytes.saturating_sub(before).saturating_add(after);
        true
    }

    /// Run `edit` over the entry the key holds in place, resetting nothing and
    /// committing the charge the edit moved. `false` when the key holds nothing,
    /// which every caller here has already tested for and which cannot happen
    /// between the test and this call: both hold the one [`MutexGuard`].
    fn rewrite(&mut self, avatar: &Uuid, edit: impl FnOnce(&mut ProfileCacheEntry)) -> bool {
        let Some(entry) = self.entries.get_mut(avatar) else {
            return false;
        };
        let before = entry_charge(&entry.value);
        edit(&mut entry.value);
        let after = entry_charge(&entry.value);
        self.text_bytes = self.text_bytes.saturating_sub(before).saturating_add(after);
        true
    }

    /// [`ProfileCache::settle_props`]'s in-place half: the expiry reset, the five
    /// fields assigned over the entry the key holds, and the generation stamped as
    /// the highest that has written here.
    fn settle_in_place(
        &mut self,
        avatar: &Uuid,
        value: ProfileCacheEntry,
        generation: u64,
        now: Instant,
    ) {
        let Some(entry) = self.entries.get_mut(avatar) else {
            return;
        };
        let before = entry_charge(&entry.value);
        // 171's `AddOrUpdate(key, uce, PROFILECACHEEXPIRE)`: an entry that holds
        // takes a fresh expiry, so a viewer that keeps asking about an avatar
        // whose fetch keeps failing keeps the entry alive.
        entry.expires = now + PROFILE_CACHE_EXPIRE;
        entry.value.props = value.props;
        entry.value.born = value.born;
        entry.value.membership_type = value.membership_type;
        entry.value.flags = value.flags;
        entry.value.avatar_groups = value.avatar_groups;
        entry.settled = generation;
        let after = entry_charge(&entry.value);
        self.text_bytes = self.text_bytes.saturating_sub(before).saturating_add(after);
    }

    /// Stamp the generation that wrote over an entry, for the
    /// [`ProfileCache::settle_props`] arm that takes 163's `!TryGetValue` and
    /// rebuilds the entry through [`ProfileCache::insert`], which carries over
    /// whatever stamp the key held and so leaves a fresh entry at `0`. A key that
    /// holds nothing by now — the insert was refused, or the entry expired between
    /// the two calls — has no stamp to take and takes none.
    fn set_settled(&mut self, avatar: &Uuid, generation: u64) {
        if let Some(entry) = self.entries.get_mut(avatar) {
            entry.settled = generation;
        }
    }

    /// The bound an insert would hit, as `(limit, observed)`, or `None` when the
    /// insert lands: the entry cap first — a new key at the cap — then the text
    /// bound's total.
    pub fn refusal(&self, id: &Uuid, charge: u64) -> Option<(u64, u64)> {
        if !self.entries.contains_key(id) && self.entries.len() >= PROFILE_CACHE_CAP {
            return Some((
                PROFILE_CACHE_CAP as u64,
                u64::try_from(self.entries.len() + 1).unwrap_or(u64::MAX),
            ));
        }
        let total = self.total_if_inserted(id, charge);
        if total > PROFILE_CACHE_TEXT_CAP {
            return Some((PROFILE_CACHE_TEXT_CAP, total));
        }
        None
    }

    fn total_if_inserted(&self, id: &Uuid, charge: u64) -> u64 {
        match self.entries.get(id) {
            Some(old) => self
                .text_bytes
                .saturating_sub(entry_charge(&old.value))
                .saturating_add(charge),
            None => self.text_bytes.saturating_add(charge),
        }
    }

    /// `Purge` (`ExpiringCacheOS.cs` 101-144) at the lazy tick: entries whose
    /// expiry is strictly before `now` go, the timer re-arms sixty seconds later
    /// while entries remain, and it disposes when the cache empties, to be armed
    /// again by the next insert.
    fn sweep(&mut self, now: Instant) {
        if !self.purge_at.is_some_and(|at| now >= at) {
            return;
        }
        let mut freed = 0u64;
        self.entries.retain(|_, entry| {
            if entry.expires >= now {
                true
            } else {
                freed = freed.saturating_add(entry_charge(&entry.value));
                false
            }
        });
        self.text_bytes = self.text_bytes.saturating_sub(freed);
        if self.entries.is_empty() {
            self.purge_at = None;
        } else {
            self.purge_at = Some(now + PROFILE_CACHE_PURGE);
        }
    }

    /// The entries held, for a test's count and for the connector's own status.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// [`ProfileCache::len`] is zero.
    pub fn is_empty(&self) -> bool {
        self.entries.len() == 0
    }
}

/// The pin's pair of classifieds dictionaries, [`UserProfileModule.cs` 57-58],
/// held as one map of classified id to `(owner, interest)`.
///
/// One map and not two because the pin's two are never apart: 535-539 adds an id
/// to `m_classifiedCache` and to `m_classifiedInterest` inside the same
/// `if (!ContainsKey)`, 541 and 593 then increment the count unconditionally, and
/// 624-625 removes both inside the same `if`. A state where one holds an id the
/// other does not is unreachable, so the pair is one key and one value.
///
/// The two are companion state and neither has an expiry of its own — see
/// [`MAX_CLASSIFIED_IDS`] for the bound Ferroan adds and what it costs. They are
/// also **not** part of [`ProfileCache`]: the books outlive an entry the cache
/// swept, so a (43) for an id whose avatar's entry expired still finds its owner
/// at 611-614 and re-fetches from the service, which is the pin's behaviour and
/// would not survive a shared map.
#[derive(Clone, Default)]
pub struct ClassifiedBooks {
    books: HashMap<Uuid, (Uuid, i32)>,
}

impl ClassifiedBooks {
    /// 535-541 and 587-593, the two writers, which are one body over two sources:
    /// `ClassifiedsRequest`'s cached-list loop and its service-row loop. An id
    /// the books do not hold enters with the avatar it was listed for and a
    /// count of zero, and
    /// the count is then incremented whatever happened before — so the first note
    /// leaves one and the second two.
    ///
    /// `false` when the bound refused the note and the id is not tracked, which is
    /// [`MAX_CLASSIFIED_IDS`]'s only consequence: the (43) for that id finds no
    /// book entry and 611's `target` stays the asker.
    pub fn note_listed(&mut self, classified: Uuid, owner: Uuid) -> bool {
        if !self.books.contains_key(&classified) {
            if self.books.len() >= MAX_CLASSIFIED_IDS {
                ferroan_diag::refuse(
                    ferroan_diag::REGION_CLASSIFIED_INTEREST,
                    Kind::Hard,
                    MAX_CLASSIFIED_IDS as u64,
                    u64::try_from(self.books.len() + 1).unwrap_or(u64::MAX),
                    "profiles",
                );
                return false;
            }
            self.books.insert(classified, (owner, 0));
        }
        // 541 and 593's `m_classifiedInterest[kvpkey]++`. Saturating and not
        // wrapping: a count that left `i32::MAX` would come back negative, never
        // satisfy 622's `== 0`, and leave the id in the books forever, which is
        // the leak the cap is already standing against. The pin's `++` in an
        // unchecked context wraps, and no reachable viewer reaches 2^31 reads of
        // one avatar's classifieds.
        if let Some(held) = self.books.get_mut(&classified) {
            held.1 = held.1.saturating_add(1);
        }
        true
    }

    /// 614-628, the (43)'s drain and the only reader of both dictionaries.
    /// `Some(owner)` when the id was held: the count comes down one and, at zero,
    /// the id leaves the books. `None` when it was not, which leaves the caller's
    /// `target` the asker as 610 set it.
    ///
    /// The pin decrements and *then* tests `== 0`, so a count already at zero
    /// would come back at −1 and the id would never be removed. No reachable
    /// state holds zero — every writer ends at one or more (541 and 593) and
    /// every drain removes at zero (622-626) — so the two agree on every state
    /// the pin can reach, and [`i32::saturating_sub`] is what Ferroan does on the
    /// one it cannot.
    pub fn take_owner(&mut self, classified: Uuid) -> Option<Uuid> {
        let (owner, interest) = *self.books.get(&classified)?;
        let interest = interest.saturating_sub(1);
        if interest == 0 {
            self.books.remove(&classified);
        } else if let Some(held) = self.books.get_mut(&classified) {
            held.1 = interest;
        }
        Some(owner)
    }

    /// The ids held, for a test's count and for the connector's own status.
    pub fn len(&self) -> usize {
        self.books.len()
    }

    /// [`ClassifiedBooks::len`] is zero.
    pub fn is_empty(&self) -> bool {
        self.books.len() == 0
    }
}

/// No `Debug`: the endpoint is a configured service address.
#[derive(Clone, Default)]
pub struct ProfilesClient {
    source: Option<Source>,
    cache: Arc<Mutex<ProfileCache>>,
    /// The pin's `m_classifiedCache` and `m_classifiedInterest` (57-58), as
    /// [`ClassifiedBooks`]. Its own mutex and not the cache's, because the (43)
    /// takes the two in separate critical sections (613-629 and 631-649) and
    /// because the books have no expiry to share.
    books: Arc<Mutex<ClassifiedBooks>>,
    /// [`user_management_seeded`] for the config this client was built from, read
    /// once here because [`UserProfileModule.RegionLoaded`] reads it once too
    /// (`UserProfileModule.cs` 370). [`Self::subscribed`] is the pair.
    user_management: bool,
    /// `m_allowUserProfileWebURLs` (`UserProfileModule.cs` 65), whose field
    /// initializer is `true` and whose `Initialise` reads the key at 306 with that
    /// same default. [`Self::allow_web_urls`] is the read.
    allow_web_urls: bool,
}

#[derive(Clone)]
struct Source {
    /// `OSHTTPURI.URI` (`GridInfo.cs` 84), the absolute form of the configured
    /// text, which `UserProfileModule.Initialise` 304 writes back into
    /// `ProfileServerUri` and `PostToService` posts to.
    endpoint: String,
    /// `OSHTTPURI.Host` (`GridInfo.cs` 79), the `DnsSafeHost` of that text in
    /// lower case: the name 297 resolves and [`ProfilesClient::settle`] asks the
    /// resolver for.
    host: String,
    http: reqwest::Client,
}

/// The two shared user-management classes the pin's loader can seed, and the
/// `[Modules]` key value each of them enables on.
const USER_MANAGEMENT_BASIC: &str = "BasicUserManagementModule";
const USER_MANAGEMENT_HG: &str = "HGUserManagementModule";

/// The node id `OpenSim.Region.CoreModules.addin.xml` 44 gives
/// `UserProfileModule`: `<RegionModule id="UserProfilesModule" …>`. It is the
/// `<RegionModule>` element and not a `<SharedRegionModule>` one, so
/// `RegionModulesControllerPlugin.cs` 114-119 files it in `m_nonSharedModules`
/// and 348's loop is the one that constructs it — the loop whose 353-357 reads
/// `Setup_UserProfilesModule` and `continue`s on the literal `disabled`.
const USER_PROFILES_MODULE: &str = "UserProfilesModule";

/// `RegionModulesControllerPlugin.cs` 353-357's skip for one node id: the
/// non-shared loop reads `[Modules] Setup_<ID>` and drops the node when the text
/// is exactly `disabled`, so the class is never constructed.
///
/// The comparison is against the literal and nothing else. A value that is not
/// `disabled` reaches 360-366, which splits a `[port/][class]` form and takes the
/// port as the constructor argument, so `Setup_UserProfilesModule=9001` and
/// `Setup_UserProfilesModule=SomeOtherClass` both still construct the module.
/// `CheckModuleEnabled` (256-284) is the *shared* loop's wider test and is not
/// the one this id goes through.
fn module_disabled(config: &Config, id: &str) -> bool {
    config
        .get("Modules", &format!("Setup_{id}"))
        .is_some_and(|text| text == "disabled")
}

/// Whether `RegionLoaded` finds an `IUserManagement` to hold, which is the half of
/// its 370-376 disable that is not the profile section's own.
///
/// `UserProfileModule.RegionLoaded` (363-380) asks
/// `Scene.RequestModuleInterface<IUserManagement>()` and, on `null`, logs "User
/// Management Module not loaded. Profiles Disabled", sets `Enabled = false` and
/// returns **before** 378 subscribes `OnNewClient` — so the four registrations at
/// 433, 439, 440 and 445 never happen, `OnUserInfoRequest` stays null and
/// `HandleUserInfoRequest` (9546-9553) takes its `else` and sends the fixed
/// `(false, true, "")` at 9552 without contacting a service.
///
/// Who answers that interface is decided by two `Initialise` guards, one per
/// class, and both read the same `[Modules] UserManagementModule` key
/// (`RegionModulesControllerPlugin.cs` 149-184 instantiates every shared module it
/// discovers and skips one whose `Setup_<ID>` reads `disabled` at 157-158; the two
/// ids are `OpenSim.Region.CoreModules.addin.xml` 56-57):
///
/// - `UserManagementModule.Initialise` (95-104) reads the key with **its own
///   `Name` as the default** and enables when the text equals that `Name`, which
///   is `"BasicUserManagementModule"` (111-114). An absent key therefore enables
///   it and a present one has to match.
/// - `HGUserManagementModule.Initialise` (46-55) reads the key with a **`null`
///   default** and compares against its own `Name`, `"HGUserManagementModule"`
///   (57-59), so only that value enables it. Both shipped configs that set the key
///   set that string (`GridHypergrid.ini` 32, `StandaloneHypergrid.ini` 28).
///
/// Exactly one of the two can seed, since one key cannot equal two names, and a
/// third name seeds neither. The rule and its two shipped configs are already
/// written out at `owner_name_drive.rs` 155-175 for the same two ids; this is the
/// first code that reads the key, and the reason is the profiles module's rather
/// than the name seams'.
fn user_management_seeded(config: &Config) -> bool {
    let named = config.get("Modules", "UserManagementModule");
    // 157-158: a node the loader skips is never instantiated, so its `Initialise`
    // never runs and the class it would have seeded is not held.
    let skipped = |id: &str| module_disabled(config, id);
    // The basic class's default is its own `Name`, so an absent key enables it;
    // the hypergrid class's default is `null`, so only that value enables it.
    let basic =
        matches!(named, None | Some(USER_MANAGEMENT_BASIC)) && !skipped("UserManagementModule");
    let hypergrid = named == Some(USER_MANAGEMENT_HG) && !skipped("HGUserManagementModule");
    basic || hypergrid
}

impl ProfilesClient {
    /// `UserProfileModule.Initialise` (275-315): no `[UserProfiles]` section
    /// leaves the module off, and so does a section whose `ProfileServiceURL` is
    /// empty or absent — the pin's two `Enabled = false` returns at 284 and 293.
    /// Ahead of both sits the loader's own disable, `[Modules]
    /// Setup_UserProfilesModule=disabled`, which stops `Initialise` ever running
    /// (`RegionModulesControllerPlugin.cs` 348-357) and so leaves the module off
    /// whatever the section says.
    ///
    /// What follows is the syntax half of `new OSHTTPURI(ProfileServerUri, true)`
    /// (297, `GridInfo.cs` 57-102): a text `new Uri` throws on (96-101), a text
    /// whose scheme is neither HTTP nor HTTPS (75-76) and a text with no host all
    /// leave `IsValidHost` clear, and Ferroan refuses them here for the same
    /// reason the pin throws at 301 — the region does not start. The DNS half is
    /// [`Self::settle`], which runs at startup and is the one this method cannot
    /// carry, because it is synchronous and the region's resolver is not.
    ///
    /// `AllowUserProfileWebURLs` (306) is read here too, at 306's own place in
    /// `Initialise`: after the URI is settled and before `Enabled = true`. It
    /// gates the web images the module fetches for a classifieds or a pick
    /// snapshot, which nothing on this path fetches, and since Q921 the (171)'s
    /// `ProfileURL`, which [`Self::allow_web_urls`] answers.
    pub fn from_config(config: &Config) -> Result<Self, RegionConfigError> {
        Self::build(config, &[])
    }

    /// [`Self::from_config`]'s whole composition with the trust anchors a test owns.
    ///
    /// Production passes none, which leaves `webpki-roots` in place; a test that
    /// stands up a secure source of its own passes that source's certificate and
    /// nothing else differs, [`profile_client`] stating why that matters. It is
    /// `#[cfg(test)]` and private, so no production caller can reach it.
    #[cfg(test)]
    fn from_config_with_roots(
        config: &Config,
        roots: &[reqwest::Certificate],
    ) -> Result<Self, RegionConfigError> {
        Self::build(config, roots)
    }

    /// The body of [`Self::from_config`], with the trust anchors [`profile_client`]
    /// is given.
    fn build(config: &Config, roots: &[reqwest::Certificate]) -> Result<Self, RegionConfigError> {
        // Read before the three early returns below, which leave the module off and
        // so leave [`Self::subscribed`] false whatever this says. `allow_web_urls`
        // is read before them for the same reason in reverse: 306 runs after all
        // three, so a module that is off keeps its field initializer `true` (65)
        // and so does one of them.
        let user_management = user_management_seeded(config);
        // The loader's own disable, ahead of the section's: `RegionModulesControllerPlugin.cs`
        // 348-357 `continue`s past the node before it constructs anything, so
        // `UserProfileModule.Initialise` (275-315) never runs and neither does
        // `RegionLoaded`'s 378 subscription. `Enabled` is therefore still the field
        // default `false`, the four registrations at 433-445 never happen, and the
        // region answers the (399) through `HandleUserInfoRequest`'s `else` at
        // `LLClientView.cs` 9549-9553 with `SendUserInfoReply(false, true, "")` —
        // the fixed triple and no service call. The section's own text is never
        // read, so a `ProfileServiceURL` that would be refused below, or that
        // [`Self::settle`] could not resolve, does not stop the region starting:
        // at the pin there is no module to initialise and nothing to resolve.
        if module_disabled(config, USER_PROFILES_MODULE) {
            return Ok(Self {
                user_management,
                allow_web_urls: true,
                ..Self::default()
            });
        }
        if !config.section_names().any(|name| name == "UserProfiles") {
            return Ok(Self {
                user_management,
                allow_web_urls: true,
                ..Self::default()
            });
        }
        let uri = config
            .get("UserProfiles", "ProfileServiceURL")
            .unwrap_or("")
            .trim();
        if uri.is_empty() {
            return Ok(Self {
                user_management,
                allow_web_urls: true,
                ..Self::default()
            });
        }
        check_uri(uri).map_err(|why| value("UserProfiles", "ProfileServiceURL", why))?;
        // 302-304: the pin replaces the configured text with `tmp.URI`, the
        // `AbsoluteUri` at `GridInfo.cs` 84, and posts to that. `reqwest::Url`
        // canonicalises the same three ways — the host in lower case, the default
        // port dropped, a path's trailing slash present — which is as close as the
        // two parsers get; an IDN host is the one text the two do not spell alike,
        // .NET keeping the Unicode name in `DnsSafeHost` and this keeping the punycode.
        let parsed = reqwest::Url::parse(uri).map_err(|_| {
            value(
                "UserProfiles",
                "ProfileServiceURL",
                "expected an HTTP service URI",
            )
        })?;
        let Some(host) = parsed.host_str() else {
            // `check_uri` has already answered for a URI with no host, so this is
            // the unreachable arm and says so rather than unwrapping.
            return Err(value(
                "UserProfiles",
                "ProfileServiceURL",
                "expected an HTTP service URI",
            ));
        };
        let http = profile_client(roots).map_err(|_| {
            value(
                "UserProfiles",
                "ProfileServiceURL",
                "could not open HTTP client",
            )
        })?;
        // 306, after 304 has replaced the configured text with `tmp.URI` and
        // before `Enabled = true` at 314. `[EstateManagement]
        // AllowRegionRestartFromClient` (`config.rs` 3519-3537) is the same shape
        // and the same reason for it: the field's initializer and the `GetBoolean`
        // default are both `true`, so an absent key leaves it true and only an
        // explicit `false` in a present section turns it off. A value that is
        // neither word throws out of `GetBoolean` and out of `Initialise`, which
        // has no `try` of its own (275-315), so it is a refusal here and not a
        // default.
        let allow_web_urls = match config.get("UserProfiles", "AllowUserProfileWebURLs") {
            None => true,
            Some(text) => match text.trim().to_ascii_lowercase().as_str() {
                "true" => true,
                "false" => false,
                _ => {
                    return Err(value(
                        "UserProfiles",
                        "AllowUserProfileWebURLs",
                        "expected true or false",
                    ));
                }
            },
        };
        Ok(Self {
            source: Some(Source {
                endpoint: parsed.as_str().to_owned(),
                host: host.to_owned(),
                http,
            }),
            cache: Arc::new(Mutex::new(ProfileCache::default())),
            books: Arc::new(Mutex::new(ClassifiedBooks::default())),
            user_management,
            allow_web_urls,
        })
    }

    /// The DNS half of `UserProfileModule.Initialise`'s start-up check
    /// (`UserProfileModule.cs` 294-302): the constructor at 297 resolves the
    /// configured host inside itself (`GridInfo.cs` 86-94, through
    /// `Util.GetHostFromDNS` at `Util.cs` 1774-1818), and a host it did not
    /// resolve throws `UserProfileModule init error` at 301, which leaves the
    /// region not started. A configured profile service whose host does not
    /// resolve therefore does not start a region here either.
    ///
    /// Only this half can refuse. The pin logs one of two lines at 300 — "Could
    /// not resolve ProfileServiceURL" when the text parsed and the host did not
    /// resolve, and "ProfileServiceURL is a invalid host" when the text did not
    /// parse — and [`Self::from_config`] already answers the second, so the
    /// reason this carries is the first line's, in the case this crate's config
    /// refusals use.
    ///
    /// The resolver is [`ferroan_services::grid::SystemDns`], which is
    /// `Util.GetHostFromDNS`, so the answers are the pin's own: an address literal
    /// is answered from the text without a lookup except `IPAddress.Any` and
    /// `IPAddress.IPv6Any`, which 1785-1786 refuse, so a configured `0.0.0.0`
    /// starts no region here either; the first IPv4 of a resolved name wins
    /// (1804-1812); and a resolver that never answers is bounded at
    /// [`ferroan_services::grid::DNS_TIMEOUT`] and reported under
    /// `hypergrid.dns-seconds`, which is the one refusal with no counterpart at
    /// the pin, because the pin gives `Dns.GetHostEntry` no deadline of its own
    /// (`Util.cs` 1794). `Ok(None)` and `Err(())` are the pin's `return null` and
    /// its `catch`, and both leave `IsResolvedHost` clear.
    pub async fn settle(
        &self,
        resolver: &dyn ferroan_services::grid::DnsResolver,
    ) -> Result<(), RegionConfigError> {
        let Some(source) = &self.source else {
            // The module is off, and 284 and 293 resolve nothing.
            return Ok(());
        };
        let resolved = match tokio::time::timeout(
            ferroan_services::grid::DNS_TIMEOUT,
            resolver.lookup(&source.host),
        )
        .await
        {
            Ok(Ok(Some(_))) => true,
            Ok(Ok(None)) | Ok(Err(())) | Err(_) => false,
        };
        if !resolved {
            return Err(value(
                "UserProfiles",
                "ProfileServiceURL",
                "could not resolve ProfileServiceURL",
            ));
        }
        Ok(())
    }

    /// The module's `Enabled`, which every one of the four handlers tests before
    /// it reads anything: the four registrations (`UserProfileModule.cs` 433,
    /// 439, 440 and 445) happen in `OnNewClient`, which the module loader reaches
    /// only while `Initialise` set `Enabled`.
    pub fn registered(&self) -> bool {
        self.source.is_some()
    }

    /// `Enabled` **after** `RegionLoaded`'s third disable (363-380), which is the
    /// state the (399) and the (169) arms test and not [`Self::registered`].
    ///
    /// [`Self::registered`] is `Initialise`'s half alone — the `[UserProfiles]`
    /// section and its `ProfileServiceURL` — and is what Q860's four reads and
    /// Q861's four writes gate on, because each of those eight reaches the service
    /// through `PostToService` and the pin's own guard for them is the registration
    /// in `OnNewClient` (433-445), which 378 only reaches when `Enabled` is still
    /// true. This method is the pair the pin actually tests before answering a
    /// profile request: `Enabled` **and** a held `IUserManagement`. A configured
    /// URL with no user-management module is the case 370-376 exists for, and the
    /// one Q921's FIX names — the region answers the fixed `(false, true, "")` at
    /// `LLClientView.cs` 9552 and posts nothing.
    ///
    /// The divergence between the two is deliberate: widening the other eight to
    /// this method would change what Q860 and Q861 answer on a region that
    /// configures a service and names no user-management module, which is not
    /// this row's to change. This paragraph is the record — `circuit_dispatch.rs`
    /// 508-513 and `user_preferences.rs` 97-100 both point here and nowhere else.
    pub fn subscribed(&self) -> bool {
        self.source.is_some() && self.user_management
    }

    /// `GetUserProfileServerURI`'s local half (1928-1933): the configured
    /// endpoint, and "not foreign". An unregistered connector has no endpoint,
    /// which is the empty string every caller tests with `IsNullOrWhiteSpace`.
    pub fn server_uri(&self) -> &str {
        self.source
            .as_ref()
            .map_or("", |source| source.endpoint.as_str())
    }

    /// [`Self::server_uri`]'s companion: the module's answer to "is this avatar
    /// foreign", true here only in the sense that the question is never asked.
    pub fn is_local(&self) -> bool {
        true
    }

    /// `m_allowUserProfileWebURLs` (65, read at 306), which `ProcessRequest`
    /// tests at 151-152 and `AvatarPropertiesUpdate` at 1764-1765 to blank the
    /// profile's web URL before it goes out.
    ///
    /// Q921 is the first caller. Until it there was nothing on this path that
    /// fetched a web image — the classifieds and the pick snapshots the module's
    /// own comment at 306 names are not ported — so the key changed nothing
    /// observable and was not read; the (171)'s `ProfileURL` is the first field
    /// it reaches, and a region configured with `AllowUserProfileWebURLs = false`
    /// therefore answers an empty one for every avatar.
    pub fn allow_web_urls(&self) -> bool {
        self.allow_web_urls
    }

    /// The shared cache, as a handle every request bridge can hold.
    pub fn cache(&self) -> Arc<Mutex<ProfileCache>> {
        Arc::clone(&self.cache)
    }

    /// The classifieds books, as a handle every request bridge can hold.
    /// `ClassifiedsRequest` writes them where its two loops write a cache entry
    /// (533-542 and 585-594) and the (43) drains them (614-628).
    pub fn books(&self) -> Arc<Mutex<ClassifiedBooks>> {
        Arc::clone(&self.books)
    }

    /// `JsonRpcRequest(ref OSD data, method, uri, jsonId)`
    /// (`JsonRpcRequestManager.cs` 142-184) — the raw-OSD overload the
    /// classifieds and the picks list calls use. `params` goes out as the request's
    /// `params` member and the answer is the reply's `_Result` map, which is the
    /// whole JSON-RPC envelope the service answered; the caller then reads `result`
    /// out of it (`UserProfileModule.cs` 570 and 931).
    ///
    /// The `error` branch's `data = osdtmp` (176) is not carried: every caller
    /// answers its empty reply on the `false` return and never reads `data` again,
    /// so the assignment is dead in all four.
    pub async fn request_osd(
        &self,
        method: &str,
        params: &Osd,
        json_id: &str,
    ) -> Result<Osd, ProfileError> {
        self.request_osd_to(None, method, params, json_id).await
    }

    /// [`Self::request_osd`] with the `uri` `GetUserProfileServerURI` resolved for
    /// this sender rather than the connector's own.
    ///
    /// `JsonRpcRequest`'s third argument is that per-sender URI and nothing else
    /// differs: it reaches `WebUtil.PostToService(uri, request, 10000, true)`
    /// (`JsonRpcRequestManager.cs` 158) into `ServiceOSDRequest(url, …)`
    /// (`WebUtil.cs` 511-514 into 584), which posts the one envelope to `url`.
    /// `UserProfileModule.cs` 844 and 1362 both pass the URI 1918-1934
    /// answered — 1930's `ProfileServerUri` for a local sender and 1922's
    /// `GetUserServerURL` for a foreign one — but only 1362 is reached with a
    /// foreign one. `ClassifiedDelete` 834-838 raises the four writes' one modal
    /// and returns before 844, so 844 runs only on the local answer and the port
    /// reaches it through [`Self::request_osd`]'s `None`. A foreign sender's
    /// pick delete therefore reaches **their** home grid's profile service and
    /// not this region's, and a foreign sender's classified delete reaches no
    /// service at all.
    ///
    /// `None` is the configured endpoint, which is 1930's answer and what a call
    /// whose subject is **local** posts to; the four writes' subject is their own
    /// sender and the (43)'s is its owner, so neither is local by construction.
    /// `Some` is 1922's, already through the
    /// `OSHHTPHost` grammar `GetUserServerURL` runs it through at 915-917 and
    /// 952-954 — [`ferroan_config::grid_info::HostUri`] is that constructor, and
    /// its `URI` always carries a scheme, a host and a port and never a path, a
    /// query or credentials, so what arrives here is a post target and not text.
    /// The client is the connector's own, so the timeout and the redirect rule
    /// (`profile_redirects`, and with it
    /// [region.profile-redirects](../../../docs/limits/region.profile-redirects.md)
    /// and [region.profile-redirect-scheme](../../../docs/limits/region.profile-redirect-scheme.md))
    /// are the ones a local call runs under; only the URL differs.
    pub async fn request_osd_to(
        &self,
        endpoint: Option<&str>,
        method: &str,
        params: &Osd,
        json_id: &str,
    ) -> Result<Osd, ProfileError> {
        let response = self.call(endpoint, method, params, json_id).await?;
        if response.contains_key("error") {
            return Err(ProfileError::Remote);
        }
        Ok(response)
    }

    /// `JsonRpcRequest(ref object parameters, method, uri, jsonId)`
    /// (`JsonRpcRequestManager.cs` 65-122) — the model-object overload the notes
    /// and the pick info calls use. `params` is the model's members
    /// (`OSD.SerializeMembers`), and on success the reply's `result` map is
    /// applied back over that same instance
    /// (`OSD.DeserializeMembers(ref parameters, resultmap)`, 120): a member the
    /// reply does not carry keeps the value the request put there. That is what
    /// makes the recorded missing-pick answer keep its identifiers — the reply at
    /// `fixtures/profiles/service.json` 156 carries `GlobalPos` alone, so the pin
    /// returns the requested pick and creator IDs with the position filled in,
    /// where reading the map into a fresh instance would return two zero UUIDs.
    /// A `result` that is not a map is [`ProfileError::Malformed`], as the pin's
    /// `is not OSDMap resultmap` test makes it.
    pub async fn request_members<T: OsdMembers + Clone>(
        &self,
        method: &str,
        params: &T,
        json_id: &str,
    ) -> Result<T, ProfileError> {
        self.request_members_to(None, method, params, json_id).await
    }

    /// [`Self::request_members`] with the `uri` `GetUserProfileServerURI` resolved
    /// for this sender rather than the connector's own, on the same reading
    /// [`Self::request_osd_to`] carries. 1464, 1501 and 657 are the three calls
    /// that reach it, each passing the URI 1918-1934 answered — and 657 is the one
    /// of the three whose subject is not the asker: `ClassifiedInfoRequest`
    /// resolves the **owner** the books named at 618, so the id its grid is looked
    /// up for is one the circuit never carried. Q921's FIX is what put it there;
    /// until then the (43) posted to the connector's own endpoint and a visiting
    /// owner's classified was asked of this region's service.
    pub async fn request_members_to<T: OsdMembers + Clone>(
        &self,
        endpoint: Option<&str>,
        method: &str,
        params: &T,
        json_id: &str,
    ) -> Result<T, ProfileError> {
        let response = self
            .call(endpoint, method, &params.to_osd(), json_id)
            .await?;
        if response.contains_key("error") {
            return Err(ProfileError::Remote);
        }
        let result = response.get("result");
        if !matches!(result, Osd::Map(_)) {
            return Err(ProfileError::Malformed);
        }
        let mut record = params.clone();
        record.apply_osd(result);
        Ok(record)
    }

    /// The transport, the envelope and the three reads both overloads share:
    /// `PostToService` (`WebUtil.cs` 511-514) into `ServiceOSDRequest` (584-696),
    /// `CanonicalizeResults` (706-743), then `_Result` must be a map
    /// (`JsonRpcRequestManager.cs` 99-104 and 167-172).
    ///
    /// `endpoint` is `JsonRpcRequest`'s `uri` argument and not the connector's own
    /// endpoint: `None` posts to the configured `Source`'s `endpoint` field, which
    /// is 1930's `ProfileServerUri`, and `Some` posts to the URI 1922 resolved for
    /// a foreign sender. An unregistered connector has neither, and the `false` the
    /// pin's transport answers is [`ProfileError::Transport`] here as it is below.
    async fn call(
        &self,
        endpoint: Option<&str>,
        method: &str,
        params: &Osd,
        json_id: &str,
    ) -> Result<Osd, ProfileError> {
        let Some(source) = self.source.as_ref() else {
            return Err(ProfileError::Transport);
        };
        let target = endpoint.unwrap_or(source.endpoint.as_str());
        let mut request = Osd::map();
        request.insert("jsonrpc", Osd::String("2.0".to_owned()));
        request.insert("id", Osd::String(json_id.to_owned()));
        request.insert("method", Osd::String(method.to_owned()));
        request.insert("params", params.clone());
        let body = serialize_json_string(&request).into_bytes();
        let response = source
            .http
            .post(target)
            .header(reqwest::header::CONTENT_TYPE, "application/json-rpc")
            .header(reqwest::header::CONNECTION, "close")
            .header(OPENSIM_REQUEST_ID, request_number().to_string())
            .body(body)
            .send()
            .await
            .map_err(|error| {
                // A chain past [`PROFILE_REDIRECTS`] is the one transport failure
                // that is a bound being hit rather than a service being unreachable,
                // so it leaves a readout; every other failure is the pin's `false`
                // out of `PostToService` and answers the same empty reply. A hop
                // [`profile_redirects`] refused for leaving TLS is not among them:
                // it is stopped and not errored, so the caller gets the 3xx back as
                // an `Ok`, `is_redirect` is false here, and the readout that hop
                // leaves is the one at
                // [region.profile-redirect-scheme](../../../docs/limits/region.profile-redirect-scheme.md).
                if error.is_redirect() {
                    ferroan_diag::refuse(
                        ferroan_diag::REGION_PROFILE_REDIRECTS,
                        Kind::Hard,
                        PROFILE_REDIRECTS as u64,
                        (PROFILE_REDIRECTS + 1) as u64,
                        "profiles",
                    );
                }
                ProfileError::Transport
            })?;
        if !response.status().is_success() {
            return Err(ProfileError::Transport);
        }
        let bytes = read_limited(response).await?;
        let outer = canonicalize(&bytes)?;
        match outer.get("_Result") {
            Osd::Map(map) => Ok(Osd::Map(map.clone())),
            // `WebUtil.ErrorResponseMap` (869-877) answers a failed transport with
            // `Success` and `Message` and no `_Result`, which is the pin's
            // `is not OSDMap response` at 99 and 167.
            _ => Err(ProfileError::Malformed),
        }
    }
}

/// The reply body, read a chunk at a time and stopped at [`MAX_PROFILE_REPLY`].
///
/// `Response::bytes` collects the whole body before any length can be tested, so
/// testing the length afterwards bounds the decode and not the allocation: a
/// service that answers a gigabyte would still cost the region a gigabyte, which
/// is the case [docs/limits/region.profile-reply-bytes.md](../../../docs/limits/region.profile-reply-bytes.md)
/// says this bound closes. `read_limited` in `crates/ferroan-region/src/inventory.rs`
/// is the same shape for the same reason, down to the `saturating_add`. The
/// refusal reports the running total's length, which is the body's length up to
/// the chunk that crossed the bound and not necessarily its whole length: the read
/// stops there, so the rest is never taken.
async fn read_limited(mut response: reqwest::Response) -> Result<Vec<u8>, ProfileError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| ProfileError::Transport)?
    {
        let next = bytes.len().saturating_add(chunk.len());
        if next > MAX_PROFILE_REPLY {
            ferroan_diag::refuse(
                ferroan_diag::REGION_PROFILE_REPLY_BYTES,
                Kind::Hard,
                MAX_PROFILE_REPLY as u64,
                next as u64,
                "profiles",
            );
            return Err(ProfileError::Body(next as u64));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// `CanonicalizeResults` (`WebUtil.cs` 706-743): the four default members
/// `Success`, `success`, `_RawResult` and `_Result`, the two bare words, and a
/// body that parses to a map becoming `_Result`. A body that does not parse is not
/// an error here — "we're just guessing anyway" (738) — and leaves `_Result` the
/// empty map, which the caller's `is not OSDMap` test passes and whose missing
/// `result` then fails. The two bare words both leave it empty, so both reach the
/// caller as the same malformed answer.
fn canonicalize(bytes: &[u8]) -> Result<Osd, ProfileError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ProfileError::Malformed)?;
    let mut outer = Osd::map();
    outer.insert("Success", Osd::Boolean(true));
    outer.insert("success", Osd::Boolean(true));
    outer.insert("_RawResult", Osd::String(text.to_owned()));
    outer.insert("_Result", Osd::map());
    if bare_word(text) == Some(false) {
        outer.insert("Success", Osd::Boolean(false));
        outer.insert("success", Osd::Boolean(false));
        return Ok(outer);
    }
    match deserialize_json(bytes, MAX_RPC_DEPTH) {
        Ok(Osd::Map(map)) => {
            outer.insert("_Result", Osd::Map(map));
        }
        // A reply past the nesting cap is the one failure here that is not a
        // parse failure to guess past: the decoder returns it distinctly
        // (`crates/ferroan-services/src/profiles/wire/parse.rs` 312) and a bound
        // has to leave a readout (`docs/LIMITS.md`). The id is the one the
        // service's own request side already reports under — the same 128 levels
        // over the same JSON-RPC document — and the row is
        // [docs/limits/profiles.rpc-depth.md](../../../docs/limits/profiles.rpc-depth.md).
        // The refusal leaves `_Result` the empty map, so the caller answers the
        // same malformed reply a body that does not parse does.
        Err(JsonError::Depth) => {
            ferroan_diag::refuse(
                ferroan_diag::PROFILES_RPC_DEPTH,
                Kind::Hard,
                MAX_RPC_DEPTH as u64,
                (MAX_RPC_DEPTH + 1) as u64,
                "profiles",
            );
        }
        // A body that parses to something other than a map, and one that does not
        // parse at all, are the guess `CanonicalizeResults` (738) makes: `_Result`
        // stays empty and the caller's `is not OSDMap` test fails.
        Ok(_) | Err(_) => {}
    }
    Ok(outer)
}

/// `UUID.Random().ToString()`, the `jsonId` all four call sites pass
/// (`UserProfileModule.cs` 563, 924, 1060 and 1419).
pub fn random_json_id() -> String {
    Uuid::new_v4().to_string()
}

/// `WebUtil.OSHeaderRequestID` (`WebUtil.cs` 113 at Pin10), the header
/// `ServiceOSDRequest` adds to every outgoing service call (649).
const OPENSIM_REQUEST_ID: &str = "opensim-request-id";

/// `WebUtil.RequestNumber` (107), the process-wide counter `ServiceOSDRequest`
/// reads before the call (586) and writes back after it, so the region's first
/// profile call carries `0`. The pin's is a plain `static int` reached from one
/// thread at a time; every bridge here is a task, so the counter is atomic and
/// each call carries the value `fetch_add` returned before it.
static REQUEST_NUMBER: AtomicU64 = AtomicU64::new(0);

/// The id the next service call carries.
fn request_number() -> u64 {
    REQUEST_NUMBER.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    use tokio::sync::mpsc::UnboundedReceiver;

    /// What one request reached the stub with.
    struct Captured {
        headers: Vec<(String, String)>,
        body: String,
    }

    /// A serving task that stops with the test that started it.
    ///
    /// Dropping a `JoinHandle` detaches its task rather than cancelling it, so a
    /// stub below that spawns a listener and throws the handle away leaves it
    /// serving until its runtime ends. Holding the handle in a guard whose `Drop`
    /// aborts the task makes the test's own scope the bound on the work it
    /// started. `currency.rs` 618-635 states the rule at length and `estate.rs`
    /// 1555-1563 carries the guard under the same name; the three are not
    /// shared, because a private item of one module's `#[cfg(test)]` block is
    /// not in another's.
    struct Server(tokio::task::JoinHandle<()>);

    impl Drop for Server {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    /// The envelope [`stub`] answers: one classified, the shape the service's own
    /// `avatarclassifiedsrequest` answers (`crates/ferroan-services/src/profiles/
    /// service.rs` 113), whose id the read below reaches as text and not as an
    /// `Osd::Uuid`.
    const CANNED: &str = r#"{"result":[{"classifieduuid":"00000000-0000-0000-0000-00000000000a","name":"East Ad"}]}"#;

    /// A stub of the profiles service's one route: it answers the canned envelope
    /// and hands the request it was sent back to the test. It is routed on the
    /// path the real service routes, so a client whose endpoint drifts is answered
    /// 404 rather than the canned body on a path nothing serves.
    async fn stub() -> (std::net::SocketAddr, UnboundedReceiver<Captured>, Server) {
        stub_with(CANNED.to_owned()).await
    }

    /// The stub with a body the test's own, for the probe that needs a reply past
    /// [`MAX_PROFILE_REPLY`]. The handler clones the body into the future rather
    /// than moving it out of the closure, so the closure stays `Fn` and axum's
    /// `Handler` bound holds; the request body it extracts is `sent`.
    async fn stub_with(
        body: String,
    ) -> (std::net::SocketAddr, UnboundedReceiver<Captured>, Server) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Captured>();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let app = axum::Router::new().route(
                "/",
                axum::routing::post(move |headers: axum::http::HeaderMap, sent: String| {
                    let tx = tx.clone();
                    let body = body.clone();
                    async move {
                        let _ = tx.send(Captured {
                            headers: headers
                                .iter()
                                .map(|(name, value)| {
                                    (
                                        name.as_str().to_owned(),
                                        value.to_str().unwrap_or_default().to_owned(),
                                    )
                                })
                                .collect(),
                            body: sent,
                        });
                        (
                            axum::http::StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "application/json")],
                            body,
                        )
                    }
                }),
            );
            axum::serve(listener, app).await.unwrap()
        });
        (addr, rx, Server(handle))
    }

    /// How many times a limit id has refused in this process, read out of
    /// `ferroan_diag::metrics()`. The shape `crates/ferroan-region/src/groups.rs`
    /// 5451-5463 gives, which itself names the services groups tests as its other
    /// source; every probe below reads it as a *delta*, because the tests of one
    /// binary share the counter and run at the same time.
    fn limit_hits(id: &str) -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find(|line| {
                line.contains(&format!("limit=\"{id}\"")) && line.contains("action=\"refuse\"")
            })
            .and_then(|line| line.rsplit_once(' '))
            .and_then(|(_, count)| count.parse().ok())
            .unwrap_or(0)
    }

    /// One entry holding `rows` classifieds, for the cache probes. The charge is
    /// [`entry_charge`]'s and nothing else: sixteen bytes an id and the names'
    /// UTF-8 lengths.
    fn entry(rows: usize) -> ProfileCacheEntry {
        ProfileCacheEntry {
            classifieds_lists: Some(
                (0..rows as u128)
                    .map(|index| (Uuid::from_u128(index + 1), format!("ad {index}")))
                    .collect(),
            ),
            ..ProfileCacheEntry::default()
        }
    }

    /// The request the pin's `ServiceOSDRequest` (584-696) sends: the four-member
    /// JSON-RPC envelope, `application/json-rpc`, `Connection: close` and the
    /// `opensim-request-id` header its `RequestNumber` (107) feeds. The reply is
    /// read back through the same `canonicalize` every call goes through, so a
    /// body the stub answered is also a witness that the answer reaches the
    /// caller's `result`.
    #[tokio::test]
    async fn a_call_carries_the_pins_headers_and_envelope() {
        let (addr, mut rx, _server) = stub().await;
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{addr}/\n"
        ))
        .expect("the ini");
        let client = ProfilesClient::from_config(&config).expect("the connector");
        assert!(client.registered(), "the section is there");
        assert_eq!(client.server_uri(), format!("http://{addr}/"));

        let mut params = Osd::map();
        params.insert("creatorId", Osd::Uuid(Uuid::from_u128(0x02)));
        let answer = client
            .request_osd("avatarclassifiedsrequest", &params, "fixed-id")
            .await
            .expect("the call");
        assert!(answer.contains_key("result"), "the envelope came back");

        let captured = rx.recv().await.expect("the request");
        let header = |name: &str| {
            captured
                .headers
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(header("content-type"), Some("application/json-rpc"));
        assert_eq!(header("connection"), Some("close"));
        let request_id = header(OPENSIM_REQUEST_ID).expect("the request id");
        assert!(
            !request_id.is_empty() && request_id.bytes().all(|byte| byte.is_ascii_digit()),
            "the request id is the pin's counter, and not a UUID: {request_id}"
        );

        let body = deserialize_json(captured.body.as_bytes(), MAX_RPC_DEPTH).expect("the body");
        assert_eq!(body.get("jsonrpc").as_string(), "2.0");
        assert_eq!(body.get("id").as_string(), "fixed-id");
        assert_eq!(body.get("method").as_string(), "avatarclassifiedsrequest");
        assert!(
            matches!(body.get("params"), Osd::Map(members) if members.len() == 1),
            "the params are the one member the handler builds"
        );
    }

    /// A stub of the one route answering a status and a `Location`, for the two
    /// redirect probes. As [`stub_with`]'s handler it clones what it needs into the
    /// future rather than moving it out, so the closure stays `Fn` and axum's
    /// `Handler` bound holds.
    async fn redirecting_stub(
        status: axum::http::StatusCode,
        location: String,
    ) -> (std::net::SocketAddr, Server) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let app = axum::Router::new().route(
                "/",
                axum::routing::post(move || {
                    let location = location.clone();
                    async move { (status, [(axum::http::header::LOCATION, location)], "") }
                }),
            );
            axum::serve(listener, app).await.unwrap()
        });
        (addr, Server(handle))
    }

    /// `WebUtil`'s shared handler follows redirects (`WebUtil.cs` 213-214) and
    /// `PostToService`'s client runs on it (601 into 278-285), so a configured URL
    /// that answers a 307 to the profile route is answered at the route. The
    /// destination is where the POST has to land, and only the body it was sent
    /// tells a client that followed the redirect with the POST apart from one that
    /// followed it with a GET: a connector that stopped at the turnstile, or that
    /// dropped the body, loses all four reads for the deployment the redirect
    /// exists for.
    #[tokio::test]
    async fn a_redirected_profile_call_reaches_the_destination_with_its_post() {
        let (dest, mut captured, _dest_server) = stub().await;
        let (turnstile, _turnstile_server) = redirecting_stub(
            axum::http::StatusCode::TEMPORARY_REDIRECT,
            format!("http://{dest}/"),
        )
        .await;
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{turnstile}/\n"
        ))
        .expect("the ini");
        let client = ProfilesClient::from_config(&config).expect("the connector");

        let mut params = Osd::map();
        params.insert("creatorId", Osd::Uuid(Uuid::from_u128(0x02)));
        let answer = client
            .request_osd("avatarclassifiedsrequest", &params, "fixed-id")
            .await
            .expect("the redirected call");
        assert!(
            answer.contains_key("result"),
            "the destination's envelope came back through the redirect"
        );

        let sent = captured.recv().await.expect("the destination's request");
        let body = deserialize_json(sent.body.as_bytes(), MAX_RPC_DEPTH).expect("the body");
        assert_eq!(
            body.get("method").as_string(),
            "avatarclassifiedsrequest",
            "the destination was sent the POST's body and not a bodyless follow: {}",
            sent.body
        );
        assert_eq!(
            sent.headers
                .iter()
                .find(|(key, _)| key == "content-type")
                .map(|(_, value)| value.as_str()),
            Some("application/json-rpc"),
            "the follow kept the content type `ServiceOSDRequest` sets (649)"
        );
    }

    /// The ceiling is the pin's (`WebUtil.cs` 214, `MaxAutomaticRedirections = 10`)
    /// and reqwest counts the same way — the visited list holds the configured URL
    /// and every hop, so ten are followed and the eleventh is refused. A stub that
    /// redirects to itself is an endless chain, and the call has to answer the pin's
    /// transport failure and leave the readout
    /// [docs/limits/region.profile-redirects.md](../../../docs/limits/region.profile-redirects.md)
    /// names, rather than follow forever.
    #[tokio::test]
    async fn an_endless_redirect_chain_stops_at_the_ceiling_and_reports_it() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let here = listener.local_addr().unwrap();
        let _server = Server(tokio::spawn(async move {
            let app = axum::Router::new().route(
                "/",
                axum::routing::post(move || {
                    let location = format!("http://{here}/");
                    async move {
                        (
                            axum::http::StatusCode::TEMPORARY_REDIRECT,
                            [(axum::http::header::LOCATION, location)],
                            "",
                        )
                    }
                }),
            );
            axum::serve(listener, app).await.unwrap()
        }));
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{here}/\n"
        ))
        .expect("the ini");
        let client = ProfilesClient::from_config(&config).expect("the connector");

        let before = limit_hits(ferroan_diag::REGION_PROFILE_REDIRECTS);
        let answer = client
            .request_osd("avatarpicksrequest", &Osd::map(), "id")
            .await;
        assert!(
            matches!(answer, Err(ProfileError::Transport)),
            "an endless chain answered {answer:?}, but the ceiling must stop it"
        );
        assert_eq!(
            limit_hits(ferroan_diag::REGION_PROFILE_REDIRECTS),
            before + 1,
            "the ceiling refused a chain and left no readout"
        );
    }

    /// Reads a request head to its blank line, and answers `None` if the peer went
    /// away first or sent more head than any request carries, so a counter below
    /// counts a request and not a connection that was opened and abandoned.
    async fn read_head<T>(mut stream: T) -> Option<()>
    where
        T: tokio::io::AsyncRead + Unpin,
    {
        use tokio::io::AsyncReadExt;
        let mut head = Vec::new();
        let mut buf = [0u8; 512];
        loop {
            let read = stream.read(&mut buf).await.ok()?;
            if read == 0 {
                return None;
            }
            head.extend_from_slice(&buf[..read]);
            if head.windows(4).any(|window| window == b"\r\n\r\n") {
                return Some(());
            }
            if head.len() > 16 * 1024 {
                return None;
            }
        }
    }

    /// What [`a_secure_redirect_down_to_cleartext_reaches_nothing`] stood up: a
    /// secure source answering a 307 whose `Location` is a cleartext destination
    /// the test also owns, the two addresses, the counter each keeps, and the
    /// certificate the client has to trust to reach the source at all.
    struct SecureRedirect {
        source: std::net::SocketAddr,
        destination: std::net::SocketAddr,
        source_requests: Arc<AtomicU64>,
        destination_requests: Arc<AtomicU64>,
        root: reqwest::Certificate,
        servers: Vec<Server>,
    }

    /// The two listeners, the certificate and the two serving tasks.
    ///
    /// The certificate is generated here and not committed: the workspace carries
    /// no certificate generator and no key, and a key committed for one test is a
    /// key in the repository's history. `rcgen` 0.13's `KeyPair::generate` answers
    /// an ECDSA P-256 pair in PKCS#8, which is what `rustls`' server config takes
    /// and what the client verifies the certificate against; the server config is
    /// the crate's own `rustls` edge, already carried for the outbound mail
    /// transport, and `tokio-rustls` accepts it.
    async fn secure_redirect() -> SecureRedirect {
        let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_string()])
            .expect("the key pair and its certificate");
        let root = reqwest::Certificate::from_pem(certified.cert.pem().as_bytes())
            .expect("the PEM the generator wrote");
        let key = rustls::pki_types::PrivateKeyDer::try_from(certified.key_pair.serialize_der())
            .expect("the PKCS#8 the generator wrote");
        let tls = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![certified.cert.der().clone()], key)
            .expect("the server config");
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(tls));

        let source_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the secure listener");
        let source = source_listener.local_addr().expect("the secure address");
        let destination_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the cleartext listener");
        let destination = destination_listener
            .local_addr()
            .expect("the cleartext address");

        let source_requests = Arc::new(AtomicU64::new(0));
        let destination_requests = Arc::new(AtomicU64::new(0));
        let location = format!("http://{destination}/");

        let source_counts = source_requests.clone();
        let secure = tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            loop {
                let Ok((stream, _peer)) = source_listener.accept().await else {
                    break;
                };
                let Ok(mut tls_stream) = acceptor.accept(stream).await else {
                    continue;
                };
                if read_head(&mut tls_stream).await.is_none() {
                    continue;
                }
                source_counts.fetch_add(1, Ordering::SeqCst);
                let response = format!(
                    "HTTP/1.1 307 Temporary Redirect\r\nlocation: {location}\r\n\
                     content-length: 0\r\nconnection: close\r\n\r\n"
                );
                let _ = tls_stream.write_all(response.as_bytes()).await;
                let _ = tls_stream.flush().await;
            }
        });

        let destination_counts = destination_requests.clone();
        let cleartext = tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            loop {
                let Ok((mut stream, _peer)) = destination_listener.accept().await else {
                    break;
                };
                if read_head(&mut stream).await.is_none() {
                    continue;
                }
                destination_counts.fetch_add(1, Ordering::SeqCst);
                // The envelope [`stub`] answers, so a client that reached this
                // destination got a call that succeeded and the probe is red on
                // four assertions and not on a timeout.
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\
                     content-length: {}\r\nconnection: close\r\n\r\n{CANNED}",
                    CANNED.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.flush().await;
            }
        });

        SecureRedirect {
            source,
            destination,
            source_requests,
            destination_requests,
            root,
            servers: vec![Server(secure), Server(cleartext)],
        }
    }

    /// The FIX's ask, and the one witness the recording cannot be: the configured
    /// client, a secure source, and a cleartext destination that received nothing.
    ///
    /// `the_recorded_downgrades_are_refused_and_the_recorded_upgrades_are_followed`
    /// asks [`leaves_tls`] of each recorded pair and requires the recording's
    /// `received_by_destination: 0` for the refused one. That is a rule checked
    /// against a recording, and it stays green if the rule is never reached: put
    /// `Policy::limited(PROFILE_REDIRECTS)` back at the composition and the
    /// predicate is still the predicate, the recording still says what the pin
    /// said, and every assertion in that test still holds. The two integration
    /// tests above drive the real client through the composed policy but neither
    /// can reach a secure source, so neither can show a downgrade being stopped.
    ///
    /// This one can. [`profile_client`] composes the policy and nothing else about
    /// the client differs between it and the one `from_config` builds, so the
    /// policy exercised here is the policy a region runs, and the source is
    /// `https` on loopback under a certificate generated for the test and handed
    /// to that same client. Three of the six assertions keep it from passing for
    /// the wrong reason: the secure source must have been asked exactly once, so a client
    /// that never completed the handshake is not green; the cleartext destination
    /// must have received nothing, which is the FIX's ask; and the refusal must
    /// have left its readout, which is what tells a stopped hop apart from a
    /// service that was never called. The call itself answers
    /// [`ProfileError::Transport`], because `profile_redirects` **stops** the hop
    /// and hands the 307 back rather than erroring, and 307 is not a success.
    ///
    /// Under `Policy::limited(PROFILE_REDIRECTS)` the destination answers the
    /// envelope [`CANNED`] holds and the call succeeds. Measured, the test stops
    /// at the destination's counter with `left: 1 / right: 0`, and the readout and
    /// the transport answer behind it would fail too; the source's counter, the
    /// endpoint and the two liveness assertions stay green, which is what makes the
    /// failure this test's and not the harness's.
    #[tokio::test]
    async fn a_secure_redirect_down_to_cleartext_reaches_nothing() {
        let stood = secure_redirect().await;
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=https://localhost:{}/\n",
            stood.source.port()
        ))
        .expect("the ini");
        let client =
            ProfilesClient::from_config_with_roots(&config, std::slice::from_ref(&stood.root))
                .expect("the connector");
        assert_eq!(
            client.server_uri(),
            format!("https://localhost:{}/", stood.source.port()),
            "the endpoint is the configured text and not a rewrite of it"
        );
        assert_ne!(
            stood.source, stood.destination,
            "the two listeners must be different ports, or the destination's zero is \
             the source's own count and proves nothing"
        );

        let before = limit_hits(ferroan_diag::REGION_PROFILE_REDIRECT_SCHEME);
        let answer = client
            .request_osd("avatarclassifiedsrequest", &Osd::map(), "fixed-id")
            .await;
        assert!(
            stood.servers.iter().all(|server| !server.0.is_finished()),
            "a serving task had finished, so what its listener received is not the \
             policy's answer"
        );
        assert_eq!(
            stood.source_requests.load(Ordering::SeqCst),
            1,
            "the secure source was not asked once, so this probe never reached the \
             hop it is about"
        );
        assert_eq!(
            stood.destination_requests.load(Ordering::SeqCst),
            0,
            "a hop out of HTTPS for cleartext still reached its destination, which \
             is the leak [region.profile-redirect-scheme](../../../docs/limits/\
             region.profile-redirect-scheme.md) exists to close"
        );
        assert_eq!(
            limit_hits(ferroan_diag::REGION_PROFILE_REDIRECT_SCHEME),
            before + 1,
            "the refusal left no readout"
        );
        assert!(
            matches!(answer, Err(ProfileError::Transport)),
            "the 307 the policy stopped on answered {answer:?}"
        );
    }

    /// [`fixtures/profiles/redirects.json`](../../../fixtures/profiles/redirects.json):
    /// what the pin's own handler did to each hop, recorded by
    /// `tools/profiles-oracle redirects` driving `WebUtil.PostToService` at Pin10 on
    /// .NET 10.0.15 against loopback sources the probe owns. It is read here and not
    /// retyped, because which hops the runtime follows is a fact about the runtime and
    /// the recording is its only witness.
    fn redirects_recording() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../fixtures/profiles/redirects.json"))
            .expect("the recording")
    }

    /// The scheme rule under the ceiling, checked hop by hop against the recording:
    /// the one pair [`leaves_tls`] refuses is the one pair whose destination the pin
    /// left with nothing, and the four it follows are the four whose destination
    /// received the request.
    ///
    /// What is asked of the rule is the URL just left and the `Location`, which is
    /// what [`profile_redirects`] hands it — `previous().last()` is that URL, pushed
    /// before the policy is called — so a first hop is judged against the configured
    /// URL, and [`check_uri`] has already answered that is `http` or `https`.
    ///
    /// **This is the rule's witness and not the refusal's.** It asks [`leaves_tls`]
    /// of each recorded pair and requires the recording's own
    /// `received_by_destination: 0` with `destination_failures: 0` for the refused
    /// one, which is a fact about the .NET runtime and the only witness there is for
    /// what the pin does. What no test here can show is that the rule is *reached*:
    /// the predicate is still the predicate and the recording still says what the pin
    /// said, so replacing the composed policy at [`profile_client`] with
    /// `Policy::limited(PROFILE_REDIRECTS)` — the ten hops `WebUtil.cs` 214 allows
    /// and no scheme rule at all — leaves this test, the redirected-call test and the
    /// ceiling test green. Measured, it reddens exactly one test in the library, and
    /// that is `a_secure_redirect_down_to_cleartext_reaches_nothing` below, which
    /// stands up a secure source of its own and counts what reaches the cleartext
    /// destination.
    #[test]
    fn the_recorded_downgrades_are_refused_and_the_recorded_upgrades_are_followed() {
        let recording = redirects_recording();
        let handler = &recording["handler"];
        assert_eq!(
            handler["allow_auto_redirect"].as_bool(),
            Some(true),
            "the handler the recording measured is not the redirect behaviour this policy replaces"
        );
        assert_eq!(
            handler["max_automatic_redirects"].as_u64(),
            Some(PROFILE_REDIRECTS as u64),
            "the ceiling the recording measured is not the one [`profile_redirects`] composes"
        );

        let mut downgrades = 0;
        for hop in recording["hops"].as_array().expect("the recorded hops") {
            let label = hop["label"].as_str().expect("the label");
            let scheme = |key: &str| {
                reqwest::Url::parse(&format!(
                    "{}://127.0.0.1",
                    hop[key]
                        .as_str()
                        .unwrap_or_else(|| panic!("{label}: no {key}"))
                ))
                .expect("the scheme parses")
            };
            let followed = hop["followed"].as_bool().expect("followed");
            assert_eq!(
                !leaves_tls(&scheme("source"), &scheme("destination")),
                followed,
                "{label}: the rule and the recording disagree about which way this hop goes"
            );

            // A refusal is the destination receiving nothing, and not the destination
            // being unreachable: the probe counts a handshake or write failure
            // separately, so zero received with zero failures is a hop the runtime
            // never made.
            assert_eq!(
                hop["destination_failures"]
                    .as_u64()
                    .expect("the destination failures"),
                0,
                "{label}: the destination failed to serve, so what it received is not the rule"
            );
            let received = hop["received_by_destination"].as_u64().expect("received");
            if !followed {
                downgrades += 1;
                assert_eq!(
                    received, 0,
                    "{label}: a refused hop still reached its destination, which is the leak \
                     [region.profile-redirect-scheme](../../../docs/limits/\
                     region.profile-redirect-scheme.md) exists to close"
                );
                assert!(
                    hop.get("destination_request").is_none(),
                    "{label}: a refused hop recorded a request the destination never saw"
                );
                continue;
            }
            assert_eq!(
                received, 1,
                "{label}: a followed hop did not reach its destination"
            );

            // The verb is the recording's and not this crate's, and it is not always
            // the POST: `tower-http` 0.6.11 `follow_redirect/mod.rs` 273-292 turns a
            // 301 or a 302 into a GET while the method is a POST (274-282) and a 303
            // into a GET whatever the method was (283-290), dropping the body and the
            // four payload headers in each case, and leaves a 307 or a 308 alone
            // (291) — the pin's runtime does the same, so a 307 keeps the POST and its
            // 56 bytes and a 302 keeps neither. Both were measured, and both agree.
            // Any other status is handed back unfollowed (292), which the recording
            // carries none of.
            let sent = &hop["destination_request"];
            let verb = match hop["status"].as_u64().expect("the status") {
                301..=303 => "GET",
                307 | 308 => "POST",
                other => panic!(
                    "{label}: the recording carries status {other}, which this test does not know"
                ),
            };
            assert_eq!(
                sent["method"].as_str().expect("the method"),
                verb,
                "{label}: the follow did not carry the verb a {verb}-turning hop carries"
            );
            let length = sent["body_length"].as_u64().expect("the body length");
            assert_eq!(
                length > 0,
                verb == "POST",
                "{label}: a {verb} follow carried {length} bytes of body"
            );
        }
        assert_eq!(
            downgrades, 1,
            "the recording must carry exactly one downgrade, which is the case [`leaves_tls`] exists for"
        );
    }

    /// Both recorded endless chains — cleartext and secure — reach eleven requests to
    /// the source and hand the caller the 3xx back. That is the ceiling
    /// [`PROFILE_REDIRECTS`] holds measured at the pin: the configured URL and every
    /// hop are visited, so ten are followed and the eleventh is refused, and the
    /// refusal is a *response* and not an error — `ErrorResponseMap`
    /// (`WebUtil.cs` 869-877) answers a failed call with `Success` as the text
    /// `false` and a `Message` carrying the status, which
    /// `JsonRpcRequestManager.cs` 99 turns into the pin's `false`. A success answers
    /// `Success` as a boolean, so the two are told apart by the JSON type and not by
    /// the text.
    ///
    /// The secure chain is the one worth naming here: a scheme rule that fired before
    /// the ceiling would report a loop that never downgrades at its first hop instead,
    /// and this chain — `https` to `https`, eleven requests — is the recording's proof
    /// that it does not.
    #[test]
    fn the_recorded_endless_chains_stop_at_the_ceiling_the_pin_stops_at() {
        let recording = redirects_recording();
        let mut chains = 0;
        for chain in recording["chains"].as_array().expect("the recorded chains") {
            let label = chain["label"].as_str().expect("the label");
            assert_eq!(
                chain["requests_to_source"].as_u64().expect("the requests"),
                (PROFILE_REDIRECTS + 1) as u64,
                "{label}: the pin did not stop where [`profile_redirects`] stops"
            );
            assert_eq!(
                chain["source_failures"]
                    .as_u64()
                    .expect("the source failures"),
                0,
                "{label}: the source failed to serve, so the chain says nothing about the ceiling"
            );
            let returned = &chain["returned"];
            assert_eq!(
                returned["Success"].as_str().expect("the Success text"),
                "False",
                "{label}: the caller was not handed the failed call the pin answers"
            );
            let status = chain["status"].as_u64().expect("the status");
            let message = returned["Message"].as_str().expect("the Message");
            assert!(
                message.contains(&format!("[{status}]")),
                "{label}: the caller was handed {message:?} and not the {status} it was refused"
            );
            chains += 1;
        }
        assert_eq!(
            chains, 2,
            "the recording must carry both chains, cleartext and secure"
        );
    }

    /// The counter is the pin's and not a UUID: two calls in one region carry two
    /// different ids, and a third carries the one after them.
    #[tokio::test]
    async fn every_call_carries_the_next_request_number() {
        let (addr, mut rx, _server) = stub().await;
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{addr}/\n"
        ))
        .expect("the ini");
        let client = ProfilesClient::from_config(&config).expect("the connector");
        for _ in 0..3 {
            client
                .request_osd("avatarpicksrequest", &Osd::map(), "id")
                .await
                .expect("the call");
        }
        let mut ids = Vec::new();
        for _ in 0..3 {
            let captured = rx.recv().await.expect("the request");
            ids.push(
                captured
                    .headers
                    .into_iter()
                    .find(|(key, _)| key == OPENSIM_REQUEST_ID)
                    .map(|(_, value)| value)
                    .expect("the request id"),
            );
        }
        let numbers: Vec<u64> = ids
            .iter()
            .map(|id| id.parse().expect("a decimal counter"))
            .collect();
        assert!(
            numbers.windows(2).all(|pair| pair[1] > pair[0]),
            "the counter moves forward: {numbers:?}"
        );
    }

    /// `MAX_PROFILE_WAITERS`'s own branch, and the two refusals
    /// [`ProfileCache::add_waiting`] answers with `None` beside it.
    ///
    /// 1685-1697 puts the asker on the entry the fetch will settle and 1689-1690
    /// answers a second ask about the same avatar with nothing, so the list holds
    /// every viewer that asked while the first fetch was in flight. The pin's set
    /// is unbounded; this one is not, and the ninth viewer is refused rather than
    /// queued — refused *before* it lands, which is what keeps the list at the
    /// bound, and reported under `region.avatar-profile-waiters` with the pair
    /// [docs/limits/region.avatar-profile-waiters.md](../../../docs/limits/region.avatar-profile-waiters.md)
    /// states.
    ///
    /// The second half is the coalescing the pin's queue buys and a per-ask future
    /// does not: once the list holds a viewer, that viewer's next ask about the
    /// same avatar is `None` again and no second request is pushed, so the first
    /// ask's three packets are the only ones it ever raises.
    #[test]
    fn the_ninth_viewer_waiting_on_one_avatar_is_refused_and_the_first_is_coalesced() {
        let mut cache = ProfileCache::default();
        let now = Instant::now();
        let avatar = Uuid::from_u128(7);
        for index in 0..MAX_PROFILE_WAITERS {
            assert!(
                cache
                    .add_waiting(Uuid::from_u128(index as u128 + 1), avatar, now)
                    .is_some(),
                "the {}th viewer asking about one avatar is admitted",
                index + 1
            );
        }
        // 1689-1690: the first viewer asks again while its own fetch is in flight.
        assert!(
            cache.add_waiting(Uuid::from_u128(1), avatar, now).is_none(),
            "and a viewer already on the list is not added twice"
        );

        let ninth = Uuid::from_u128(MAX_PROFILE_WAITERS as u128 + 1);
        let before = limit_hits(ferroan_diag::REGION_AVATAR_PROFILE_WAITERS);
        assert!(
            cache.add_waiting(ninth, avatar, now).is_none(),
            "the ninth viewer is refused"
        );
        assert!(
            limit_hits(ferroan_diag::REGION_AVATAR_PROFILE_WAITERS) > before,
            "and the readout was written"
        );
        assert_eq!(
            cache.take_waiting(avatar, now).map(|rows| rows.len()),
            Some(MAX_PROFILE_WAITERS),
            "the list holds exactly the admitted eight and not the ninth"
        );
    }

    /// `PROFILE_CACHE_CAP` is Ferroan's and not the pin's — `m_profilesCache`
    /// (`UserProfileModule.cs` 59) is an unbounded `ExpiringCacheOS` — so the
    /// thousand-and-first *key* must be refused rather than land. Nothing is cached
    /// for it, the count stays at the cap, the entries already held are untouched,
    /// and the readout carries the two numbers
    /// [docs/limits/region.profile-cache.md](../../../docs/limits/region.profile-cache.md)
    /// states. An existing key is not refused at the cap: `refusal` counts only the
    /// keys that would be new, which is why the last insert below replaces one.
    #[test]
    fn a_cache_at_its_cap_refuses_the_next_avatar_and_caches_nothing() {
        let mut cache = ProfileCache::default();
        let now = Instant::now();
        for index in 0..PROFILE_CACHE_CAP {
            cache.insert(Uuid::from_u128(index as u128 + 1), entry(2), now);
        }
        assert_eq!(
            cache.len(),
            PROFILE_CACHE_CAP,
            "the cap is reached and not exceeded"
        );

        let overflow = Uuid::from_u128(PROFILE_CACHE_CAP as u128 + 1);
        let refused = entry(1);
        assert_eq!(
            cache.refusal(&overflow, entry_charge(&refused)),
            Some((PROFILE_CACHE_CAP as u64, (PROFILE_CACHE_CAP + 1) as u64)),
            "the pair the readout takes is the cap and one past it"
        );
        let before = limit_hits(ferroan_diag::REGION_PROFILE_CACHE);
        cache.insert(overflow, refused, now);
        assert!(
            limit_hits(ferroan_diag::REGION_PROFILE_CACHE) > before,
            "and the readout was written"
        );
        assert_eq!(cache.len(), PROFILE_CACHE_CAP);
        assert!(
            cache.get(overflow, now).is_none(),
            "the refused key cached nothing"
        );

        let last = Uuid::from_u128(PROFILE_CACHE_CAP as u128);
        assert!(
            cache.refusal(&last, entry_charge(&entry(3))).is_none(),
            "a key the cache already holds is not refused at the cap"
        );
        cache.insert(last, entry(3), now);
        assert_eq!(cache.len(), PROFILE_CACHE_CAP);
        assert_eq!(
            cache
                .get(last, now)
                .and_then(|held| held.classifieds_lists)
                .map(|rows| rows.len()),
            Some(3),
            "and it replaced the entry the key held"
        );
    }

    /// 535-541 and 614-628, the writer and the drainer, in the pin's own order:
    /// a new id enters with the owner it was listed for and a count of zero, the
    /// count is then incremented, and a drain takes one off and removes the id at
    /// zero — so an id listed twice survives one (43) and leaves on the second.
    ///
    /// The owner is the avatar the (42) was *about*, not the asker, and 535-539's
    /// `ContainsKey` test is why: a second avatar's list naming the same classified
    /// keeps the first owner and only raises the count, which is the pin's answer
    /// for a classified two residents both sell.
    #[test]
    fn the_two_loops_note_every_listed_classified_and_the_43_drains_it() {
        let mut books = ClassifiedBooks::default();
        let owner = Uuid::from_u128(0x4242);
        let classified = Uuid::from_u128(0x4343);
        let other = Uuid::from_u128(0x9999);

        // The id is noted three times — twice for the avatar it was listed for and
        // once for a second avatar whose list also names it — so the count is
        // three and it takes three drains to reach 622's zero.
        assert!(
            books.note_listed(classified, owner),
            "the first note is admitted"
        );
        assert_eq!(books.len(), 1);
        assert!(books.note_listed(classified, owner), "541: a second read");
        assert!(
            books.note_listed(classified, other),
            "535-539: a second avatar"
        );
        assert_eq!(books.len(), 1, "one id, whatever named it");

        assert_eq!(
            books.take_owner(classified),
            Some(owner),
            "535-539 adds the owner only when the id is new, so the first avatar keeps it"
        );
        assert_eq!(
            books.len(),
            1,
            "620 took one off three and 622 has not fired"
        );
        assert_eq!(
            books.take_owner(classified),
            Some(owner),
            "the second drain"
        );
        assert_eq!(books.len(), 1, "two off three, and still not zero");
        assert_eq!(
            books.take_owner(classified),
            Some(owner),
            "the third reaches zero"
        );
        assert!(
            books.is_empty(),
            "so 624-625 removed the id from both dictionaries"
        );
        assert_eq!(
            books.take_owner(classified),
            None,
            "and a fourth finds nothing"
        );
    }

    /// 611 and 616's `ContainsKey` that misses: an id the books never saw leaves
    /// the caller's `target` the asker, which is the pin's own answer for such an
    /// id and not an error. It is also what the thousand-and-first id gets, and
    /// the two are the same branch, which is why the cap's cost is small.
    #[test]
    fn an_id_the_books_never_saw_drains_to_nothing_and_the_cap_says_so() {
        let mut books = ClassifiedBooks::default();
        let owner = Uuid::from_u128(7);
        assert_eq!(
            books.take_owner(Uuid::from_u128(1)),
            None,
            "616's test fails and 611's target stays the asker"
        );

        for index in 0..MAX_CLASSIFIED_IDS {
            assert!(
                books.note_listed(Uuid::from_u128(index as u128 + 1), owner),
                "the {}th distinct id is admitted",
                index + 1
            );
        }
        assert_eq!(books.len(), MAX_CLASSIFIED_IDS, "the cap is reached");

        let overflow = Uuid::from_u128(MAX_CLASSIFIED_IDS as u128 + 1);
        let before = limit_hits(ferroan_diag::REGION_CLASSIFIED_INTEREST);
        assert!(
            !books.note_listed(overflow, owner),
            "and the next is refused"
        );
        assert!(
            limit_hits(ferroan_diag::REGION_CLASSIFIED_INTEREST) > before,
            "with the readout [region.classified-interest] states"
        );
        assert_eq!(
            books.len(),
            MAX_CLASSIFIED_IDS,
            "and nothing was tracked for it"
        );
        assert_eq!(
            books.take_owner(overflow),
            None,
            "so a (43) for it answers about the asker, as 611 leaves it"
        );

        // An id the books already hold is not refused at the cap: 535-539's
        // `ContainsKey` decides, and the count still goes up. `last` was noted once
        // in the loop above, so this is its second note and it takes two drains to
        // reach 622's zero — the drain that removes it still answers the owner.
        let last = Uuid::from_u128(MAX_CLASSIFIED_IDS as u128);
        assert!(books.note_listed(last, owner), "the last id is noted again");
        assert_eq!(books.len(), MAX_CLASSIFIED_IDS, "and no new key was made");
        assert_eq!(
            books.take_owner(last),
            Some(owner),
            "the first drain leaves one"
        );
        assert_eq!(
            books.take_owner(last),
            Some(owner),
            "the second reaches zero, answers the owner and removes the id"
        );
        assert_eq!(
            books.len(),
            MAX_CLASSIFIED_IDS - 1,
            "so the books are now below their own cap"
        );
        assert_eq!(books.take_owner(last), None, "and a third finds nothing");
    }

    /// 663 and 675-676: the service **replaced** the instance at 612 and the cache
    /// is keyed on `ad.ClassifiedId`, the answer's own id and not the id the (43)
    /// asked about. An entry an earlier request cached beside this one is kept, as
    /// 673-674's `TryGetValue` and 675's `??=` both do, and the (42)'s list is
    /// untouched — the two fields are flushed together at 856-857 and written
    /// separately everywhere else.
    #[test]
    fn a_classified_record_is_cached_under_its_own_id_and_keeps_the_list_beside_it() {
        let mut cache = ProfileCache::default();
        let now = Instant::now();
        let target = Uuid::from_u128(11);
        let asked = Uuid::from_u128(12);
        let answered = Uuid::from_u128(13);
        let listed = Uuid::from_u128(14);

        cache.merge_classified(
            target,
            UserClassifiedAdd {
                classified_id: answered,
                creator_id: Uuid::from_u128(99),
                ..UserClassifiedAdd::new()
            },
            now,
        );
        let mut entry = cache.get(target, now).expect("the entry the merge made");
        entry.classifieds_lists = Some(vec![(listed, "a name".to_owned())]);
        cache.insert(target, entry, now);

        cache.merge_classified(
            target,
            UserClassifiedAdd {
                classified_id: answered,
                creator_id: Uuid::from_u128(99),
                name: "renamed".to_owned(),
                ..UserClassifiedAdd::new()
            },
            now,
        );

        let held = cache.get(target, now).expect("the entry");
        let records = held.classifieds.expect("the records");
        assert_eq!(
            records.keys().copied().collect::<Vec<_>>(),
            vec![answered],
            "keyed on the answer's id and not on the id the (43) asked about"
        );
        assert_eq!(
            records[&answered].name, "renamed",
            "and a second answer for one id replaces the record the first put there"
        );
        assert_eq!(
            held.classifieds_lists,
            Some(vec![(listed, "a name".to_owned())]),
            "the (42)'s list survives a (43), which is the pair 856-857 flushes together"
        );
        assert!(
            cache.get(asked, now).is_none(),
            "and no entry was made for the id the (43) asked about"
        );
    }

    /// 851-859's flush, both fields: 856 nulls `classifiedsLists` and 857 nulls
    /// `classifieds`. The second is Q921's — until the (43) had a route the field
    /// had no counterpart and only the list was cleared, which left a deleted
    /// classified still answering its own (44) out of the cache at 635-643.
    #[test]
    fn a_classified_delete_nulls_both_of_the_entry_s_fields() {
        let mut cache = ProfileCache::default();
        let now = Instant::now();
        let target = Uuid::from_u128(21);
        let classified = Uuid::from_u128(22);
        cache.merge_classified(
            target,
            UserClassifiedAdd {
                classified_id: classified,
                ..UserClassifiedAdd::new()
            },
            now,
        );
        let mut entry = cache.get(target, now).expect("the entry");
        entry.classifieds_lists = Some(vec![(classified, "a name".to_owned())]);
        cache.insert(target, entry, now);

        let before = cache.get(target, now).expect("the entry");
        assert!(before.classifieds.is_some(), "both fields hold");
        assert!(before.classifieds_lists.is_some());

        assert!(
            cache.clear_classifieds(target, now),
            "854's `TryGetValue` succeeded"
        );
        let after = cache.get(target, now).expect("the entry still lies there");
        assert!(after.classifieds.is_none(), "857");
        assert!(after.classifieds_lists.is_none(), "856");
        assert!(
            cache.clear_classifieds(target, now),
            "the key still holds an entry, and a second flush reports it"
        );
        assert!(
            !cache.clear_classifieds(Uuid::from_u128(999), now),
            "854's failed `TryGetValue` answers false and its `if` skips"
        );
    }

    /// [`PROFILE_CACHE_TEXT_CAP`]'s own branch: the entry cap bounds the key count
    /// and not what each key holds, and one entry carrying more than sixteen
    /// mebibytes of text is refused on its own, caches nothing and leaves the
    /// running total at zero. The charge `refusal` tests is the charge `insert`
    /// commits, so a decision and its commit cannot disagree.
    #[test]
    fn one_entry_past_the_text_cap_is_refused_on_its_own() {
        let mut cache = ProfileCache::default();
        let huge = ProfileCacheEntry {
            classifieds_lists: Some(vec![(
                Uuid::from_u128(1),
                "x".repeat(PROFILE_CACHE_TEXT_CAP as usize + 1),
            )]),
            ..ProfileCacheEntry::default()
        };
        assert!(
            entry_charge(&huge) > PROFILE_CACHE_TEXT_CAP,
            "the entry is past the bound with the cache empty"
        );
        let before = limit_hits(ferroan_diag::REGION_PROFILE_CACHE);
        cache.insert(Uuid::from_u128(1), huge, Instant::now());
        assert!(
            limit_hits(ferroan_diag::REGION_PROFILE_CACHE) > before,
            "and the readout was written"
        );
        assert_eq!(cache.len(), 0, "a refused insert caches nothing");
        assert_eq!(cache.text_bytes, 0, "and charges nothing");
    }

    /// `Purge` (`ExpiringCacheOS.cs` 101-144) at the lazy tick, on the two intervals
    /// the pin sets: the sixty seconds `new ExpiringCacheOS<UUID,
    /// UserProfileCacheEntry>(60000)` (59) arms `CheckTimer` with, and the three
    /// hundred `PROFILECACHEEXPIRE` (48) gives an entry. The observable difference
    /// is the charge the held entries make, which is what
    /// [`PROFILE_CACHE_TEXT_CAP`] tests, and the disposal when the cache empties.
    #[test]
    fn a_sweep_at_the_tick_drops_what_expired_and_frees_its_charge() {
        let mut cache = ProfileCache::default();
        let start = Instant::now();
        let key = Uuid::from_u128(7);
        let held = entry(4);
        let charge = entry_charge(&held);
        cache.insert(key, held, start);
        assert_eq!(cache.text_bytes, charge);
        assert_eq!(
            cache.purge_at,
            Some(start + PROFILE_CACHE_PURGE),
            "the timer is armed by the first insert"
        );

        // Forty seconds on, before the tick: the entry is there and nothing ran.
        let early = start + Duration::from_secs(40);
        assert!(cache.get(key, early).is_some());
        assert_eq!(cache.purge_at, Some(start + PROFILE_CACHE_PURGE));

        // Sixty-one and two hundred ninety-nine seconds on: the tick runs twice,
        // the entry is not yet expired, and the timer re-arms each time.
        let ticked = start + Duration::from_secs(61);
        assert!(cache.get(key, ticked).is_some());
        assert_eq!(
            cache.purge_at,
            Some(ticked + PROFILE_CACHE_PURGE),
            "the timer re-arms while entries remain"
        );
        let before_expiry = start + Duration::from_secs(299);
        assert!(cache.get(key, before_expiry).is_some());

        // Three hundred twenty seconds on: past the expiry, and the sweep does not
        // run because the timer has not come round. `TryGetValue`
        // (`ExpiringCacheOS.cs` 286-294) never tests the expiry either, so the entry
        // answers — the one difference the module doc records, and the pin's too.
        let past_expiry = start + Duration::from_secs(320);
        assert!(
            cache.get(key, past_expiry).is_some(),
            "an entry a sweep has not reached still answers"
        );
        assert_eq!(cache.purge_at, Some(before_expiry + PROFILE_CACHE_PURGE));

        // Three hundred sixty seconds on: the tick runs, the entry is past its
        // expiry, its charge is freed, and with the cache empty the timer disposes.
        let swept = start + Duration::from_secs(360);
        assert!(cache.get(key, swept).is_none());
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.text_bytes, 0, "the freed charge comes off the total");
        assert!(cache.purge_at.is_none(), "and the timer disposes");
    }

    /// [`PROFILE_CACHE_TEXT_CAP`] counts bytes the cache holds, so every path that
    /// empties a field folds the removal's charge back into the total:
    /// [`ProfileCache::take_waiting`], [`ProfileCache::clear_props`] and
    /// [`ProfileCache::rewrite`] each measure the entry before and after the edit.
    /// [`ProfileCache::settle_props`] takes the waiting list out before it settles,
    /// so an entry that took the ids with `std::mem::take` instead would be measured
    /// *after* the removal and the fold would cancel itself, stranding the list's
    /// charge in the total for good.
    ///
    /// A default entry charges nothing, so the eight admitted ids are the whole of
    /// the total before the settle and the whole of what a correct settle has to
    /// give back. The asker is on the list before its fetch starts, which is what
    /// makes this a per-settle ratchet and not a rare one.
    #[test]
    fn settling_a_fetch_gives_back_the_waiting_list_charge_with_it() {
        let mut cache = ProfileCache::default();
        let now = Instant::now();
        let avatar = Uuid::from_u128(7);
        // The last admitted ask's own generation, which is what the fetch that
        // settles for it would carry.
        let mut generation = 0;
        for index in 0..MAX_PROFILE_WAITERS {
            generation = cache
                .add_waiting(Uuid::from_u128(index as u128 + 1), avatar, now)
                .unwrap_or_else(|| panic!("the {}th viewer is admitted", index + 1));
        }
        assert_eq!(
            cache.text_bytes,
            MAX_PROFILE_WAITERS as u64 * 16,
            "a default entry charges nothing, so the ids are the whole total"
        );

        let waiting = cache.settle_props(
            avatar,
            SettledProfile {
                props: None,
                born: None,
                membership_type: None,
                flags: 0,
                avatar_groups: None,
            },
            generation,
            now,
        );
        assert_eq!(
            waiting.map(|rows| rows.len()),
            Some(MAX_PROFILE_WAITERS),
            "and the settle still hands the whole list back to fan out over"
        );
        assert_eq!(
            cache.text_bytes, 0,
            "the list's charge goes with the list, as every other removal gives its back"
        );
    }

    /// The admission generation and the refusal it buys, seen on the cache itself
    /// and not over a socket.
    ///
    /// Two reads of one avatar are in flight at once, which is the one thing the
    /// pin cannot produce: `ProcessLocalRequests` (`UserProfileModule.cs` 82-94)
    /// holds `m_asyncLocalRequestsLock` across each complete drain, so a fetch and
    /// its 160-172 cache write are one critical section and the ordering a viewer
    /// sees is the ordering the reads were admitted in. Here the first read is the
    /// one a viewer started **before** an edit and the second the one after it,
    /// and the second settles first while the first is still parked — the order
    /// the review names — so [`ProfileCache::settle_props`] has to refuse it.
    ///
    /// `a_delayed_pre_edit_response_does_not_replace_the_refreshed_page` in
    /// `src/main.rs` witnesses the same refusal from a viewer's socket and from
    /// the next viewer's page; this one names the mechanism beside it and costs
    /// no harness.
    #[test]
    fn a_late_answer_admitted_before_the_one_that_settled_is_refused() {
        let mut cache = ProfileCache::default();
        let now = Instant::now();
        let avatar = Uuid::from_u128(7);
        let early = cache
            .add_waiting(Uuid::from_u128(1), avatar, now)
            .unwrap_or_else(|| panic!("the viewer who asked before the edit is admitted"));
        let late = cache
            .add_waiting(Uuid::from_u128(2), avatar, now)
            .unwrap_or_else(|| panic!("the viewer who asked after the edit is admitted"));
        assert!(
            late > early,
            "the generations advance with the admissions, so the read after the edit              carries the higher one"
        );

        let answer = |flags: u32, about: &str| SettledProfile {
            props: Some(ferroan_services::profiles::UserProfileProperties {
                about_text: about.to_owned(),
                ..Default::default()
            }),
            born: None,
            membership_type: None,
            flags,
            avatar_groups: None,
        };
        // The post-edit answer is the one that lands first.
        assert_eq!(
            cache
                .settle_props(avatar, answer(0xbb, "after"), late, now)
                .map(|rows| rows.len()),
            Some(2),
            "the newer answer writes over the entry and 165's take hands both              viewers back to fan out over"
        );
        // The pre-edit answer lands second, and is refused whole.
        assert_eq!(
            cache.settle_props(avatar, answer(0xaa, "before"), early, now),
            None,
            "the older answer is refused: no list taken out, nothing written"
        );
        let entry = cache
            .get(avatar, now)
            .expect("the entry the newer answer wrote");
        assert_eq!(
            entry.props.map(|props| props.about_text),
            Some("after".to_owned()),
            "165's cell is the post-edit page and not the one the late read fetched"
        );
        assert_eq!(
            entry.flags, 0xbb,
            "168's cell is the post-edit page too, so the refusal is of the write              and not of one field in it"
        );
    }
    /// The carry-over half of the admission stamp, on the cache's own (43) write.
    ///
    /// [`ProfileCache::insert`] carries the key's stamp over a rebuild because a
    /// picks or classifieds write fetches nothing: the entry it replaces must still
    /// refuse the answer an older admission would bring, or the window
    /// [`ProfileCache::settle_props`] closes reopens through a route that never
    /// settles. [`ProfileCache::merge_classified`] is 671-679's `AddOrUpdate` and
    /// the one of the two rebuilds Q921's own (43) route runs, so this is that
    /// route's witness and not a synthetic one.
    ///
    /// Replace `carried` in `insert` with `0` and the refusal below is the assertion
    /// that reddens: the stale answer's generation is `1` against a stamp of `0`, so
    /// `entry.settled >= generation` is false, the settle is accepted and the
    /// pre-edit page is written over the post-edit one. Measured, not reasoned: the
    /// run failed at that assertion with `left: Some([])`, `right: None`, and the
    /// neighbouring `a_late_answer_admitted_before_the_one_that_settled_is_refused`,
    /// which rebuilds nothing, stayed green on the same mutation.
    #[test]
    fn a_classifieds_rebuild_carries_the_stamp_and_the_stale_answer_is_still_refused() {
        let mut cache = ProfileCache::default();
        let now = Instant::now();
        let avatar = Uuid::from_u128(31);
        let early = cache
            .add_waiting(Uuid::from_u128(1), avatar, now)
            .unwrap_or_else(|| panic!("the viewer who asked before the (43) is admitted"));
        let late = cache
            .add_waiting(Uuid::from_u128(2), avatar, now)
            .unwrap_or_else(|| panic!("the viewer who asked after it is admitted"));
        assert!(
            late > early,
            "the generations advance with the admissions, so the read after the \
             (43) carries the higher one"
        );

        let answer = |about: &str| SettledProfile {
            props: Some(ferroan_services::profiles::UserProfileProperties {
                about_text: about.to_owned(),
                ..Default::default()
            }),
            born: None,
            membership_type: None,
            flags: 0,
            avatar_groups: None,
        };
        // 160-172: the post-edit answer lands first and stamps the entry.
        assert_eq!(
            cache
                .settle_props(avatar, answer("after"), late, now)
                .map(|rows| rows.len()),
            Some(2),
            "the newer answer writes over the entry and 165's take hands both \
             viewers back to fan out over"
        );

        // 671-679: a (43) answered from the service writes its record over the
        // same entry through `insert`, and fetches nothing to stamp it with.
        let classified = Uuid::from_u128(32);
        cache.merge_classified(
            avatar,
            UserClassifiedAdd {
                classified_id: classified,
                ..UserClassifiedAdd::new()
            },
            now,
        );

        // The pre-edit answer lands last, across the rebuild, and is still refused.
        assert_eq!(
            cache.settle_props(avatar, answer("before"), early, now),
            None,
            "the older answer is refused across the rebuild, so the window does not \
             reopen through a route that settles nothing"
        );
        let entry = cache
            .get(avatar, now)
            .expect("the entry the rebuild left in place");
        assert_eq!(
            entry.props.map(|props| props.about_text),
            Some("after".to_owned()),
            "165's cell is still the post-edit page and not the one the late read fetched"
        );
        assert!(
            entry
                .classifieds
                .expect("the record the (43) cached")
                .contains_key(&classified),
            "and the rebuild's own work survived the refusal, so what is refused is \
             the settle and not the entry"
        );
    }

    /// The (174) route's own stamping, on the cache and not over a socket.
    ///
    /// `avatar_properties_update` (`avatar_properties.rs` 380-473) writes, flushes
    /// with [`ProfileCache::clear_props`] at 461-463 and then re-enters
    /// `RequestAvatarProperties` on the same client at 469, which is `resident`
    /// again and so a fresh [`ProfileCache::add_waiting`] and a fresh
    /// [`ProfileCache::settle_props`]. That is why the generation machinery carries
    /// no (174)-shaped call site of its own and why the test doc in `src/main.rs`
    /// can say the (174) refresh "writes through the same `ProfileCache::settle_props`
    /// this drives": it does, by re-entry and not by a second caller.
    ///
    /// The read the viewer started before its own edit is refused against what the
    /// re-entry stamps, exactly as it is in
    /// `a_late_answer_admitted_before_the_one_that_settled_is_refused`.
    ///
    /// What the flush does **not** do is part of the witness, and its limit is too.
    /// [`ProfileCache::clear_props`] leaves `settled` alone — 917-928 names two
    /// assignments and the pin's entry is a class — but that is not what refuses the
    /// parked read below, and no test of this cache can make it load-bearing: a stamp
    /// refuses an admission only when the stamp is at or past it, each admission
    /// advances the generation, and the re-entry's is the newest there is. The
    /// mutation `entry.settled = 0` after `waiting.clear()` inside the flush was run
    /// and this test stayed green, so what the re-entry stamps is the whole of the
    /// refusal and the flush's own stamp is a fidelity to 1621-1622 and not a bound.
    #[test]
    fn a_174_flush_and_reentry_stamp_the_generation_that_refuses_the_older_read() {
        let mut cache = ProfileCache::default();
        let now = Instant::now();
        let viewer = Uuid::from_u128(41);
        // The read the viewer started before its own edit, admitted first.
        let early = cache
            .add_waiting(viewer, viewer, now)
            .unwrap_or_else(|| panic!("the read started before the edit is admitted"));

        // 1775-1783's flush: the properties and the waiting list go, the stamp does not.
        assert!(
            cache.clear_props(viewer, now),
            "the flush finds the key, which 1620's failed `TryGetValue` would skip"
        );

        // 1785's re-entry: the viewer is out of the list the flush cleared, so it is
        // admitted again and handed a generation of its own.
        let refresh = cache
            .add_waiting(viewer, viewer, now)
            .unwrap_or_else(|| panic!("the (174)'s own refresh is admitted"));
        assert!(
            refresh > early,
            "the re-entry is a later admission and carries the higher generation"
        );

        let answer = |about: &str| SettledProfile {
            props: Some(ferroan_services::profiles::UserProfileProperties {
                about_text: about.to_owned(),
                ..Default::default()
            }),
            born: None,
            membership_type: None,
            flags: 0,
            avatar_groups: None,
        };
        assert_eq!(
            cache
                .settle_props(viewer, answer("edited"), refresh, now)
                .map(|rows| rows.len()),
            Some(1),
            "the refresh writes the edited page and 165's take hands the re-entered \
             viewer back"
        );
        assert_eq!(
            cache.settle_props(viewer, answer("pre-edit"), early, now),
            None,
            "and the read started before the edit is refused, so the page the edit \
             refreshed is the page the next viewer is answered with"
        );
        let entry = cache.get(viewer, now).expect("the entry the refresh wrote");
        assert_eq!(
            entry.props.map(|props| props.about_text),
            Some("edited".to_owned()),
            "165's cell is the edited page and not the one the parked read fetched"
        );
    }

    /// `region.profile-reply-bytes`: the read stops at the bound and the call
    /// answers [`ProfileError::Body`], which all four handlers turn into their empty
    /// reply. The stub answers a body past the bound in one write, so the observed
    /// count is the running total at the chunk that crossed it — the bound plus
    /// whatever else had arrived by then — and not necessarily the body's whole
    /// length, which is what
    /// [docs/limits/region.profile-reply-bytes.md](../../../docs/limits/region.profile-reply-bytes.md)
    /// says the figure is.
    #[tokio::test]
    async fn a_reply_past_the_bound_is_refused_and_answers_body() {
        let payload = format!(r#"{{"result":"{}"}}"#, "x".repeat(MAX_PROFILE_REPLY + 4096));
        let total = payload.len();
        let (addr, _captured, _server) = stub_with(payload).await;
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{addr}/\n"
        ))
        .expect("the ini");
        let client = ProfilesClient::from_config(&config).expect("the connector");

        let before = limit_hits(ferroan_diag::REGION_PROFILE_REPLY_BYTES);
        let answer = client
            .request_osd("avatarclassifiedsrequest", &Osd::map(), "id")
            .await;
        let observed = match answer {
            Err(ProfileError::Body(bytes)) => bytes,
            Err(other) => panic!("a body past the bound answered {other}"),
            Ok(_) => panic!("a body past the bound was answered"),
        };
        assert!(
            observed > MAX_PROFILE_REPLY as u64,
            "the bound was crossed, at {observed}"
        );
        assert!(
            observed <= total as u64,
            "the observed count is the running total at the chunk that crossed the \
             bound and not the body's whole length: {observed} of {total}"
        );
        assert!(
            limit_hits(ferroan_diag::REGION_PROFILE_REPLY_BYTES) > before,
            "and the readout was written"
        );
    }

    /// The resolver the start-up gate asks, answering every host but the one these
    /// cases name and recording the names it was asked for. `Ok(None)` is the
    /// pin's `return null` out of `Util.GetHostFromDNS` (`Util.cs` 1817) for a
    /// name with no record, and `Err(())` its `catch`; the gate takes both, so one
    /// arm drives the refusal and the other is here because the resolver answers
    /// it. The record is per resolver and not a static, because the tests run in
    /// one process and a shared list would let one case read another's names.
    struct StartUpDns {
        asked: Mutex<Vec<String>>,
    }

    impl StartUpDns {
        fn new() -> Self {
            Self {
                asked: Mutex::new(Vec::new()),
            }
        }

        /// The names asked for, in order. The gate is the one place that reads
        /// `Source.host`, and a test that cannot see the name cannot tell the
        /// canonicalised host from the configured text.
        fn asked(&self) -> Vec<String> {
            std::mem::take(
                &mut *self
                    .asked
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner()),
            )
        }
    }

    impl ferroan_services::grid::DnsResolver for StartUpDns {
        fn lookup<'a>(
            &'a self,
            host: &'a str,
        ) -> ferroan_services::grid::DnsFuture<'a, Option<std::net::IpAddr>> {
            Box::pin(async move {
                self.asked
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(host.to_owned());
                if host.eq_ignore_ascii_case("unresolved.invalid") {
                    Ok(None)
                } else {
                    Ok(Some(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)))
                }
            })
        }
    }

    /// Q860: a configured profile service whose host resolves leaves the region
    /// starting, and the name asked for is `OSHTTPURI.Host` — the `DnsSafeHost`
    /// of the configured text in lower case (`GridInfo.cs` 79) — and not the text
    /// itself. `HTTP://LOCALHOST:8001` is the face the `uri` array of
    /// `fixtures/profiles/reads.json` measured: the pin's `new Uri` lower-cases
    /// the host and 302-304 write the absolute form back into
    /// `ProfileServerUri`, so the resolver is asked for `localhost` and the POST
    /// goes to `http://localhost:8001/`.
    #[tokio::test]
    async fn a_configured_profile_service_is_resolved_by_its_canonical_host() {
        let config = Config::parse("[UserProfiles]\nProfileServiceURL=HTTP://LOCALHOST:8001\n")
            .expect("the ini");
        let client = ProfilesClient::from_config(&config).expect("the connector");
        assert_eq!(
            client.source.as_ref().expect("the source").endpoint,
            "http://localhost:8001/",
            "302-304 replace the configured text with `tmp.URI`"
        );

        let dns = StartUpDns::new();
        client.settle(&dns).await.expect("the host resolved");
        assert_eq!(
            dns.asked(),
            vec!["localhost".to_owned()],
            "the resolver is asked for the canonical host and not for the text"
        );
    }

    /// Q860: a mistyped service host stops the start. `UserProfileModule.cs`
    /// 297 resolves inside `new OSHTTPURI(ProfileServiceURL, true)`, 300 logs
    /// "Could not resolve ProfileServiceURL" — the arm of that ternary for a URI
    /// whose host is valid and has no record; the other arm, "ProfileServiceURL
    /// is a invalid host", is a URI `from_config` refuses at `check_uri` before
    /// `Initialise` is reached at all — and 301 throws `UserProfileModule init
    /// error`, which the loader reaches outside the catch around `CreateInstance`
    /// (`RegionModulesControllerPlugin.cs` 173-184), so the region is not
    /// started. A region that started anyway would serve four reads that cannot
    /// answer, which is what this did until Q860's review.
    ///
    /// What this asserts is the crate's own refusal and not the pin's sentence: a
    /// `RegionConfigError::Value` reads `[{section}] {key}: {reason}`, every other
    /// reason in the crate is lowercase, and what the pin makes observable is that
    /// `Initialise` throws and the start ends — the case of a log line no viewer
    /// reads is not a behaviour to reproduce.
    #[tokio::test]
    async fn a_profile_service_host_that_does_not_resolve_stops_the_start() {
        let config =
            Config::parse("[UserProfiles]\nProfileServiceURL=http://unresolved.invalid/profiles\n")
                .expect("the ini");
        let client = ProfilesClient::from_config(&config).expect("the connector");

        let dns = StartUpDns::new();
        let error = client
            .settle(&dns)
            .await
            .expect_err("a host with no record cannot be posted to");
        let RegionConfigError::Value {
            section,
            key,
            reason,
        } = &error
        else {
            panic!("the refusal names a configured value, not {error:?}");
        };
        assert_eq!(
            (section.as_str(), *key, *reason),
            (
                "UserProfiles",
                "ProfileServiceURL",
                "could not resolve ProfileServiceURL"
            ),
            "and it names the section, the key and the line 300 reports"
        );
        assert_eq!(
            dns.asked(),
            vec!["unresolved.invalid".to_owned()],
            "and the name asked for is the configured host, not the whole URI"
        );
    }

    /// Q860: a region with no profile service resolves nothing. The two
    /// `Enabled = false` returns at `UserProfileModule.cs` 284 and 293 — no
    /// `[UserProfiles]` section, and a section whose `ProfileServiceURL` is empty
    /// or absent — leave the module off, and an off module's `Initialise` has no
    /// host to resolve.
    #[tokio::test]
    async fn a_region_with_no_profile_service_resolves_nothing() {
        for ini in [
            "[Network]\nbind_ip_address=127.0.0.1\n",
            "[UserProfiles]\n",
            "[UserProfiles]\nProfileServiceURL=\n",
        ] {
            let config = Config::parse(ini).expect("the ini");
            let client = ProfilesClient::from_config(&config).expect("the connector");
            assert!(
                !client.registered(),
                "{ini:?} leaves the module off, so nothing is resolved"
            );
            let dns = StartUpDns::new();
            client.settle(&dns).await.expect("nothing to resolve");
            assert!(
                dns.asked().is_empty(),
                "{ini:?} asked for {:?}",
                dns.asked()
            );
        }
    }
}
