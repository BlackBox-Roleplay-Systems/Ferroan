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
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//     (the registration 207-211, CompareRolesByMembersDesc 2085-2088 and
//       GroupMemberData 2167-2321: the method gate 2169-2173, the group id's
//       initializer 2176, the module read 2180-2182, the presence guard
//       2184-2189, the parse and its catch 2193-2202, the group id 2204-2206,
//       the active-group fallback 2208-2213, the role read 2215-2217, the member
//       read 2219-2221, the count 2223, the two dictionaries 2225-2226, the
//       sort 2229, the tally 2231-2251, the titles test 2253-2254, the default
//       powers 2256-2265, the member map 2267-2288, the defaults map
//       2290-2293, the reply document 2295-2303 with its 200 at 2305-2306 and
//       the empty document after the loop 2310-2320)
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCapsModule.cs
//     (ConfigOptions' AllowCapGroupMemberData field initialiser 53 and
//       RegionLoaded's read of Cap_GroupMemberData 137-152)
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleStreamHandler.cs
//     (Handle 76-104: the registration carries no auth, and the catch at 98-101
//       answers 500 to anything the process throws)
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpResponse.cs
//     (DefaultContentType 10, private, and the one the recording reads by
//       reflection because no answer sets a content type)
//   Source/OpenSim.Framework.Servers.HttpServer/Interfaces/IOSHttpRequest.cs
//     (HttpMethod 44 and InputStream 45, the two the handler reads)
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs (GroupMembersRequest 828-845,
//     GroupRoleDataRequest 866-873 and GetRequestingAgentIDStr 1697-1700)
//   Addons/OpenSim.Addons.Groups/ForeignImporter.cs (ConvertGroupMembersData
//     40-57, the narrowing both connectors apply to every member row)
//   Addons/OpenSim.Addons.Groups/IGroupsServicesConnector.cs (GetGroupMembers 41
//     and GetGroupRoles 46)
//   Source/OpenSim.Framework/GroupData.cs (GroupMembersData 99-109 and
//     GroupRolesData 111-119)
//   Source/OpenSim.Framework/Util.cs (ParseUniversalUserIdentifier 3928-4009 and
//     UTF8NBGetbytes)
//   Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini
//     (Cap_GroupMemberData 941)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `GroupMemberData` capability: the viewer's group panel reading a group's
//! members, their titles and their powers.
//!
//! `BunchOfCaps.OnRegisterCaps` (207-211) registers the name on every agent's
//! cap set as a `SimpleStreamHandler` on a random path, behind
//! `ConfigOptions.AllowCapGroupMemberData`, and `caps_policy` grants it in the
//! unconditional group for the reason `BunchOfCapsModule.cs` gives: the flag is
//! a field initialiser at 53 that `RegionLoaded`'s section block only ever
//! overwrites (143-144), so a region with no `[ClientStack.LindenCaps]` section
//! at all still grants the cap, and `RegionServerDefaults.ini` 941 ships
//! `Cap_GroupMemberData = "localhost"`. The handler is
//! [`GroupMemberData` 2167-2321], which answers a method other than POST with
//! 404 and returns before the loop (2169-2173), then runs one `while (true)`
//! whose every exit but one is a `break` falling through to the empty document
//! at 2310-2320: no groups module (2180-2182), no presence or one that is a
//! child, deleted or mid-crossing (2184-2189), a `group_id` key that is missing
//! or not a uuid (2204-2206), a zero id with no active group behind it
//! (2208-2213), a role list that is null or empty (2215-2217) and a member list
//! that is null or empty (2219-2221). The one `return` inside the loop is the
//! parse's catch, which answers 400 (2193-2202). The success path sorts the
//! roles by member count descending (2229), tallies the titles and the powers
//! over them (2231-2251), picks the default powers as the value the most roles
//! carry (2256-2265), writes one map per member keyed by the agent id
//! (2267-2288) and answers 200 with `OSDParser.SerializeLLSDXmlString` over the
//! whole document (2295-2306). No content type is set on any path, so every
//! answer carries [`DEFAULT_MIME`], the layer's own.
//!
//! **The handler tests no permission of any kind.** Not membership, not a power,
//! not god mode, and not even that the group exists: the only refusals are the
//! loop's eight `break`s — the shapes above, the presence guard's two tests at
//! 2186 and 2189, and the titles test at 2253-2254 that cannot fire — and each
//! of them answers 200 with an empty document rather than refusing.
//! Any agent who can reach the caps
//! listener and name a group id reads that group's whole member list, titles and
//! powers included, whether or not it belongs to the group. That is the pin's
//! behaviour and not an omission here; the viewer's own group panel is what
//! reaches it, and the (366) UDP path beside it tests nothing either — the
//! region's `group_members` bridge answers that one from the same connector.
//! [docs/found/Q762.md](../../../docs/found/Q762.md) records it.
//!
//! # Divergences
//!
//! [docs/found/Q762.md](../../../docs/found/Q762.md) records every departure
//! this module makes from the pin, and there are four:
//!
//! - An unwired region, which the pin has no state for, answers 501 for the
//!   reason `environment_caps.rs` 271-277 gives: the pin's module holds its scene
//!   and registers only from `OnRegisterCaps`, so there is no state in which the
//!   pin answers here, and the pin's own answer for an absent presence is a 200
//!   with an empty document, which would hide an unwired region behind a
//!   plausible list. A frame read that fails is a server fault and answers 500,
//!   as `parcel_properties.rs` 153-168 does; so is either list read that fails,
//!   under [`SimpleStreamHandler`]'s catch at 98-101. The active-group fallback
//!   at 2208-2213 makes no read of its own — it reads the session's cached
//!   `ActiveGroupId` — so it answers neither and can raise no 500 (Q762).
//! - `titles.Count == 0` (2253-2254) is unreachable, because every role either
//!   adds the empty key or adds its own and 2216-2217 has already refused an
//!   empty role list. The port keeps the test and records why it cannot fire.
//! - A null and an empty `Title` are one value here and not two. The pin's
//!   `GroupMembersData.Title` is a `string` that the service leaves null for a
//!   member whose selected role is not a visible one, and it folds both spellings
//!   onto the `string.Empty` key at 2238-2250 and looks the same key up at
//!   2275-2281, so the two produce the same bytes; Ferroan's
//!   [`MemberRecord::title`](ferroan_services::groups::MemberRecord::title) is
//!   text with the null folded, which arrives here as the one key already. The
//!   same holds for `OnlineStatus`, whose null and empty spellings both write no
//!   `last_login` (2271-2272).
//! - The session cache the zero-id fallback reads has four writers at the pin and
//!   three here. `LLClientView.m_activeGroupID` has no initialiser at 418, so a
//!   fresh client holds `UUID.Zero`; `RefreshGroupMembership` (13198-13239) then
//!   fills it from `GetActiveMembershipData` at 13225 or clears it at 13234, and
//!   the `ScenePresence` constructor calls that at 1253;
//!   `SendAgentDataUpdate` overwrites it at 3166 under the same-agent guard at
//!   3164, on every (386) and (387) the region sends for the agent; a crossing
//!   arrival overwrites it at `ScenePresence.cs` 5468 when the arriving agent's
//!   group is one the client belongs to and asks the groups module for another
//!   update at 5474-5478 when it is not; and `NPCModule.cs` 233 writes it on an
//!   NPC's own client view at its creation.
//!
//!   Ferroan carries the first three. The constructor refresh is the arrival:
//!   `serve_agent` reads [`GroupsClient::active_membership`] beside the
//!   membership map it already read for the (386) chain, applies 13221's key test
//!   to that same map, and hands the answer to the circuit as
//!   `ArrivalConfig::active_group`, which `send_arrival` posts after the `Arrive`
//!   that builds the presence it lands on. Zero posts nothing, because the fresh
//!   presence already holds zero and a zero post could land after a crossing's
//!   restore. The crossing arrival is the hop: `apply_agent_data` reads the three
//!   keys `AgentData.Unpack` reads under `TryGetValue`
//!   (`ChildAgentDataUpdate.cs` 715-722), resolves 5466's `IsGroupMember`
//!   (`LLClientView.cs` 421) against the group service — this region holds no
//!   cache for a client that belongs to another one — and rides the answer on
//!   `HopReturn::active_group` into the frame's `Complete` arm, which overwrites
//!   the presence only when the hop carried a group. A teleport carries none,
//!   because `DoTeleportInternal` copies with `isCrossUpdate` false
//!   (`EntityTransferModule.cs` 1168, 1397). `SendAgentDataUpdate` is
//!   `send_agent_data_update`'s `SceneCall::ActiveGroup`, with the id the (387)
//!   carries.
//!
//!   Two departures are left, and neither is one this cap reads a wrong answer
//!   from. The 5474-5478 branch, for a group the client does not belong to, asks
//!   the groups module for another update; Ferroan carries no group there too,
//!   which is the half the cache is, and sends no update. And the NPC record's
//!   fourth word is carried but unposted
//!   (`npc.rs` 439-440, against 233), so a bot reads the zero.
//!   [docs/found/Q762.md](../../../docs/found/Q762.md) records all of it.
//!
//! # Bounds
//!
//! This cap adds no bound of its own, and the reason is the one
//! [docs/limits/groups.reply-rows.md](../../../docs/limits/groups.reply-rows.md)
//! gives for the two member lists it names: what the reply is built from is
//! already bounded from without, by the store's `groups.store-rows` (100,000 rows
//! per read) and `groups.store-row-bytes` (64 MiB of text per read), and a count
//! of this module's on the member list would refuse a list the pin answers — the
//! refusal Q824 took back off the service's notice path for exactly that reason.
//! The request body is bounded before it is read, by the caps listener's own
//! `region.cap-body-bytes` (8 MiB) and the LLSD parsers' `llsd.parsed-bytes`.
//!
//! The byte-for-byte comparison is
//! [tools/group-members-oracle](../../../tools/group-members-oracle/README.md):
//! `cargo xtask group-members members-generate` writes
//! [`fixtures/group-members/observations.json`](../../../fixtures/group-members/README.md)
//! and `cargo xtask group-members members-verify` requires the same document, so
//! a pin move moves the fixture instead of passing quietly.
//! `every_recorded_cap_row_answers_the_pinned_bytes` at the foot of this file
//! replays all 31 cap rows through the real handler over a stub connector that
//! answers the rows the recording stubbed, and compares the status, the content
//! type and the whole body. Every one of the 31 is compared; the table that used
//! to hold the 31st, `in-transit`, is gone because the crossing leg it named is
//! ported now (Q762).
//!
//! The role sort at 2229 is a port of its own. `List<T>.Sort(Comparison<T>)` is
//! .NET's introsort and not a stable sort, so its order among roles of an equal
//! member count is the runtime's and not the input's. The engine is
//! `ferroan_scene::dotnet_sort`, which this crate already depends on and which
//! Q731 wrote for the LLRAW lookup table over finite heights; D-Q731 deferred
//! sharing one engine until a second caller arrived, and
//! [D-Q762](../../../docs/decisions/D-Q762-region-shares-the-scenes-introsort.md)
//! records this one. [tools/sort-oracle](../../../tools/sort-oracle/README.md)
//! records the runtime's order over 305 deterministic inputs under this cap's
//! comparator into
//! [fixtures/dotnet-sort/battery.txt](../../../fixtures/dotnet-sort/battery.txt),
//! and the engine's own tests replay them. The cap's `titles-mixed-tie` row is
//! what tells the two orders apart in the bytes the handler answers: three roles
//! at 2, 2 and 3 members come out M, A, Z from the pin and M, Z, A from a stable
//! sort.

use std::collections::HashMap;
use std::sync::Arc;

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapExchange, CapService};
use ferroan_llsd::{Llsd, Map, from_xml, to_xml_spaced};
use ferroan_scene::TerrainFrame;
use uuid::Uuid;

use crate::groups::{GroupsClient, member_agent_id};

/// The cap name `OnRegisterCaps` (207) registers, under the flag its gate reads.
pub const CAP_NAME: &str = "GroupMemberData";
/// `HttpResponse.DefaultContentType` (`OSHttpServer/HttpResponse.cs` 10). The
/// handler sets no content type on any path — 2305-2306 and 2319-2320 write the
/// status and the buffer and nothing else — so every answer carries it, as the
/// pin's HTTP layer writes it.
const DEFAULT_MIME: &str = "text/html;charset=UTF-8";

/// Answers the `GroupMemberData` cap for one region.
pub struct GroupMemberDataCaps {
    /// The region frame, for the presence read that stands in for the pin's
    /// `TryGetScenePresence` and the guard flags beside it (2184-2189). `None`
    /// before the frame is up, which is the state the handler answers 501 for.
    frame: Option<Arc<TerrainFrame>>,
    /// The group connector, for the two reads the pin makes through
    /// `IGroupsModule` — `GroupRoleDataRequest` (2215) and `GroupMembersRequest`
    /// (2219) — and for the active group the zero id falls back to (2210). Its
    /// `registered` is the pin's `m_GroupsModule is null` (2180-2182).
    groups: GroupsClient,
}

impl GroupMemberDataCaps {
    pub fn new(frame: Option<Arc<TerrainFrame>>, groups: GroupsClient) -> Self {
        Self { frame, groups }
    }

    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    /// The handler, in the pin's order (`BunchOfCaps.cs` 2167-2321).
    ///
    /// The pin's `while (true)` runs once here: every `break` leaves it for the
    /// code after the loop, which is [`empty`], and the only `return` inside it
    /// is the parse's 400. So the loop is a guard chain and is written as one.
    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if exchange.name != CAP_NAME {
            return CapAnswer::miss();
        }
        // 2169-2173: a method other than POST is 404, compared ordinally as the
        // pin compares `httpRequest.HttpMethod`, and it returns before the loop,
        // so no body is read and no document is written.
        if exchange.method != "POST" {
            return status(StatusCode::NOT_FOUND, Vec::new());
        }
        // 2180-2182: the module read is the loop's first statement, so a region
        // with no groups module answers the empty document with the zero id the
        // initializer at 2176 gave, and never reads the body: a body that would
        // have answered 400 under a missing module answers 200 here as it does
        // at the pin.
        if !self.groups.registered() {
            return empty(Uuid::nil(), exchange.agent_id);
        }
        // 2184-2189: the presence guard, in the pin's three tests. `seated` is
        // the frame's own per-agent read of the flags the guard reads: a missing
        // entry is the pin's `sp == null || sp.IsDeleted`, since a departure
        // removes the presence together with its viewer, `Seat::child` is
        // `ScenePresence.IsChildAgent` (1001), the flag the frame's own agent
        // list filters on, and the two crossing words are `IsInTransit` (1120)
        // and `IsInLocalTransit` (1137), which the frame stores off the region's
        // own transition and not off any packet (Q511c, Q762).
        //
        // The third leg is the pin's `IsInTransit && !IsInLocalTransit`, and the
        // exception inside it is the whole of that leg's meaning: `ScenePresence.cs`
        // 1134-1136 calls the word "only valid if IsInTransit is true", "only
        // false on HG tps" and "used work arounf viewers asking source region
        // about destination user", so a local crossing is answered like a seated
        // agent and only a crossing the source region does not mark local is
        // refused. The circuit raises both words together from the destination
        // region's `RegionLocY` (`EntityTransferModule.cs` 1006-1007, whose `reg`
        // is the destination base region `GetTeleportDestinationRegion` resolved
        // at 793), so a root agent crossing out of a region at `RegionLocY` zero
        // gets the empty document before its body is read, and one crossing
        // anywhere else does not. The frame's absence is the region not being
        // wired at all, and a read the frame cannot answer is a server fault.
        let Some(frame) = &self.frame else {
            tracing::warn!(
                "ferroan-region: GroupMemberData for {} with no frame up",
                exchange.agent_id
            );
            return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
        };
        let seated = match frame.seated(exchange.agent_id) {
            Ok(pending) => match pending.wait().await {
                Ok(seated) => seated,
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the GroupMemberData presence read failed: {error}"
                    );
                    return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
                }
            },
            Err(error) => {
                tracing::warn!("ferroan-region: the GroupMemberData presence read failed: {error}");
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            }
        };
        // 2185-2189: no presence, the `IsChildAgent` beside it, and the
        // mid-crossing leg. A view child, a root culled to a neighbour and a root
        // crossing out of a region the pin does not mark local all answer the
        // empty document, carrying the zero id the initializer at 2176 gave, and
        // all three answer it before the body at 2193 is read.
        if seated.is_none_or(|seat| seat.child || (seat.transit && !seat.local_transit)) {
            return empty(Uuid::nil(), exchange.agent_id);
        }
        // `sp.ControllingClient.ActiveGroupId`, the session's own cached choice,
        // which 2210 falls back to and which no service call answers (Q762). The
        // frame holds no client to cache it on, so the word rides on the presence
        // record and the circuit posts it as `SceneCall::ActiveGroup` on every
        // (387) it sends for this agent.
        let cached = seated.map_or(Uuid::nil(), |seat| seat.active_group);
        // 2193-2202: the body is LLSD XML that deserializes to a map. `Deserialize`
        // throws on a body that is not LLSD XML and the cast to a map throws on
        // one that is LLSD and not a map, and both land in the one catch, which
        // answers 400 and returns. The body is already inside
        // `region.cap-body-bytes` and the parse inside `llsd.parsed-bytes`.
        let Ok(parsed) = from_xml(&exchange.body) else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        let Llsd::Map(request) = &parsed else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        // 2204-2206: the key, and its value as a uuid. Either miss leaves the id
        // at the zero the initializer gave, and the empty document carries it.
        let Some(named) = request.get("group_id") else {
            return empty(Uuid::nil(), exchange.agent_id);
        };
        let Llsd::Uuid(named) = named else {
            return empty(Uuid::nil(), exchange.agent_id);
        };
        let mut group = *named;
        // 2208-2213: a zero id falls back to the session's cached active group,
        // and a zero there too breaks. The cache is `LLClientView.m_activeGroupID`
        // (418), written by `SendAgentDataUpdate` (3164-3168) on every (386) and
        // (387) the region sends for this agent and restored from the arriving
        // agent's crossing record at `ScenePresence.cs` 5468 when the client is a
        // member of it. The pin makes no service call here and can answer 500 on
        // none, so a stored membership that changed since the last (387) is not
        // what this answers: the staleness is the pin's and is reproduced, and
        // `docs/found/Q762.md` records the one writer Ferroan has no data for
        // (Q762).
        if group.is_nil() {
            group = cached;
        }
        if group.is_nil() {
            return empty(Uuid::nil(), exchange.agent_id);
        }
        // 2215-2217: `GroupRoleDataRequest` (866-873) asks the connector for the
        // group's roles and answers whatever it gives. Ferroan's
        // [`GroupsClient::group_roles`] is that read, and a group with no roles
        // answers an empty list on both arms of the connector, so the pin's null
        // test and its count test are one test here.
        let mut roles = match self.groups.group_roles(exchange.agent_id, group).await {
            Ok(roles) => roles,
            Err(error) => {
                tracing::warn!("ferroan-region: the GroupMemberData role read failed: {error}");
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            }
        };
        if roles.is_empty() {
            return empty(group, exchange.agent_id);
        }
        // 2219-2221: `GroupMembersRequest` (828-845), the same read the (366)
        // bridge makes, and the same one test for the same reason.
        let members = match self.groups.group_members(exchange.agent_id, group).await {
            Ok(members) => members,
            Err(error) => {
                tracing::warn!("ferroan-region: the GroupMemberData member read failed: {error}");
                return status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
            }
        };
        if members.is_empty() {
            return empty(group, exchange.agent_id);
        }
        // 2223: the count is the list's length, and it is the number the reply
        // carries and not the number of keys the reply holds.
        let member_count = i32::try_from(members.len()).unwrap_or(i32::MAX);
        // 2229: `roles.Sort(CompareRolesByMembersDesc)`, which is
        // `-(x.Members.CompareTo(y.Members))` (2085-2088) over .NET's unstable
        // `List.Sort`. That sort is `ArraySortHelper`'s introsort and its order
        // among roles of an equal member count is decided by the pivot and the two
        // scans around it and not by the input order, so a stable sort answers a
        // different document on a mixed tie: the recording's `titles-mixed-tie`
        // row holds three roles at 2, 2 and 3 members and the pin emitted M, A, Z
        // where `sort_by_key` emits M, Z, A. `ferroan_scene::dotnet_sort` is the
        // port of that sort, made public for this caller by D-Q762 rather than
        // duplicated, and the comparator here is the pin's read the other way
        // round.
        ferroan_scene::dotnet_sort::sort(&mut roles, |left, right| {
            right.members.cmp(&left.members)
        });
        // 2231-2251: the tally, in the sorted order. The pin's `powers` is
        // a `Dictionary<ulong, int>` that enumerates in insertion order and sees
        // no removal, so the vector keeps that order for the tie at 2260 and the
        // map holds the count; its `titles` is a `Dictionary<string, int>` and
        // the array the same strings in the same order. The tally at 2235-2236
        // counts **roles**, not members, which is what makes three roles of one
        // powers value beat two of another however the members are spread.
        let mut titles: HashMap<String, i32> = HashMap::new();
        let mut list: Vec<Llsd> = Vec::new();
        let mut order: Vec<u64> = Vec::new();
        let mut tally: HashMap<u64, i32> = HashMap::new();
        for role in &roles {
            match tally.get_mut(&role.powers) {
                Some(count) => *count += 1,
                None => {
                    order.push(role.powers);
                    tally.insert(role.powers, 1);
                }
            }
            if titles.contains_key(&role.title) {
                continue;
            }
            let index = i32::try_from(titles.len()).unwrap_or(i32::MAX);
            titles.insert(role.title.clone(), index);
            list.push(Llsd::String(role.title.clone()));
        }
        // 2253-2254: unreachable, and kept as the pin writes it. Every role above
        // added the empty key or its own, and 2216-2217 refused an empty role
        // list, so `titles` holds at least one entry here.
        if titles.is_empty() {
            return empty(group, exchange.agent_id);
        }
        // 2256-2265: the default is the powers value the most roles carry, and
        // the loop's test is a strict `>`, so the first one inserted wins a tie.
        let mut default_powers = 0u64;
        let mut most = -1i32;
        for powers in &order {
            let count = tally.get(powers).copied().unwrap_or_default();
            if count > most {
                default_powers = *powers;
                most = count;
            }
        }
        // 2267-2288: one map per member, keyed by the agent id's text. The key is
        // the narrowed uuid, because both connectors narrowed the stored
        // principal through `ForeignImporter.ConvertGroupMembersData` (40-57) and
        // `Util.ParseUniversalUserIdentifier` (3928-4009) before the region saw
        // it, and [`member_agent_id`] narrows it the same way; a row whose text
        // the narrowing refuses answers the nil and is kept either way, so the
        // map never loses a member and never over-counts one. `OSDMap` enumerates
        // in insertion order, which is the order the service answered.
        let mut rows: Map = Map::new();
        for member in &members {
            let mut row: Map = Map::new();
            // 2271-2272: a null and an empty `OnlineStatus` write nothing, and
            // both arrive here as the empty text.
            if !member.online_status.is_empty() {
                row.insert(
                    "last_login".to_owned(),
                    Llsd::String(member.online_status.clone()),
                );
            }
            // 2273-2274: the powers the default does not carry, as `ToString("X")`
            // over a `ulong` writes them — uppercase, unpadded, no `0x`.
            if member.agent_powers != default_powers {
                row.insert(
                    "powers".to_owned(),
                    Llsd::String(format!("{:X}", member.agent_powers)),
                );
            }
            // 2275-2281: the title's index in the array above. The pin's two
            // branches — a null title looks up `string.Empty` and a text one
            // looks up its own — are one lookup here, because the null has
            // already folded onto the empty text. An index of zero is the array's
            // first title and carries no key.
            if let Some(index) = titles.get(&member.title)
                && *index != 0
            {
                row.insert("title".to_owned(), Llsd::Integer(*index));
            }
            // 2282-2283: the string "true", and not an LLSD boolean.
            if member.is_owner {
                row.insert("owner".to_owned(), Llsd::String("true".to_owned()));
            }
            // 2284-2285.
            if member.contribution != 0 {
                row.insert(
                    "donated_square_meters".to_owned(),
                    Llsd::Integer(member.contribution),
                );
            }
            rows.insert(
                member_agent_id(&member.agent_id).to_string(),
                Llsd::Map(row),
            );
        }
        // 2295-2306: the document in the pin's key order, `SerializeLLSDXmlString`
        // over it, and 200 with no content type set.
        let mut defaults: Map = Map::new();
        defaults.insert(
            "default_powers".to_owned(),
            Llsd::String(format!("{:X}", default_powers)),
        );
        let mut document: Map = Map::new();
        document.insert("group_id".to_owned(), Llsd::Uuid(group));
        document.insert("agent_id".to_owned(), Llsd::Uuid(exchange.agent_id));
        document.insert("member_count".to_owned(), Llsd::Integer(member_count));
        document.insert("defaults".to_owned(), Llsd::Map(defaults));
        document.insert("titles".to_owned(), Llsd::Array(list));
        document.insert("members".to_owned(), Llsd::Map(rows));
        status(StatusCode::OK, to_xml_spaced(&Llsd::Map(document)))
    }
}

/// 2310-2320: the document the loop's every `break` falls through to. The group
/// id is whichever one 2208 had resolved when the break happened — the zero the
/// initializer at 2176 gave for the breaks before it — and the rest is the empty
/// answer the pin writes: a zero count, a `defaults` map that carries no
/// `default_powers` key at all, an empty `titles` array and an empty `members`
/// map, and a 200.
fn empty(group: Uuid, agent: Uuid) -> CapAnswer {
    let mut document: Map = Map::new();
    document.insert("group_id".to_owned(), Llsd::Uuid(group));
    document.insert("agent_id".to_owned(), Llsd::Uuid(agent));
    document.insert("member_count".to_owned(), Llsd::Integer(0));
    document.insert("defaults".to_owned(), Llsd::Map(Map::new()));
    document.insert("titles".to_owned(), Llsd::Array(Vec::new()));
    document.insert("members".to_owned(), Llsd::Map(Map::new()));
    status(StatusCode::OK, to_xml_spaced(&Llsd::Map(document)))
}

fn status(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: DEFAULT_MIME.to_owned(),
        body,
        content_range: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::extract::Form;
    use axum::routing::post;
    use ferroan_config::Config;
    use ferroan_scene::parcels::test_parcel_cover;
    use ferroan_scene::{AvatarLook, DeleteRights, Presence, ViewerLink};
    use std::sync::{Mutex, OnceLock};

    /// The rows each targeted test replays, by name. The full replay covers all
    /// thirty-one and skips none; these name one leg of the guard chain each, so
    /// that a change to one leg fails the test that says which leg it is and not
    /// only the one that happens to come first in the recording's order.
    const METHOD_ROWS: &[&str] = &["get-is-404", "put-is-404", "delete-is-404"];
    const PARSE_ROWS: &[&str] = &["bad-llsd-is-400", "empty-body-is-400"];
    const MODULE_ROWS: &[&str] = &["no-module"];
    const PRESENCE_ROWS: &[&str] = &["no-presence", "child-agent", "deleted-presence"];
    /// The guard's third leg, `IsInTransit && !IsInLocalTransit` (2188-2189), in
    /// both of its halves: a crossing the pin does not mark local is refused with
    /// no read at all, and a local one is answered like a seated agent. Q762.
    const TRANSIT_ROWS: &[&str] = &["in-transit", "local-transit-is-answered"];
    const GROUP_ROWS: &[&str] = &[
        "group-id-missing",
        "group-id-not-a-uuid",
        "group-id-zero-and-no-active",
        "group-id-zero-and-active",
    ];
    const LIST_ROWS: &[&str] = &["roles-null", "roles-empty", "members-null", "members-empty"];

    /// The recording `tools/group-members-oracle` writes from Pin10 and this
    /// module replays. Embedded at compile time, as the client's own half of
    /// the same document is (`crates/ferroan-client/src/circuit_groups.rs`'s
    /// `members_recording`), so a regeneration rebuilds this test target and
    /// cannot land under a binary built from the rows before it. Parsed once:
    /// it is 170 kB and thirty rows of it are read per replay.
    fn recording() -> &'static serde_json::Value {
        static RECORDING: OnceLock<serde_json::Value> = OnceLock::new();
        RECORDING.get_or_init(|| {
            serde_json::from_str(include_str!(
                "../../../fixtures/group-members/observations.json"
            ))
            .expect("fixtures/group-members/observations.json")
        })
    }

    fn cap_cases() -> &'static [serde_json::Value] {
        static CASES: OnceLock<Vec<serde_json::Value>> = OnceLock::new();
        CASES
            .get_or_init(|| {
                recording()["cap_cases"]
                    .as_array()
                    .expect("the recording carries cap rows")
                    .clone()
            })
            .as_slice()
    }

    fn case(row: &serde_json::Value) -> &str {
        row["case"].as_str().expect("every row is named")
    }

    /// The recorded rows a targeted test names, in the order it names them.
    fn rows_named(names: &[&str]) -> Vec<&'static serde_json::Value> {
        names
            .iter()
            .map(|name| {
                cap_cases()
                    .iter()
                    .find(|row| case(row) == *name)
                    .unwrap_or_else(|| panic!("{name} is named but the recording has no such row"))
            })
            .collect()
    }

    /// The recording's acting agent, the group it names and the group its active
    /// membership falls back to. Read off the recording and not written as
    /// constants here, so that a regenerated fixture moves both sides together.
    fn agent() -> Uuid {
        id("agent")
    }

    fn id(key: &str) -> Uuid {
        recording()[key]
            .as_str()
            .unwrap_or_else(|| panic!("the recording carries no {key}"))
            .parse()
            .unwrap_or_else(|error| panic!("the recording's {key} does not parse: {error}"))
    }

    /// One uuid the row's own `presence` block carries. The oracle's
    /// `Harness.AddPresence` sets the client's `ActiveGroupId` to the case's own
    /// value and records it beside the three flags, so the cached active group is
    /// a per-row word and not the recording's top-level `active_group`: a row
    /// that configures none carries the zero, and `group-id-zero-and-active`
    /// carries the recording's (Q762).
    fn presence_id(row: &serde_json::Value, key: &str) -> Uuid {
        row["presence"][key]
            .as_str()
            .unwrap_or_else(|| panic!("{}: the presence carries no {key}", case(row)))
            .parse()
            .unwrap_or_else(|error| {
                panic!(
                    "{}: the presence's {key} does not parse: {error}",
                    case(row)
                )
            })
    }

    /// The bytes the request carried. The oracle writes them as the uppercase
    /// hex of what it posted, and as `-` where the pin never read a body at all.
    fn request_of(row: &serde_json::Value) -> Vec<u8> {
        unhex(
            row["body"].as_str().expect("the body is hex or a dash"),
            case(row),
        )
    }

    /// The bytes the pin wrote, from the recording's own `raw_buffer` and not
    /// from its `raw_text`: the latter is a UTF-8 decode of the former, and the
    /// comparison this module promises is over bytes.
    fn reply_of(row: &serde_json::Value) -> Vec<u8> {
        unhex(
            row["raw_buffer"].as_str().expect("the raw buffer"),
            case(row),
        )
    }

    fn unhex(text: &str, name: &str) -> Vec<u8> {
        if text == "-" {
            return Vec::new();
        }
        assert!(
            text.len().is_multiple_of(2),
            "{name}: the hex has an odd length"
        );
        (0..text.len() / 2)
            .map(|index| {
                u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                    .unwrap_or_else(|error| panic!("{name}: the hex does not decode: {error}"))
            })
            .collect()
    }

    /// The exchange the row names: the method it posted, the body it posted and
    /// the acting agent. The name and the path are the registration's
    /// (207-211), and the query and the range are the ones a viewer's group panel
    /// never carries.
    fn exchange_for(row: &serde_json::Value) -> CapExchange {
        CapExchange {
            name: CAP_NAME.to_owned(),
            path: format!("/CAPS/{CAP_NAME}0000/"),
            method: row["method"].as_str().expect("the method").to_owned(),
            query: String::new(),
            range: None,
            body: request_of(row),
            agent_id: agent(),
            peer: None,
        }
    }

    /// What the stub answers, and the assertion every replayed row makes.
    ///
    /// The pin sets no content type on any path — 2305-2306 and 2319-2320 write
    /// the status and the buffer and nothing else — so the recording says so on
    /// every row and the answer carries [`DEFAULT_MIME`], the layer's own. Both
    /// halves are asserted rather than assumed: a row that grew a content type
    /// would otherwise compare against one this module invented.
    fn expect_row(answer: &CapAnswer, row: &serde_json::Value) {
        let name = case(row);
        assert!(
            answer.handled,
            "{name}: the cap answered, so the chain reached it"
        );
        assert_eq!(
            answer.status.as_u16(),
            row["status"].as_u64().expect("the status") as u16,
            "{name}: the status"
        );
        assert_eq!(
            row["content_type_set"],
            serde_json::json!(false),
            "{name}: the pin set no content type"
        );
        assert_eq!(
            row["content_type"],
            serde_json::Value::Null,
            "{name}: the pin set no content type"
        );
        assert_eq!(
            answer.content_type,
            row["default_content_type"]
                .as_str()
                .expect("the layer's default")
                .to_owned(),
            "{name}: the content type"
        );
        assert_eq!(answer.body, reply_of(row), "{name}: the body");
        assert!(
            answer.content_range.is_none(),
            "{name}: no range on a cap answer"
        );
    }

    /// A groups service on loopback that answers the handler's reads from XML the
    /// recording's own rows build, and records every read it took.
    ///
    /// The remote connector is the production path both reads reach over a wire
    /// (`GroupsServiceRemoteConnector.cs` 399-455), so the handler is fed parsed
    /// and not fabricated: [`GroupsClient::group_roles`] and
    /// [`GroupsClient::group_members`] run `result_rows`, `parse_roles` and
    /// `parse_members` over exactly the text the pin's service writes for the
    /// same rows. The stub stands where the oracle's `StubGroups` stands — at
    /// `IGroupsModule` — so what the groups service answers a requesting agent
    /// who is not in the group is out of this row's question here too, as it is
    /// there.
    struct Service {
        client: GroupsClient,
        /// What the service answers next, swapped per row.
        answer: Arc<Mutex<Answer>>,
        /// Every module read the handler posted, as the method's recording name
        /// and the group id, in order.
        calls: Arc<Mutex<Vec<(&'static str, String)>>>,
        shutdown: Option<tokio::sync::oneshot::Sender<()>>,
        server: Option<tokio::task::JoinHandle<()>>,
    }

    /// The two lists and the active membership the service answers.
    #[derive(Clone)]
    struct Answer {
        roles: String,
        members: String,
        active: String,
    }

    impl Answer {
        fn reply_to(&self, method: &str) -> String {
            match method {
                "GETGROUPROLES" => self.roles.clone(),
                "GETGROUPMEMBERS" => self.members.clone(),
                "GETMEMBERSHIP" => self.active.clone(),
                other => panic!("the handler posted an unknown METHOD: {other}"),
            }
        }
    }

    /// The recording's name for one posted `METHOD`. The stub stands at the
    /// connector, where the pin's `IGroupsModule` methods have already become
    /// `GetGroupRoles` and `GetGroupMembers` (866-873 and 828-845); the fixture
    /// records the module methods and these are the two names they carry. The
    /// third is the active-membership read, whose module method is
    /// `GetAgentActiveMembership` (748-756): the pin's cap never posts it,
    /// because 2210 reads the client's own cache, and it is named here so that a
    /// handler which does post it is recorded under a name no row holds rather
    /// than dropped from the record (Q762).
    fn module_name(method: &str) -> &'static str {
        match method {
            "GETGROUPROLES" => "GroupRoleDataRequest",
            "GETGROUPMEMBERS" => "GroupMembersRequest",
            "GETMEMBERSHIP" => "GetAgentActiveMembership",
            other => panic!("the handler posted an unknown METHOD: {other}"),
        }
    }

    /// `NullResult` (`GroupsServiceRobustConnector.cs` 424-427 and 931-935): a
    /// `RESULT` of the text `NULL` beside a `REASON` the reader drops, which is
    /// what the service writes for a list that is null **or empty** (457-459 for
    /// the members and 591-594 for the roles).
    fn null_xml() -> String {
        "<?xml version=\"1.0\"?><ServerResponse><RESULT>NULL</RESULT>\
         <REASON>No members</REASON></ServerResponse>"
            .to_owned()
    }

    /// The list reply `ServerUtils.BuildXmlResponse` writes for a dictionary of
    /// `r-0`, `r-1`, … or `m-0`, `m-1`, … entries, in the shape
    /// `fixtures/groups/service.json` records for `GETGROUPROLES` and
    /// `GETGROUPMEMBERS`. An empty one answers `<RESULT type="List"></RESULT>`,
    /// which [`ferroan_http`] reads as an empty map and `result_rows` as a list
    /// with no rows.
    fn list_xml(
        prefix: &str,
        rows: &[serde_json::Value],
        one: fn(&serde_json::Value) -> String,
    ) -> String {
        let mut text =
            String::from("<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">");
        for (index, row) in rows.iter().enumerate() {
            text.push_str(&format!("<{prefix}-{index} type=\"List\">"));
            text.push_str(&one(row));
            text.push_str(&format!("</{prefix}-{index}>"));
        }
        text.push_str("</RESULT></ServerResponse>");
        text
    }

    /// One member row's nine keys, in the order the writer sets them
    /// (`GroupsExtendedData.cs` 201-218) and the order the recorded replies
    /// carry. `AccessToken` is always empty: `GetGroupMembers` never assigns it.
    fn member_xml(row: &serde_json::Value) -> String {
        format!(
            "<AcceptNotices>True</AcceptNotices><AccessToken></AccessToken>\
             <AgentID>{agent}</AgentID><AgentPowers>{powers}</AgentPowers>\
             <Contribution>{contribution}</Contribution>\
             <IsOwner>{owner}</IsOwner><ListInProfile>True</ListInProfile>\
             <OnlineStatus>{status}</OnlineStatus><Title>{title}</Title>",
            agent = text_of(row, "agent_id"),
            powers = text_of(row, "agent_powers"),
            contribution = row["contribution"]
                .as_i64()
                .expect("the member has a contribution"),
            owner = match row["is_owner"]
                .as_bool()
                .expect("the member says whether it owns")
            {
                true => "True",
                false => "False",
            },
            status = text_of(row, "online_status"),
            title = text_of(row, "title"),
        )
    }

    /// One role row's six keys, `_GetGroupRoles` (1074-1097) filling all six.
    fn role_xml(row: &serde_json::Value) -> String {
        format!(
            "<Description>{description}</Description><Members>{members}</Members>\
             <Name>{name}</Name><Powers>{powers}</Powers>\
             <RoleID>{role}</RoleID><Title>{title}</Title>",
            description = text_of(row, "description"),
            members = row["members"]
                .as_i64()
                .expect("the role counts its members"),
            name = text_of(row, "name"),
            powers = text_of(row, "powers"),
            role = text_of(row, "role_id"),
            title = text_of(row, "title"),
        )
    }

    /// One recorded text, written into the reply as it stands. A null is the
    /// empty element, which is what the pin's service writes for a null
    /// `OnlineStatus` or `Title` and what [`parse_members`] reads back as the
    /// empty text — the folding this module's fourth divergence records.
    ///
    /// No recorded text carries markup, and the assertion is here rather than an
    /// escape: an escape this module invented could differ from the pin's and
    /// turn a fixture regeneration into a failure that looks like a Ferroan
    /// fault.
    fn text_of(row: &serde_json::Value, key: &str) -> String {
        match row[key].as_str() {
            Some(value) => {
                assert!(
                    !value.contains('&') && !value.contains('<') && !value.contains('>'),
                    "{}'s {key} carries markup the writer does not escape: {value:?}",
                    case(row)
                );
                value.to_owned()
            }
            None => String::new(),
        }
    }

    /// The one active-membership reply the recording needs, for
    /// `group-id-zero-and-active`, and the shape a second one takes when a test
    /// points the store at a group other than the session's cache (Q762).
    /// `HandleGetMembership`'s non-`ALL` branch (404-414) answers `RESULT` as the
    /// membership's own dictionary, and [`GroupsClient::active_membership`] reads
    /// the four keys of it this handler uses. The `type="List"` is the writer's
    /// mark on a dictionary (`ServerUtils.BuildXmlResponse`), and the reader needs
    /// it: an element without it is a text leaf, so one carrying children would
    /// refuse to parse.
    fn active_xml(group: Uuid) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">\
             <GroupID>{group}</GroupID><GroupName>Active</GroupName>\
             <GroupTitle>Member</GroupTitle><GroupPowers>1</GroupPowers>\
             </RESULT></ServerResponse>"
        )
    }

    impl Service {
        async fn start() -> Self {
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("a loopback port");
            let address = socket.local_addr().expect("the bound address");
            let mut config = Config::parse(
                "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
                 ServicesConnectorModule=Groups Remote Service Connector\n",
            )
            .expect("the remote configuration parses");
            config.set("Groups", "GroupsServerURI", &format!("http://{address}/"));
            let answer = Arc::new(Mutex::new(Answer {
                roles: null_xml(),
                members: null_xml(),
                active: null_xml(),
            }));
            let calls: Arc<Mutex<Vec<(&'static str, String)>>> = Arc::new(Mutex::new(Vec::new()));
            let (shutdown, stopped) = tokio::sync::oneshot::channel();
            let handler_answer = Arc::clone(&answer);
            let handler_calls = Arc::clone(&calls);
            let app = Router::new().route(
                "/groups",
                post(move |Form(fields): Form<HashMap<String, String>>| {
                    let answer = Arc::clone(&handler_answer);
                    let calls = Arc::clone(&handler_calls);
                    async move {
                        let method = fields.get("METHOD").cloned().unwrap_or_default();
                        // Every METHOD is recorded, the active-membership read
                        // included. The pin's cap makes no such call -- 2210 reads
                        // `sp.ControllingClient.ActiveGroupId`, the client's own
                        // cache -- so a row's `calls` holds none, and a handler that
                        // asks the service anyway is now recorded under a name no row
                        // holds and fails `replay`'s comparison instead of passing
                        // behind a skip (Q762).
                        calls.lock().expect("the call lock").push((
                            module_name(&method),
                            fields.get("GroupID").cloned().unwrap_or_default(),
                        ));
                        let reply = answer.lock().expect("the answer lock").reply_to(&method);
                        (StatusCode::OK, [("content-type", "application/xml")], reply)
                    }
                }),
            );
            let server = tokio::spawn(async move {
                axum::serve(socket, app)
                    .with_graceful_shutdown(async move {
                        let _ = stopped.await;
                    })
                    .await
                    .expect("the stub server serves")
            });
            Self {
                client: GroupsClient::from_config(&config).expect("the remote connector opens"),
                answer,
                calls,
                shutdown: Some(shutdown),
                server: Some(server),
            }
        }

        /// Point the service at one recorded row and clear the read record.
        ///
        /// A null list and an empty one are two rows of the recording and one
        /// shape on the wire: the service writes `NullResult` for both, so the
        /// two rows differ only at the `IGroupsModule` layer the oracle's stub
        /// stands at, and the handler's null test and count test are one test
        /// here. The empty rows are answered with an empty `RESULT` list rather
        /// than a null, because that is the shape the local arm's empty vector
        /// arrives as and it is the leg the handler's one test has to cover; the
        /// null rows carry the other. Between them both legs are exercised.
        fn set(&self, row: &serde_json::Value) {
            let roles = match row["roles_null"].as_bool().expect("the flag") {
                true => null_xml(),
                false => list_xml(
                    "r",
                    row["roles"].as_array().expect("the roles are a list"),
                    role_xml,
                ),
            };
            let members = match row["members_null"].as_bool().expect("the flag") {
                true => null_xml(),
                false => list_xml(
                    "m",
                    row["members"].as_array().expect("the members are a list"),
                    member_xml,
                ),
            };
            let active = if row["presence"]["active_group"].as_str().unwrap_or_default()
                == recording()["active_group"]
                    .as_str()
                    .expect("the recording carries the active group")
            {
                active_xml(id("active_group"))
            } else {
                null_xml()
            };
            *self.answer.lock().expect("the answer lock") = Answer {
                roles,
                members,
                active,
            };
            self.calls.lock().expect("the call lock").clear();
        }

        /// Point the store's active-membership answer at a group other than the
        /// one a row's presence caches, so that a handler reading the store and
        /// one reading the session cannot be told apart by their bytes alone
        /// (Q762). [`Self::set`] answers the row's own cached group whenever the
        /// row carries the recording's, which is exactly the case where the two
        /// agree and the difference is invisible; this breaks that agreement. The
        /// read record is left alone, because the caller has already replayed.
        fn set_store_active(&self, group: Uuid) {
            self.answer.lock().expect("the answer lock").active = active_xml(group);
        }

        /// Answer one read with a reply the parse refuses, for the 500.
        fn refuse(&self, roles: &str) {
            self.answer.lock().expect("the answer lock").roles = roles.to_owned();
        }

        /// The module reads the handler made, in the spelling the recording's
        /// `calls` field uses.
        fn calls(&self) -> Vec<String> {
            self.calls
                .lock()
                .expect("the call lock")
                .iter()
                .map(|(name, group)| format!("{name}:{group}"))
                .collect()
        }

        /// The same reads without the group id, which is what separates the two
        /// list legs when the bytes they produce are the same.
        fn read_names(&self) -> Vec<&'static str> {
            self.calls
                .lock()
                .expect("the call lock")
                .iter()
                .map(|(name, _)| *name)
                .collect()
        }

        /// The reads the recording says this row made.
        fn expected_calls(row: &serde_json::Value) -> Vec<String> {
            row["calls"]
                .as_array()
                .unwrap_or_else(|| panic!("{}'s calls are a list", case(row)))
                .iter()
                .map(|call| call.as_str().expect("a call is text").to_owned())
                .collect()
        }

        /// Shut the stub down and close the client, so a test leaves nothing
        /// behind for the next one on this machine.
        async fn stop(mut self) {
            if let Some(shutdown) = self.shutdown.take() {
                let _ = shutdown.send(());
            }
            if let Some(server) = self.server.take() {
                let _ = server.await;
            }
            self.client.close().await;
        }
    }

    /// One recorded row, replayed: the service is pointed at the rows the
    /// recording stubbed, the handler is run, and the answer's reads are compared
    /// with the ones the pin made before the body is.
    async fn replay(
        row: &serde_json::Value,
        caps: &GroupMemberDataCaps,
        service: &Service,
    ) -> CapAnswer {
        service.set(row);
        let answer = caps.handle(exchange_for(row)).await;
        assert_eq!(
            service.calls(),
            Service::expected_calls(row),
            "{}: the reads the handler made",
            case(row)
        );
        answer
    }

    fn presence() -> Presence {
        Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 16.0,
        }
    }

    /// A frame over the one-parcel cover with nobody on it. The cap reads no
    /// parcel, so the sender it installs does nothing; the region takes a cover
    /// because the arrival stamps one under the agent.
    async fn bare() -> Arc<TerrainFrame> {
        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(test_parcel_cover(Uuid::nil(), 0)))
                .expect("a region with no heightmap still starts a frame"),
        );
        frame
            .set_parcel_sender(Arc::new(|_: Uuid, _: &[u8]| {}))
            .expect("the sender posts")
            .wait()
            .await
            .expect("the sender installs");
        frame
    }

    /// The acting agent logged in over the cover, the viewer circuit attached and
    /// the arrival complete: the root the guard answers. A logged-in pose alone is
    /// a child here, so the arrival is what makes it one.
    async fn root() -> Arc<TerrainFrame> {
        let frame = bare().await;
        let agent = agent();
        frame
            .post_login(agent, presence(), agent)
            .expect("the login posts")
            .wait()
            .await
            .expect("the login stores");
        attach(&frame, agent).await;
        frame
            .arrive(agent, presence(), [1.0, 0.0, 0.0])
            .expect("the arrival posts")
            .wait()
            .await
            .expect("the arrival completes");
        frame
    }

    /// The same agent made a child, which is `MakeChildAgent` for a stale root on
    /// the same session (`ScenePresence.cs` 1744): `IsChildAgent = true` at 1788
    /// and the actor removed, the two the frame's own handler writes
    /// (`frame.rs` 14218-14228).
    async fn child() -> Arc<TerrainFrame> {
        let frame = root().await;
        frame
            .make_child(agent())
            .expect("the child posts")
            .wait()
            .await
            .expect("the child is made");
        frame
    }

    /// The viewer circuit `UseCircuitCode` opens.
    async fn attach(frame: &TerrainFrame, agent: Uuid) {
        let link = ViewerLink {
            feed: frame.new_feed(),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: agent.to_string(),
                last_name: "Resident".to_owned(),
                title: String::new(),
                visual_params: vec![1, 2, 3],
                texture: vec![4, 5],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(std::sync::atomic::AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame
            .attach(agent, link)
            .expect("the attach posts")
            .wait()
            .await
            .expect("the circuit opens");
    }

    /// The frames the guard's three flags name, built once for the replay: one
    /// with nobody on it, one made a child, and one per pair of crossing words,
    /// each over the same cover with the same agent seated.
    ///
    /// The crossing words go on through [`TerrainFrame::set_in_transit`], the
    /// door the region's own hop posts through and not through a field, so a
    /// frame that answers the guard here is a frame the region would answer the
    /// same way. All four pairs are built and not only the three the recording
    /// asks for, which makes [`Frames::for_row`] total: a regeneration that adds
    /// a pair cannot fall through to a frame carrying another row's words.
    struct Frames {
        none: Arc<TerrainFrame>,
        child: Arc<TerrainFrame>,
        seated: Vec<((bool, bool, Uuid), Arc<TerrainFrame>)>,
    }

    impl Frames {
        async fn build() -> Frames {
            // One frame per distinct presence a root row configures, in the order
            // the rows come: the three words the cap reads off it and nothing
            // else. The oracle's `Harness.AddPresence`
            // (`tools/group-members-oracle/Program.cs` 635) sets exactly these
            // three on a real root `ScenePresence` and on its client's
            // `ActiveGroupId`, so a frame holding the same three is the state the
            // pin measured, and the cap's two reads -- the guard at 2186-2189 and
            // the cache at 2210 -- come off one record as they do there (Q762).
            let mut seated = Vec::new();
            for row in cap_cases() {
                let presence = &row["presence"];
                if presence.is_null() || presence["child"].as_bool().expect("the flag") {
                    continue;
                }
                let words = (
                    presence["in_transit"].as_bool().expect("the flag"),
                    presence["in_local_transit"].as_bool().expect("the flag"),
                    presence_id(row, "active_group"),
                );
                if seated.iter().any(|(held, _)| *held == words) {
                    continue;
                }
                let frame = root().await;
                frame
                    .set_in_transit(agent(), words.0, words.1)
                    .expect("the raise posts");
                frame
                    .set_active_group(agent(), words.2)
                    .expect("the cache posts");
                seated.push((words, frame));
            }
            Frames {
                none: bare().await,
                child: child().await,
                seated,
            }
        }

        /// The frame the row's presence names. A `null` presence is the pin's
        /// harness configuring none, which is the pin's `sp == null`; `deleted`
        /// is folded onto it, because Ferroan holds no deleted-presence state and
        /// a departure removes the presence together with its viewer
        /// (`frame.rs` 188-192). Both fold before the three words below, as the
        /// pin's guard tests them in that order (2185-2189) and breaks before
        /// 2210 reads the cache. The two folded frames carry no cached active
        /// group, which no row can observe: the guard has already answered.
        fn for_row(&self, row: &serde_json::Value) -> Arc<TerrainFrame> {
            let presence = &row["presence"];
            if presence.is_null() || presence["deleted"].as_bool().expect("the flag") {
                return Arc::clone(&self.none);
            }
            if presence["child"].as_bool().expect("the flag") {
                return Arc::clone(&self.child);
            }
            let words = (
                presence["in_transit"].as_bool().expect("the flag"),
                presence["in_local_transit"].as_bool().expect("the flag"),
                presence_id(row, "active_group"),
            );
            self.seated
                .iter()
                .find(|(held, _)| *held == words)
                .map(|(_, frame)| Arc::clone(frame))
                .unwrap_or_else(|| {
                    panic!(
                        "{}: the recording names the presence {words:?} and no frame holds it",
                        case(row)
                    )
                })
        }
    }

    /// The connector a row is answered over. `no-module` is the one row whose
    /// region has no groups module, and a client that never opened is the pin's
    /// `m_GroupsModule is null` (2180-2182): [`GroupsClient::registered`] is false
    /// for a default client, as it is for a region whose configuration disables
    /// the module.
    fn client_for(row: &serde_json::Value, service: &Service) -> GroupsClient {
        if row["module"].as_bool().expect("the flag") {
            service.client.clone()
        } else {
            GroupsClient::default()
        }
    }

    #[test]
    fn the_recording_is_the_size_this_module_documents() {
        let recording = recording();
        assert_eq!(
            recording["tool"],
            serde_json::json!("tools/group-members-oracle")
        );
        assert_eq!(
            recording["revision"].as_str().expect("the revision"),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording is of Pin10, the revision docs/REFERENCES.md pins"
        );
        assert_eq!(cap_cases().len(), 31, "the cap rows");
        assert_eq!(
            recording["packet_cases"]
                .as_array()
                .expect("the packet rows")
                .len(),
            15,
            "the UDP rows, which the (366) bridge's own replay covers"
        );
        // The guard's third leg is witnessed only if the recording holds both
        // halves of it, so a regeneration that drops either row fails here rather
        // than leaving the leg untested and the suite green. The two rows differ
        // in one word and answer differently, which is the whole of the leg.
        for (name, transit, local) in [
            ("in-transit", true, false),
            ("local-transit-is-answered", true, true),
        ] {
            let row = cap_cases()
                .iter()
                .find(|row| case(row) == name)
                .unwrap_or_else(|| panic!("{name} is not in the recording"));
            let presence = &row["presence"];
            assert_eq!(
                presence["in_transit"].as_bool(),
                Some(transit),
                "{name}'s presence does not carry the crossing the leg reads"
            );
            assert_eq!(
                presence["in_local_transit"].as_bool(),
                Some(local),
                "{name}'s presence does not carry the exception the leg reads"
            );
        }
    }

    /// Every recorded cap row, replayed through the real handler over the stub
    /// connector and compared with the bytes the pin wrote: the status, the
    /// content type and the whole body, plus the reads the pin made. None is
    /// skipped, and the fixed count below is the witness that the loop ran.
    #[tokio::test]
    async fn every_recorded_cap_row_answers_the_pinned_bytes() {
        let frames = Frames::build().await;
        let service = Service::start().await;
        let mut replayed = 0;
        for row in cap_cases() {
            let caps =
                GroupMemberDataCaps::new(Some(frames.for_row(row)), client_for(row, &service));
            let answer = replay(row, &caps, &service).await;
            expect_row(&answer, row);
            replayed += 1;
        }
        assert_eq!(replayed, 31, "every row the recording holds");
        assert_eq!(replayed, cap_cases().len());
        service.stop().await;
    }

    /// 2169-2173: a method other than POST is 404 with no body, and it returns
    /// before the loop, so nothing is read — no group id, no roles, no members.
    /// The three recorded rows are the three methods a viewer's group panel does
    /// not use, and all three answer the same.
    #[tokio::test]
    async fn a_method_other_than_post_is_404_and_reads_nothing() {
        let service = Service::start().await;
        let caps = GroupMemberDataCaps::new(Some(root().await), service.client.clone());
        for row in rows_named(METHOD_ROWS) {
            let answer = replay(row, &caps, &service).await;
            expect_row(&answer, row);
            assert!(
                service.calls().is_empty(),
                "{}: the 404 at 2171 returns before the loop",
                case(row)
            );
        }
        service.stop().await;
    }

    /// 2193-2202: the body is LLSD XML that deserializes to a map. A body that is
    /// not LLSD and one that is LLSD and not a map both land in the one catch,
    /// which answers 400 and returns — so a malformed request never reaches the
    /// group id and never gets the empty document a well-formed refusal gets.
    #[tokio::test]
    async fn a_body_that_is_not_an_llsd_map_is_400() {
        let service = Service::start().await;
        let caps = GroupMemberDataCaps::new(Some(root().await), service.client.clone());
        let named = rows_named(PARSE_ROWS);
        assert_eq!(
            named.len(),
            2,
            "the two recorded bodies, both of the first shape"
        );
        let shape = named[0];
        for row in named {
            let answer = replay(row, &caps, &service).await;
            expect_row(&answer, row);
        }
        // The recording holds only the first of the two shapes. `bad-llsd-is-400`
        // is text that is not LLSD at all and `empty-body-is-400` is no text, and
        // both stop at `Deserialize` before the cast to a map ever runs. A body
        // that **is** LLSD and is not a map — a string, which no group panel sends
        // — reaches the cast, and it is the 400 at 2200 that answers it: the pin's
        // one catch at 2193-2202 takes both shapes and Ferroan splits it into the
        // two returns above. Not a recorded row, so this half asserts against the
        // pin's shape and not against bytes, and it is here and not in the fixture
        // because the fixture is the pin's record and the pin was never sent one.
        let mut scalar = exchange_for(shape);
        scalar.body = b"<llsd><string>not a map</string></llsd>".to_vec();
        let answer = caps.handle(scalar).await;
        assert_eq!(answer.status.as_u16(), 400, "the cast's 400 at 2200");
        assert_eq!(answer.content_type, DEFAULT_MIME);
        assert!(answer.body.is_empty(), "the catch writes no document");
        assert!(
            service.calls().is_empty(),
            "the catch returns before the group id at 2204"
        );
        service.stop().await;
    }

    /// 2180-2182: the loop's first statement is the module read, so a region with
    /// no groups module answers the empty document with the zero id the
    /// initializer at 2176 gave, and never reads the body. The second half is the
    /// order: the same request with a body the parse would refuse still answers
    /// 200, because the guard is before the catch.
    #[tokio::test]
    async fn a_region_with_no_groups_module_answers_the_empty_document() {
        let service = Service::start().await;
        let caps = GroupMemberDataCaps::new(Some(bare().await), GroupsClient::default());
        // The same request over a seated root agent, which is where the module
        // read can be told from the presence guard behind it. The recorded row's
        // presence is `null`, so on `caps` above the presence guard at 2184-2189
        // answers first and the two are indistinguishable: both write the one
        // empty document, and neither reads a connector, because an unregistered
        // client reaches no stub for `service.calls()` to record. With the agent
        // seated the module read is the only thing in front of the parse, so a
        // body the parse refuses still answers 200 and only if 2180-2182 ran.
        let seated = GroupMemberDataCaps::new(Some(root().await), GroupsClient::default());
        for row in rows_named(MODULE_ROWS) {
            assert!(!row["module"].as_bool().expect("the flag"), "{}", case(row));
            let answer = replay(row, &caps, &service).await;
            expect_row(&answer, row);
            let mut broken = exchange_for(row);
            broken.body = b"<llsd><".to_vec();
            let answer = seated.handle(broken).await;
            assert_eq!(
                answer.status.as_u16(),
                200,
                "{}: the module read is first, ahead of the parse at 2193",
                case(row)
            );
            assert_eq!(
                answer.body,
                reply_of(row),
                "{}: the empty document",
                case(row)
            );
        }
        service.stop().await;
    }

    /// 2184-2189: the presence guard, in the pin's two tests and Ferroan's one
    /// read. A missing entry is `sp == null || sp.IsDeleted`, and `Seat::child` is
    /// `IsChildAgent` (1001). The third leg, the crossing one, is the test below.
    ///
    /// Both legs are witnessed against a request that would otherwise be answered:
    /// `child-agent` and `no-presence` answer the same bytes as each other, so a
    /// guard that read only the map's membership — or only the child flag — would
    /// still pass every recorded row.
    #[tokio::test]
    async fn the_presence_guard_refuses_a_missing_child_or_deleted_presence() {
        let service = Service::start().await;
        let child = child().await;
        let empty = bare().await;
        for row in rows_named(PRESENCE_ROWS) {
            // `no-presence` carries no presence object at all, which is the pin's
            // `sp == null` and this side's missing map entry.
            let presence = &row["presence"];
            let flagged = !presence.is_null() && presence["child"].as_bool().expect("the flag");
            let caps = GroupMemberDataCaps::new(
                Some(if flagged {
                    Arc::clone(&child)
                } else {
                    Arc::clone(&empty)
                }),
                service.client.clone(),
            );
            let answer = replay(row, &caps, &service).await;
            expect_row(&answer, row);
        }
        let named = rows_named(&["titles-in-members-desc-order", "no-presence"]);
        let full_row = named[0];
        let blank_row = named[1];
        let full = {
            let caps = GroupMemberDataCaps::new(Some(root().await), service.client.clone());
            let answer = replay(full_row, &caps, &service).await;
            expect_row(&answer, full_row);
            answer
        };
        let child_caps = GroupMemberDataCaps::new(Some(Arc::clone(&child)), service.client.clone());
        service.set(blank_row);
        let blanked = child_caps.handle(exchange_for(full_row)).await;
        assert_eq!(blanked.status, full.status, "both are 200");
        assert_ne!(
            blanked.body, full.body,
            "the child leg of the guard changes the answer"
        );
        expect_row(&blanked, blank_row);
        let bare_caps = GroupMemberDataCaps::new(Some(bare().await), service.client.clone());
        service.set(full_row);
        let absent = bare_caps.handle(exchange_for(full_row)).await;
        assert_ne!(
            absent.body, full.body,
            "the map's membership is a leg of the guard"
        );
        expect_row(&absent, blank_row);
        service.stop().await;
    }

    /// 2188-2189: the guard's third leg, in both halves. A root agent the pin
    /// does not mark local is refused before its body is read and before either
    /// connector call, and a local crossing is answered like a seated agent.
    ///
    /// The witness is one request over two frames. `local-transit-is-answered`
    /// is the recording's row for the local half and carries a role and a member,
    /// so the same request answered over a frame whose agent is crossing and not
    /// marked local has to come back as the empty document with zero reads. That
    /// is what separates this leg from the role emptiness at 2215-2217 and the
    /// member emptiness at 2219-2221, which answer the same bytes for a different
    /// reason and only after both reads: a guard that read neither crossing word,
    /// or that read `IsInTransit` alone and dropped the exception, fails here and
    /// nowhere else, because every other recorded row leaves the leg false.
    ///
    /// The refused document is then compared with a recorded one rather than with
    /// an expectation of this module's: `group-id-zero-and-no-active` is the
    /// other row that breaks with the id still at the zero the initializer at
    /// 2176 gave, and the two must be byte for byte alike. Q762.
    #[tokio::test]
    async fn a_crossing_the_pin_does_not_mark_local_reads_no_members() {
        let frames = Frames::build().await;
        let service = Service::start().await;
        let named = rows_named(TRANSIT_ROWS);
        assert_eq!(named.len(), 2, "the leg and its exception");
        let local_row = named[1];
        let transit_row = named[0];
        assert_eq!(case(local_row), "local-transit-is-answered");
        assert_eq!(case(transit_row), "in-transit");

        // Both recorded rows, each over the frame its own presence names.
        for row in [transit_row, local_row] {
            let caps =
                GroupMemberDataCaps::new(Some(frames.for_row(row)), client_for(row, &service));
            let answer = replay(row, &caps, &service).await;
            expect_row(&answer, row);
        }

        // The exception, told from the crossing by one word of the presence and
        // nothing else: the same stub, the same request, two frames.
        service.set(local_row);
        let answered =
            GroupMemberDataCaps::new(Some(frames.for_row(local_row)), service.client.clone())
                .handle(exchange_for(local_row))
                .await;
        expect_row(&answered, local_row);
        assert_eq!(
            service.calls().len(),
            2,
            "a local crossing is answered like a seated agent, the roles and the members"
        );

        service.set(local_row);
        let refused =
            GroupMemberDataCaps::new(Some(frames.for_row(transit_row)), service.client.clone())
                .handle(exchange_for(local_row))
                .await;
        assert_eq!(refused.status, answered.status, "both are 200");
        assert_ne!(
            refused.body, answered.body,
            "one word of the presence changes the whole document"
        );
        assert!(
            service.calls().is_empty(),
            "and neither the roles nor the members are read: 2188-2189 breaks \
             before 2193 parses the body and before 2215 and 2219 ask"
        );

        let blank = rows_named(&["group-id-zero-and-no-active"]);
        expect_row(&refused, blank[0]);
        service.stop().await;
    }

    /// 2204-2213: the group id's three refusals and its one fallback. A key that
    /// is missing or not a uuid leaves the id at the zero the initializer gave; a
    /// zero falls back to the active group, and a zero there breaks. The fallback
    /// row is the one that proves it, and its witness is the read record rather
    /// than the bytes: both reads carry the active group's id and not the zero the
    /// request named, which is what the fallback has to produce. The pin makes no
    /// call for it — `ActiveGroupId` is a cached choice on the client (2210) — and
    /// Ferroan's mirror of that cache is the word the frame stores on the presence
    /// and the circuit posts on every 387 (Q762), so each row is answered over the
    /// frame its own `presence.active_group` configures and not over one frame
    /// shared by all four: the two zero rows carry no cached group and the
    /// fallback row carries the recording's.
    #[tokio::test]
    async fn the_group_id_refusals_and_the_active_group_fallback() {
        let service = Service::start().await;
        let frames = Frames::build().await;
        let named = rows_named(GROUP_ROWS);
        assert_eq!(named.len(), 4, "three refusals and the fallback");
        for row in named {
            let caps = GroupMemberDataCaps::new(Some(frames.for_row(row)), service.client.clone());
            let answer = replay(row, &caps, &service).await;
            expect_row(&answer, row);
        }
        service.stop().await;
    }

    /// 2208-2213 with the two values that separate them (Q762). The pin's
    /// fallback reads `sp.ControllingClient.ActiveGroupId`, the session's own
    /// cache, and makes no service call for it; Ferroan's mirror of that cache is
    /// the word the frame stores on the presence and the circuit posts on every
    /// 387. [`Service::set`] answers the store with the row's own cached group
    /// whenever the row carries the recording's, which is every row this fallback
    /// can reach, so the two values agree there and a handler reading either
    /// answers the same bytes. This points the store at the recording's agent
    /// instead — a uuid nothing else in the module reads as a group — and then
    /// shows the divergence is real by reading the store directly.
    #[tokio::test]
    async fn the_zero_id_fallback_reads_the_session_cache_and_not_the_store() {
        let service = Service::start().await;
        let row = &rows_named(&["group-id-zero-and-active"])[0];
        let session = presence_id(row, "active_group");
        let store = agent();
        assert_ne!(session, store, "the two values this test separates");
        assert_eq!(
            session,
            id("active_group"),
            "and the row caches the recording's active group, which is the one \
             `Service::set` would answer the store with"
        );
        service.set(row);
        service.set_store_active(store);

        let frames = Frames::build().await;
        let caps = GroupMemberDataCaps::new(Some(frames.for_row(row)), service.client.clone());
        let answer = caps.handle(exchange_for(row)).await;
        // The session's group, read twice: the document is the one the recording
        // holds for it, and the two reads carry its id and not the store's.
        expect_row(&answer, row);
        assert_eq!(
            service.calls(),
            Service::expected_calls(row),
            "the reads carry the session's group"
        );
        assert!(
            !service.read_names().contains(&"GetAgentActiveMembership"),
            "and 2210 makes no service call for the fallback at all, so the \
             store's answer is never reached"
        );

        // The store really does answer a different group than the session caches,
        // so the two assertions above separate two values and not one read twice.
        let stored = service
            .client
            .active_membership(store)
            .await
            .expect("the store answers")
            .expect("and holds a membership for the group it was pointed at");
        assert_eq!(stored.group_id, store, "the store's own answer");
        assert_ne!(stored.group_id, session, "which is not the session's");
        service.stop().await;
    }

    /// 2215-2221: the two list reads, each stopping at the first empty one. The
    /// bytes alone cannot separate the two legs — both break to the same empty
    /// document under the same group id — so the read record is the witness that
    /// the member read did not run, and [`replay`] compares it on every row.
    #[tokio::test]
    async fn the_two_list_reads_stop_at_the_first_empty_one() {
        let service = Service::start().await;
        let caps = GroupMemberDataCaps::new(Some(root().await), service.client.clone());
        for row in rows_named(LIST_ROWS) {
            let answer = replay(row, &caps, &service).await;
            expect_row(&answer, row);
            let expected: Vec<String> = row["calls"]
                .as_array()
                .expect("the calls are a list")
                .iter()
                .map(|call| {
                    call.as_str()
                        .expect("a call is text")
                        .split(':')
                        .next()
                        .expect("a call carries a name")
                        .to_owned()
                })
                .collect();
            assert_eq!(service.read_names(), expected, "{}: the reads", case(row));
        }
        service.stop().await;
    }

    /// The one answer the pin has no state for. An unwired region has no presence
    /// to guard and no scene to read, and answering the empty document would hide
    /// it behind a plausible list, so it answers 501 — the reason
    /// `estate_change_info.rs` 189-195 gives for the same shape. No recorded row
    /// names it, because the pin cannot be in that state.
    ///
    /// The connector is the stub's and not a default one, because the module read
    /// at 2180-2182 is the loop's first statement and a client that never opened
    /// answers the empty document before the frame is ever consulted. The frame
    /// guard sits where the pin's presence guard sits, and the 501 is reached only
    /// once a module is up.
    #[tokio::test]
    async fn an_unwired_region_answers_501() {
        let service = Service::start().await;
        let caps = GroupMemberDataCaps::new(None, service.client.clone());
        let named = rows_named(&["titles-in-members-desc-order"]);
        let answer = caps.handle(exchange_for(named[0])).await;
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::NOT_IMPLEMENTED);
        assert_eq!(answer.content_type, DEFAULT_MIME);
        assert!(answer.body.is_empty(), "a refusal carries no document");
        assert!(answer.content_range.is_none());
        // And the order: a body the parse would refuse still answers 501, because
        // the frame guard is before the catch at 2193-2202.
        let mut broken = exchange_for(named[0]);
        broken.body = b"<llsd><".to_vec();
        let answer = caps.handle(broken).await;
        assert_eq!(answer.status, StatusCode::NOT_IMPLEMENTED);
        service.stop().await;
    }

    /// A group-service read that fails is a server fault and answers 500, under
    /// [`SimpleStreamHandler`]'s catch at 98-101. The stub answers a role row that
    /// is not a dictionary, which is the cast the pin's connector makes at 417 and
    /// which `parse_roles` refuses.
    #[tokio::test]
    async fn a_group_read_that_fails_answers_500() {
        let service = Service::start().await;
        let caps = GroupMemberDataCaps::new(Some(root().await), service.client.clone());
        let named = rows_named(&["titles-in-members-desc-order"]);
        service.set(named[0]);
        service.refuse(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">\
             <r-0>text</r-0></RESULT></ServerResponse>",
        );
        let answer = caps.handle(exchange_for(named[0])).await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(answer.content_type, DEFAULT_MIME);
        assert!(answer.body.is_empty());
        assert_eq!(
            service.read_names(),
            ["GroupRoleDataRequest"],
            "the handler stopped at the read that failed"
        );
        service.stop().await;
    }
}
