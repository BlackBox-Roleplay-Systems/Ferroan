// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `UserProfileModule.RequestAvatarProperties` (1629-1748) and its worker
//! `ProcessRequest` (112-220): the (169) `AvatarPropertiesRequest` for an avatar
//! this region does not hold as a bot, answered with the resident's page.
//!
//! Q885 (row P5.47d) built the NPC arm and left the rest to a later row, so
//! `scene_call.rs` 930 answers three fields off a presence and `Missing` for
//! every other id. This file is the rest: the null id, the fixed system person,
//! the profile cache with its expiry and its waiting clients, the fetch off the
//! frame thread, and the three packets `ProcessRequest` raises in the pin's order
//! — `AvatarPropertiesReply` (171), `AvatarInterestsReply` (172) and
//! `AvatarGroupsReply` (173) at 181-187, 193-199, 205-211 and 1672-1680.
//!
//! # Why the fetch is a `SceneAnswer::wait` future and not a worker
//!
//! The pin pushes an `AsyncPropsRequest` onto a `ConcurrentStack` and raises one
//! `Util.FireAndForget` per region (`RequestAvatarProperties` 1700-1747,
//! `ProcessLocalRequests` 82-98 and `ProcessHGRequests` 100-110), because its
//! handler runs on the client's thread and a service call there would stall the
//! viewer. Ferroan's handler runs on the circuit's own spawned task
//! (`circuit_avatar_properties.rs` 137-162), which the serve loop never waits on,
//! so `SceneAnswer::wait` already is the off-frame-thread worker: no queue, no
//! second thread and no `FireAndForget`. What the pin's queue gives that a future
//! does not is *coalescing* — N viewers asking about one avatar produce one
//! service call, because the first pushes and the rest find the entry waiting —
//! and this file keeps that through the waiting list (`ProfileCache::add_waiting`),
//! which is the same mechanism the pin uses at 1685-1697. What it does not keep is
//! the single outstanding call: the pin's `Monitor.TryEnter` and running flag make
//! one worker per region, and here each admitted ask drives its own future.
//! `MAX_PROFILE_FETCHES` bounds that and
//! [region.avatar-profile-fetches](../../../docs/limits/region.avatar-profile-fetches.md)
//! records the divergence from the pin's one.
//!
//! # What is not carried
//!
//! Four things, each recorded in [docs/found/Q921.md](../../../docs/found/Q921.md):
//!
//! * `GetProfileData`'s OpenProfile second chance (1805-1824) and its
//!   `cacheForeignImage` pair (1835-1839). Ferroan holds no `OpenProfileClient` and
//!   no `Scene.AssetService` on this path.
//! * `GetUserAccountData`'s foreign leg (1870-1902), which reads the home grid's
//!   user-agent service for `user_flags` and `user_created`. Ferroan holds no
//!   `UserAgentServiceConnector`, so a foreign target's account cells stay at the
//!   124-126 defaults and its title is the literal 1901 writes.
//! * `ProcessHGRequests` (100-110) as a queue of its own. A foreign target's fetch
//!   runs here on the same future as a local one, which the manager allowed.
//! * `IsFriendOnline`'s middle leg (1973-1975), the friends module. Nothing on
//!   main implements `IFriendsModule`, so that leg answers false as the pin's does
//!   when `RequestModuleInterface<IFriendsModule>()` returns null, and Q950
//!   connects it when friendships land.
//!
//! One bug at the pin is **reproduced**, not fixed: 1668 assigns
//! `cflags = (uint)ProfileFlags.Online` where 1670 and 175-177 mask, so a cache
//! hit for an avatar the asker can see online sends the online bit and nothing
//! else, dropping the cached `UserFlags & 0xff`. The entry is
//! [TB467](../../../docs/tranquillity-bugs/tb467-a-cached-page-replaces-the-flags-and-not-the-bit.md).
//!
//! One divergence is **deliberate**, and this header is its record rather than
//! the note's, because it is this module's own choice and not a feature the pin
//! has. A foreign target's account answers three wrong cells — flags `0`, no
//! birth text and `HG Visitor` — because answering `None` instead would take 128
//! to 141-142's `ok = false` and 146's skip, and every cell of a foreign page
//! would be the 150 text.
//!
//! A group-membership read that fails is no longer one. It answers `None` and the
//! request dies where the pin's does, in 216's `catch`, so no page goes out and no
//! entry is settled; it used to answer the page **without its (173)**. The region
//! that configures a profile service and no account service was never a
//! divergence at all — 1866-1867's null dereference lands in the same `try` — and
//! is **reproduced**, which [the crate README](../README.md) records.

use super::profile_bridge::{MR_OPEN_SIM, locked};
use super::profile_writes::{Endpoint, Services as Writes};
use super::*;
use ferroan_client::{
    SceneAvatarInterestsUpdate, SceneAvatarProfile, SceneAvatarPropertiesUpdate,
    SceneGroupMembership, SceneResult,
};
use ferroan_region::profiles::{SettledProfile, random_json_id};
use ferroan_services::profiles::UserProfileProperties;
use std::time::Instant;

/// Resident profile fetches one region may have in flight, the bound
/// [region.avatar-profile-fetches](../../../docs/limits/region.avatar-profile-fetches.md)
/// states and the region's half of the pin's single worker.
///
/// The count is taken before the asker's id joins a waiting list, which is the
/// order the pin's own has: 1685-1697 adds the id and 1700-1747 pushes the
/// request, and a push that cannot be raised leaves the id waiting on a worker
/// that was never told to run. Eight is two circuits' worth of
/// `client.avatar-properties`, the four a circuit bounds its own (169)s at, which
/// is the most one arrival burst asks for at once.
pub(super) const MAX_PROFILE_FETCHES: usize = 8;

/// `ProfileFlags.Online`, the bit 174-177 sets on the fetch path and 1667-1670
/// recomputes on a cache hit. `ProfileFlags` is not in the pinned tree — it comes
/// from `OpenMetaverse.dll` in the `UtopiaSkye.OpenMetaverse` 1.2.9 package the
/// handlers bind to — and its underlying type is `UInt32`, so the bit is `0x10`.
/// The pin's own literals at 1641 and 1651 are the same `0x10`.
const PROFILE_FLAG_ONLINE: u32 = 0x10;

/// `Constants.m_MrOpenSimBorn` (`Constants.cs` 86) — `2007-01-01 00:00:00 UTC` —
/// in the milliseconds `ferroan_scene::npc::born_text` takes, which renders it
/// `1/1/2007 12:00:00 AM` under the culture the recording was taken under.
const MR_OPEN_SIM_BORN_MS: i64 = 1_167_609_600_000;

/// 150's text, written when neither the account read nor the profile service
/// answered.
const PROFILE_NOT_AVAILABLE: &str =
    "Profile not available at this time. User may still be unknown to this grid";

/// 1901's title, which the pin's foreign leg writes into the account it builds
/// when the home grid's user-agent service answered something.
const HG_VISITOR: &str = "HG Visitor";

/// The (169) handler's five handles, built once per region in `dispatch_circuits`
/// the way [`profile_writes::Services`] is and cloned into every call.
///
/// [`Writes`] carries the four the pin's module reaches through `m_rpc`,
/// `m_userManagementModule` and `Scene`: the connector, the account service's URI
/// and the scope, the frame, and the arrival book 1922 reads a foreign sender's
/// URI from. The four beside them are the ones this row's own legs need and the
/// writes do not: the groups connector 156-157 reads, the caps registry the (173)
/// for a waiting viewer goes through, the presence connector 1979 asks, and the
/// fetch counter.
#[derive(Clone)]
pub(super) struct Services {
    writes: Writes,
    frame: Arc<TerrainFrame>,
    groups: GroupsClient,
    caps: CapsRegistry,
    presence: PresenceClient,
    fetches: Arc<AtomicUsize>,
}

impl Services {
    pub(super) fn new(
        writes: Writes,
        frame: Arc<TerrainFrame>,
        groups: GroupsClient,
        caps: CapsRegistry,
        presence: PresenceClient,
    ) -> Self {
        Self {
            writes,
            frame,
            groups,
            caps,
            presence,
            fetches: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// The connector the fetch posts through, as [`Writes::profiles`] is for the
    /// writes.
    pub(super) fn profiles(&self) -> &ferroan_region::profiles::ProfilesClient {
        self.writes.profiles()
    }

    /// 1918-1934's answer for one avatar, on [`Writes::endpoint`]'s reading.
    pub(super) async fn endpoint(&self, agent: Uuid) -> Endpoint {
        self.writes.endpoint(agent).await
    }

    /// `[UserAccountService] UserAccountServerURI` and `RegionInfo.ScopeID`, the
    /// pair 1867's `GetUserAccount(Scene.RegionInfo.ScopeID, userID)` reads the
    /// asked-about avatar's account with.
    pub(super) fn account(&self) -> (&str, Uuid) {
        self.writes.account()
    }
}

/// `RequestAvatarProperties` (1629-1748) for one avatar, on the asker's circuit.
///
/// `agent` is the asker and `target` the packet's `AgentData.AvatarID`, which
/// `HandleAvatarPropertiesRequest` (`LLClientView.cs` 9060-9064) reads and nothing
/// else: the two are different ids for every page but the asker's own.
pub(super) fn avatar_properties_request(
    services: Services,
    agent: Uuid,
    target: Uuid,
) -> SceneAnswer {
    // 1631-1636: the null id. The pin logs and returns, so the viewer hears
    // nothing; `Missing` is what `npc_avatar_answer` maps to no packet
    // (`circuit_avatar_properties.rs` 190-192), which is the same silence.
    if target.is_nil() {
        tracing::debug!(
            "ferroan-region: a viewer asked for the profile of the null id, which \
             the pin also answers with nothing"
        );
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    // 1638-1646: `Constants.m_MrOpenSimID`, the fixed system person. Eleven
    // literals and no service call, so the answer is ready here and not on the
    // future below.
    if target == MR_OPEN_SIM {
        return SceneAnswer::Ready(Ok(SceneReply::AvatarProfile(Box::new(system_person(
            target,
        )))));
    }
    SceneAnswer::wait(resident(services, agent, target))
}

/// 1647 onward: everything that needs the frame, the cache or a service.
async fn resident(services: Services, agent: Uuid, target: Uuid) -> SceneResult {
    // 1647-1655: a root NPC this region holds. The pin asks `FindPresence` before
    // the cache and this asks it before the cache too, so the two orders agree;
    // the cost is one post to the frame thread per (169) a cache miss and a cache
    // hit alike, which is what `FindPresence` costs the pin.
    if let Some(profile) = npc_presence(&services.frame, target).await {
        return Ok(super::scene_call::npc_profile_reply(target, Some(profile)));
    }

    let cache = services.profiles().cache();
    let now = Instant::now();

    // 1660-1682: a cache hit whose properties were answered. The online bit is
    // recomputed here and 1668's assignment is reproduced: a friend of the asker
    // online sends `0x10` alone and drops the cached account flags.
    let cached = locked(&cache, |cache| cache.get(target, now));
    if let Some(entry) = cached
        && let Some(props) = entry.props
    {
        let online = is_friend_online(&services, agent, target).await;
        let flags = if online {
            PROFILE_FLAG_ONLINE
        } else {
            entry.flags & !PROFILE_FLAG_ONLINE
        };
        let profile = SceneAvatarProfile {
            agent: target,
            about: props.about_text,
            born: entry.born.unwrap_or_default(),
            membership_type: entry.membership_type.unwrap_or_default(),
            first_life_text: props.first_life_text,
            flags,
            first_life_image: props.first_life_image_id,
            image: props.image_id,
            profile_url: props.web_url,
            partner_id: props.partner_id,
            want_to_mask: props.want_to_mask as u32,
            want_to_text: props.want_to_text,
            skills_mask: props.skills_mask as u32,
            skills_text: props.skills_text,
            language: props.language,
            groups: entry.avatar_groups,
        };
        return Ok(SceneReply::AvatarProfile(Box::new(profile)));
    }

    // The fetch bound, taken before the asker's id joins a waiting list so that a
    // refused (169) leaves no id behind on an entry no worker will drain.
    let taken = services.fetches.fetch_add(1, Ordering::AcqRel);
    if taken >= MAX_PROFILE_FETCHES {
        services.fetches.fetch_sub(1, Ordering::AcqRel);
        ferroan_diag::refuse(
            ferroan_diag::REGION_AVATAR_PROFILE_FETCHES,
            ferroan_diag::Kind::Hard,
            MAX_PROFILE_FETCHES as u64,
            u64::try_from(taken + 1).unwrap_or(u64::MAX),
            "avatar-properties",
        );
        return Ok(SceneReply::Missing);
    }

    // 1685-1697: the entry the fetch will settle, and the generation this
    // admission was handed. `None` is 1687-1688's "this viewer is already waiting"
    // and the ninth viewer's cap refusal, and both answer nothing: the pin returns
    // at 1688 and the packets the first ask raised are the only ones this
    // avatar's page ever gets.
    let admitted = locked(&cache, |cache| cache.add_waiting(agent, target, now));
    let Some(generation) = admitted else {
        services.fetches.fetch_sub(1, Ordering::AcqRel);
        return Ok(SceneReply::Missing);
    };

    let fetched = fetch(&services, target).await;
    services.fetches.fetch_sub(1, Ordering::AcqRel);
    // The pin's 216: nothing was written over the entry and nothing is sent, so
    // the asker stays in the waiting list 1689 put it in and its next ask finds
    // its own id there at 1687 and returns at 1688 — the same five minutes of
    // silence, and the same expiry at 171 is what ends it at the pin.
    let Some(settled) = fetched else {
        return Ok(SceneReply::Missing);
    };

    // 160-172: the answer written over the entry the waiting list belongs to,
    // its expiry reset by 171's `AddOrUpdate`, and the list taken out for 201's
    // loop. 168-169's `clients` is null when the key holds nothing by now — it
    // expired in the time the fetch took, or the cache refused the entry the id
    // went into — and 179-188 then answers the asker alone, which is what an
    // empty list here does too.
    //
    // `generation` is the admission this fetch was handed above, and `None` back
    // is 160-172's lock block refusing an answer admitted before the one that
    // last settled the entry: the pin's `m_asyncLocalRequestsLock`
    // (`UserProfileModule.cs` 82-94) makes that impossible by holding the lock
    // across each complete drain, and here it is the only thing that keeps a
    // read started before an edit from replacing the page the edit refreshed. The
    // asker is still answered below from `settled` and not from the entry, so a
    // refusal costs the cache write and the fan-out and nothing else.
    let waiting = locked(&cache, |cache| {
        cache.settle_props(
            target,
            SettledProfile {
                props: Some(settled.props.clone()),
                born: Some(settled.born.clone()),
                membership_type: Some(settled.membership_type.clone()),
                flags: settled.flags,
                avatar_groups: settled.avatar_groups.clone(),
            },
            generation,
            Instant::now(),
        )
    });

    // 174-177: the online bit, on the local `flags` and after the cache write, so
    // the entry keeps the account's own bits.
    let online = is_friend_online(&services, agent, target).await;
    let flags = if online {
        settled.flags | PROFILE_FLAG_ONLINE
    } else {
        settled.flags & !PROFILE_FLAG_ONLINE
    };
    let profile = SceneAvatarProfile {
        agent: target,
        about: settled.props.about_text,
        born: settled.born,
        membership_type: settled.membership_type,
        first_life_text: settled.props.first_life_text,
        flags,
        first_life_image: settled.props.first_life_image_id,
        image: settled.props.image_id,
        profile_url: settled.props.web_url,
        partner_id: settled.props.partner_id,
        want_to_mask: settled.props.want_to_mask as u32,
        want_to_text: settled.props.want_to_text,
        skills_mask: settled.props.skills_mask as u32,
        skills_text: settled.props.skills_text,
        language: settled.props.language,
        groups: settled.avatar_groups,
    };

    // 189-213: the waiting viewers. The asker is in the list 1689 and 1695 put it
    // in, and 191's `!clients.Contains(client)` therefore never fires for it, so
    // the loop at 201 is what serves it at the pin; here the asker is answered
    // through the reply below and excluded from the loop, which sends the same
    // three packets once either way.
    for viewer in waiting.iter().flatten() {
        if *viewer == agent {
            continue;
        }
        notify_waiting(&services, *viewer, target, &profile);
    }

    Ok(SceneReply::AvatarProfile(Box::new(profile)))
}

/// `UserProfileModule.AvatarPropertiesUpdate` (1759-1786): the (174)
/// `AvatarPropertiesUpdate` — the write, the cache flush, and the (169) the module
/// then re-enters on the same client at 1785.
///
/// The refresh is the reason this returns the (169)'s own `SceneAnswer` and not
/// a `SceneReply::Missing`: 1785 calls `RequestAvatarProperties(remoteClient,
/// remoteClient.AgentId)`, which is 1629 with the asker as both arguments, so the
/// viewer's page comes back to it through the same three packets the (169) raises
/// and through the circuit's one door for them. `ferroan_client::SceneCall`
/// carries the answer back on the profile queue the write rode
/// (`circuit_profiles::answer_profile`), and `circuit.rs`'s serve loop frames it
/// with `send_avatar_profile` — the same
/// `client.avatar-properties-outbound` reservation every other (171)/(172) pair on
/// this route takes.
///
/// The pin's 1761 discards `GetUserProfileServerURI`'s bool and reads only the
/// `out`, so what decides here is 1762-1763's blank test and not locality: a
/// foreign sender whose `ProfileServerURI` 1922-1924 resolved to the empty string
/// returns with no alert and no call, and a local one posts to the region's own
/// configured URI. [`Endpoint::Blank`] is that empty string.
pub(super) fn avatar_properties_update(
    services: Services,
    agent: Uuid,
    update: SceneAvatarPropertiesUpdate,
) -> SceneAnswer {
    // The dispatch gate, ahead of 1761: the pin subscribes `OnUpdateAvatarProperties`
    // at 429 inside `OnNewClient`, which `RegionLoaded` (363-380) reaches only past
    // both `Enabled` tests, so a region with no `[UserProfiles]` section or with no
    // user-management module has no handler and `HandlerAvatarPropertiesUpdate`'s
    // 9088-9089 null test returns before the packet is read. The gate is
    // `subscribed()` and not `registered()` for the reason `circuit_dispatch.rs`'s
    // (169) arm gives: 428 and 429 are two subscriptions in one method, so the two
    // packets are never in different states, and Q861's four writes still gate on
    // `registered()` inside `profile_writes.rs` and are left as main has them.
    if !services.profiles().subscribed() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        // 1761-1763: the endpoint is this method's first read and the blank test is
        // its second, ahead of 1765's web-URL cut and of the write itself.
        let endpoint = match services.endpoint(agent).await {
            Endpoint::Local => None,
            Endpoint::Foreign(uri) => Some(uri),
            Endpoint::Blank => return Ok(SceneReply::Missing),
        };

        // 9093-9103's eight cells, which is the whole of the model: `UserId` is the
        // circuit's own agent and the other seven are the packet's. The six the
        // handler does not copy — `partner_id`, `want_to_mask`, `want_to_text`,
        // `skills_mask`, `skills_text` and `language` — go out at
        // [`UserProfileProperties::new`]'s defaults, as they do at the pin, where
        // the object is `new()`-ed with a member initializer and the rest are the
        // field defaults. The service's answer is discarded (1768 tests the bool
        // and never reads `Prop` back), so `request_members_to`'s `Ok` record is
        // dropped here as `profile_writes::avatar_notes_update` drops its own.
        let mut props = UserProfileProperties::new();
        props.user_id = agent;
        props.image_id = update.image_id;
        props.first_life_image_id = update.first_life_image_id;
        props.about_text = update.about_text;
        props.first_life_text = update.first_life_text;
        props.publish_profile = update.publish_profile;
        props.publish_mature = update.publish_mature;
        props.web_url = update.web_url;

        // 1765-1766: the same cut 152-153 runs on the fetch path, and for the same
        // reason — a region that will not carry profile web URLs does not send one.
        if !services.profiles().allow_web_urls() {
            props.web_url = String::new();
        }

        // 1768-1773: the write, and the one alert on this route. `false` is the
        // pin's transport failing — an unreachable service, a non-2xx, a `_Result`
        // that is not a map — which `ProfilesClient`
        // answers as its three `ProfileError` variants; all three raise the same
        // non-modal alert and none of them reaches the flush below, so a viewer
        // whose write failed keeps its stale page for the rest of 171's 300 seconds.
        let wrote = services
            .profiles()
            .request_members_to(
                endpoint.as_deref(),
                "avatar_properties_update",
                &props,
                &random_json_id(),
            )
            .await;
        if wrote.is_err() {
            return Ok(SceneReply::Alert {
                message: "Error updating properties".to_owned(),
                modal: false,
            });
        }

        // 1775-1783: the flush. `props = null` is what makes 1662's `uce.props is
        // not null` false and 1683's `else` the next ask's path, and
        // `ClientsWaitingProps = null` is what makes 1685's null test create a
        // fresh set rather than find this viewer already in it at 1687-1688. There
        // is **no `AddOrUpdate`** here, so the entry keeps the expiry 171 gave it
        // and a page written a second ago still expires a little under five minutes
        // from when it was first read — which is why `clear_props`
        // resets nothing and its own doc says so.
        locked(&services.profiles().cache(), |cache| {
            cache.clear_props(agent, Instant::now())
        });

        // 1785: the refresh, on the asker's own id. `services` moves into it and
        // this is its last use, so the (169) it re-enters runs the whole of
        // `resident` again — a cache miss now, since the flush above took `props`,
        // and a fresh fetch through the same bound.
        avatar_properties_request(services, agent, agent)
            .reply()
            .await
    })
}

/// `UserProfileModule.AvatarInterestsUpdate` (1595-1627): the (175)
/// `AvatarInterestsUpdate` — the write, the cache flush, and the (169) the module
/// then re-enters on the same client at 1626.
///
/// Q927 (row P5.108, parts 2 and 3 of Q861). This is the second of the two writes
/// that end in [`avatar_properties_request`], and the reason it is a sibling of
/// the (174) above and not of `profile_writes.rs`'s four is the same one
/// `profile_writes.rs`'s header gives for the split: both need 1629's reader with
/// its `ClientsWaitingProps` fan-out, and this module is where that reader lives.
/// The two handlers differ in three places and nowhere else — 1601-1609's model
/// carries six of the fourteen cells and not the (174)'s eight, 1611's method name
/// is `avatar_interests_update`, and 1613's alert is this row's own text.
///
/// There is **no web-URL cut** here, and that is the pin's and not an omission:
/// 1765-1766 blanks `newProfile.WebUrl` because the (174) carries one, and
/// 1601-1609's initializer sets no `WebUrl`, so the member the serializer would
/// write is already at its default and 1766's equivalent has nothing to blank.
/// The model is therefore built the way 1601-1609 builds it — `new()` with a
/// member initializer for the six — and the eight cells the handler does not copy
/// go out at their defaults, dropped by the serializer exactly as they are at the
/// pin, where `SerializeMembers` writes no default member — the two
/// `fixtures/profiles/members.json` rows labelled `UserProfileProperties` and
/// `UserProfileProperties defaults` are the pin's own record of that rule for this
/// class, the second of them `{}`.
///
/// The refresh at 1626 is `RequestAvatarProperties(remoteClient,
/// remoteClient.AgentId)`, so this returns the (169)'s own `SceneAnswer` for the
/// reason the (174) above gives — and it is a **miss** and not the cache hit at
/// 1665: the flush above nulled `props` at 1622, so 1662's test is false, 1683's
/// `else` admits the asker to a fresh waiting set at 1689 and 1700 pushes a second
/// fetch. The page the viewer reads back is therefore the service's answer to the
/// edit and not the page the cache held before it, which is what makes the flush
/// observable at all.
///
/// 1597 discards `GetUserProfileServerURI`'s bool and reads only the `out`, as
/// 1761 does, so what decides here is 1598-1599's blank test and not locality: a
/// foreign sender whose `ProfileServerURI` 1922-1924 resolved to the empty string
/// returns with no alert and no call, and a local one posts to the region's own
/// configured URI. [`Endpoint::Blank`] is that empty string.
pub(super) fn avatar_interests_update(
    services: Services,
    agent: Uuid,
    update: SceneAvatarInterestsUpdate,
) -> SceneAnswer {
    // The dispatch gate, ahead of 1597: `OnNewClient` subscribes
    // `OnAvatarInterestUpdate` at 430 in the same method as 428's
    // `RequestAvatarProperties` and 429's `OnUpdateAvatarProperties`, and
    // `RegionLoaded` (363-380) reaches all three only past both `Enabled` tests,
    // so a region with no `[UserProfiles]` section or with no user-management
    // module has no handler and the viewer hears nothing. The gate is
    // `subscribed()` and not `registered()` for the reason the (174) arm gives:
    // 428, 429 and 430 are three subscriptions in one method, so the three
    // packets are never in different states.
    if !services.profiles().subscribed() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        // 1597-1599: the endpoint is this method's first read and the blank test is
        // its second, ahead of the model at 1601 and of the write itself.
        let endpoint = match services.endpoint(agent).await {
            Endpoint::Local => None,
            Endpoint::Foreign(uri) => Some(uri),
            Endpoint::Blank => return Ok(SceneReply::Missing),
        };

        // 1601-1609: the six cells. `(int)wantmask` and `(int)skillsmask` are the
        // pin's unchecked `uint` to `int` conversions, which `as` here is the same
        // wrap of; `Language` takes 1595's `languages` argument, which
        // `HandleAvatarInterestsUpdate` (12424) filled from the packet's
        // `LanguagesText`. The service's answer is discarded — 1611 tests the bool
        // and never reads `Param` back — so `request_members_to`'s `Ok` record is
        // dropped here as the (174) drops its own.
        let mut props = UserProfileProperties::new();
        props.user_id = agent;
        props.want_to_mask = update.want_to_mask as i32;
        props.want_to_text = update.want_to_text.clone();
        props.skills_mask = update.skills_mask as i32;
        props.skills_text = update.skills_text.clone();
        props.language = update.language;

        // 1611-1615: the write, and the one alert on this route. `false` is the
        // pin's transport failing, which `ProfilesClient` answers as its three
        // `ProfileError` variants; all three raise the same non-modal alert and
        // none of them reaches the flush below, so a viewer whose write failed
        // keeps its stale page for the rest of 171's 300 seconds.
        let wrote = services
            .profiles()
            .request_members_to(
                endpoint.as_deref(),
                "avatar_interests_update",
                &props,
                &random_json_id(),
            )
            .await;
        if wrote.is_err() {
            return Ok(SceneReply::Alert {
                message: "Error updating interests".to_owned(),
                modal: false,
            });
        }

        // 1618-1625: the flush, and the same two assignments 1780-1781 makes —
        // `props = null` is what makes 1662's `uce.props is not null` false and
        // 1683's `else` the next ask's path, and `ClientsWaitingProps = null` is
        // what makes 1685's null test create a fresh set rather than find this
        // viewer already in it at 1687-1688. As there, **no `AddOrUpdate`** runs,
        // so the entry keeps the expiry 171 gave it.
        locked(&services.profiles().cache(), |cache| {
            cache.clear_props(agent, Instant::now())
        });

        // 1626: the refresh, on the asker's own id.
        avatar_properties_request(services, agent, agent)
            .reply()
            .await
    })
}

/// The five cells one fetch reads: 124-126's defaults and 128-140's four.
struct Fetched {
    /// 146-147's `ok` after `GetProfileData`, which is 128's account result and
    /// then the service's.
    props: UserProfileProperties,
    /// 165's `uce.born`, `""` when `Created` is zero (137-139) or the account read
    /// answered nothing (141-142).
    born: String,
    /// 166's `uce.membershipType`, the one byte 124 seeded and 133 wrote, or the
    /// account's title through the uncapped one-argument overload at 135.
    membership_type: Vec<u8>,
    /// 167's `uce.flags`, `acc.UserFlags & 0xff` (130) and `0` when the read
    /// answered nothing. The online bit is not in it: 174-177 lands after 171.
    flags: u32,
    /// 169's `uce.avatarGroups`, and null on the wire's terms whenever 156's
    /// `ok && m_groupsModule is not null` did not hold. A read that **failed** does
    /// not reach here: 157's throw is 216's `catch`, and [`fetch`] answers `None`
    /// so that neither 160-172's cache write nor 174-213's sends run.
    avatar_groups: Option<Vec<SceneGroupMembership>>,
}

/// 121-157 in order: the endpoint, the account, the profile service, the groups.
///
/// `None` is the pin's 114's `try` and 216's `catch`: the read threw, the log
/// carries it and no packet goes out. Two things here throw at the pin and both
/// are written down rather than thrown. The null `Scene.UserAccountService` at
/// 1866, handled below; and 157's membership read, whose
/// `WebUtil.EnsureSuccessStatusCode` throw (`WebUtil.cs` 1278-1291) the remote
/// groups connector answers as an `Err` (`groups.rs` 1474-1478).
async fn fetch(services: &Services, target: Uuid) -> Option<Fetched> {
    // 121-122: `GetUserProfileServerURI(req.agent, out serverURI)` and the
    // `Length > 0` test. A blank URI is 1924's blank for a foreign sender the
    // arrival book had no URI for — the connector is registered, because the
    // `subscribed()` gate in `circuit_dispatch.rs` refused the other — so 128's
    // `ok &&` short-circuits and 149-150's text is the whole answer.
    let resolved = services.endpoint(target).await;
    let mut ok = !matches!(resolved, Endpoint::Blank);
    let endpoint = match &resolved {
        Endpoint::Local => None,
        Endpoint::Foreign(uri) => Some(uri.as_str()),
        Endpoint::Blank => None,
    };
    let foreign = matches!(resolved, Endpoint::Foreign(_));

    // 1866-1867's null `Scene.UserAccountService`. An empty
    // `[UserAccountService] UserAccountServerURI` is what makes
    // [`Writes::endpoint`] answer [`Endpoint::Local`] for every agent
    // (282-284), so a local target here is a region with a
    // `[UserProfiles] ProfileServiceURL` and no account service, and the pin
    // dereferences a service it never loaded. 114's `try` catches the
    // `NullReferenceException` and 216-219 logs it, so 160-171 never runs,
    // `ClientsWaitingProps` keeps the asker and 1687-1688 answers their next ask
    // with nothing until 171's 300 seconds — which never ran — leave the entry.
    //
    // The divergence is that Ferroan's 122 `ok` is a URI length and not a
    // dereference, so the throw has to be written down rather than thrown. It is
    // reproduced rather than repaired: [the crate README](../README.md) records
    // it, and `a_169_with_no_account_service_answers_nothing_which_is_the_pin_s_throw`
    // in `main.rs` is its witness.
    let (account_uri, scope) = services.account();
    if ok && account_uri.is_empty() {
        tracing::warn!(
            "ferroan-region: a viewer asked for the profile of {target} and the region has a \
             profile service and no account service, which the pin answers with an unhandled \
             null and no packet at all"
        );
        return None;
    }

    // 124-126's defaults, which 128-140 overwrite and 141-142 leaves.
    let mut flags = 0u32;
    let mut membership_type = vec![0u8];
    let mut born = String::new();

    // 128's `if (ok && GetUserAccountData(req.agent, out acc))`, whose `req.agent`
    // is 1704's `avatarID` and not the asker. 141-142's `else ok = false` is the
    // `None`.
    if ok && let Some(accounted) = account(services, foreign, target, account_uri, scope).await {
        flags = accounted.flags;
        membership_type = accounted.membership_type;
        born = accounted.born;
    } else {
        ok = false;
    }

    // 144: the model is built with the asked-about id and nothing else, so what
    // goes out is the serializer's own defaults for the other twelve members.
    let mut props = UserProfileProperties::new();
    props.user_id = target;

    // 146-147: `GetProfileData(ref props, foreign, serverURI, out result)`.
    if ok && !profile_data(services, endpoint, target, &mut props).await {
        ok = false;
    }

    // 149-150: the text a viewer sees when the grid could not answer.
    if !ok {
        props.about_text = PROFILE_NOT_AVAILABLE.to_string();
    }

    // 152-153: the configured key, read once at build (`ProfilesClient::build`).
    if !services.profiles().allow_web_urls() {
        props.web_url = String::new();
    }

    // 155-157: `GetMembershipData`, whose requester is `UUID.Zero`
    // (`GroupsModule.cs` 926-931) and not the asker.
    let mut avatar_groups = None;
    if ok && services.groups.registered() {
        avatar_groups = match services
            .groups
            .agent_group_memberships(Uuid::nil(), target)
            .await
        {
            Ok(rows) => Some(
                rows.into_iter()
                    .map(|row| SceneGroupMembership {
                        group_id: row.group_id,
                        group_name: row.group_name,
                        group_powers: row.group_powers,
                        accept_notices: row.accept_notices,
                        group_insignia_id: row.group_picture,
                        contribution: row.contribution,
                        list_in_profile: row.list_in_profile,
                        group_title: row.group_title,
                    })
                    .collect(),
            ),
            Err(error) => {
                // 157's read throws into 114's `try`, and 216's `catch` logs it and
                // the method returns: 160-172's lock block never runs, so no cell is
                // assigned and 171's `AddOrUpdate` caches nothing, and 174-213 never
                // send. The asker stays in `ClientsWaitingProps` at 1689 and its next
                // ask finds its own id there at 1687 and returns at 1688, until 171's
                // 300 seconds — which never ran — leave the entry.
                //
                // A refused read is not an empty one. `GroupsServiceRemoteConnector`'s
                // `MakeRequest` runs the reply through
                // `WebUtil.EnsureSuccessStatusCode` (`WebUtil.cs` 1278-1291) and its own
                // catch rethrows, so a non-2xx is an `Err` here (`groups.rs`
                // 1474-1478) and a well-formed empty answer is `Ok(vec![])`, which
                // keeps the (173) off the page exactly as 186-187's null test does.
                tracing::warn!(
                    "ferroan-region: the group membership rows for {target} could not be read, \
                     so the page is not built and nothing is cached: {error}"
                );
                return None;
            }
        };
    }

    Some(Fetched {
        props,
        born,
        membership_type,
        flags,
        avatar_groups,
    })
}

/// 128-142's account read: `GetUserAccountData` (1860-1902) and the three cells
/// its answer fills at 130, 132-135 and 137-139.
///
/// `None` is the pin's null account, which 128's `&&` turns into 141-142's
/// `ok = false`. The null *service* is not answered here — `fetch` handles it,
/// because the pin throws where this answers.
async fn account(
    _services: &Services,
    foreign: bool,
    target: Uuid,
    account_uri: &str,
    scope: Uuid,
) -> Option<Account> {
    if foreign {
        // 1870-1902's foreign leg, and the one cell of it Ferroan cannot read.
        // The pin asks the home grid's user-agent service
        // (`UserAgentServiceConnector.GetUserInfo`, 1877-1889) for `user_flags`
        // and `user_created` (1895-1899) and then writes the literal title at
        // 1901. Ferroan holds no `UserAgentServiceConnector` and no
        // `UserWebFailed` book, so the two cells the answer would have carried
        // stay at their 126 and 125 defaults and only the title is real: the
        // (171) for a foreign avatar carries flags `0`, no birth text and
        // `HG Visitor` as its membership.
        //
        // The alternative — answering `None` because the read cannot be made —
        // would take 128 to 141-142's `ok = false` and with it 146's skip, so
        // the profile service would never be asked and *every* cell of a
        // foreign page would be the 150 text. The three cells below are wrong
        // and the thirteen the service answers are right; that is the second of
        // the two deliberate divergences this module's header records, and it is
        // the smaller one.
        return Some(Account {
            flags: 0,
            membership_type: ferroan_protocol::string_to_bytes_uncapped(HG_VISITOR),
            born: String::new(),
        });
    }
    match ferroan_region::grid::account_facts(account_uri, scope, target).await {
        Ok(Some(facts)) => {
            // 130: `(uint)(acc.UserFlags & 0xff)`. The cast is C#'s narrowing of
            // an `int` mask to a `uint`, and `& 0xff` is already non-negative.
            let flags = (facts.flags & 0xff) as u32;
            // 132-135: an empty title answers the one byte 124 seeded with the
            // account's middle nibble, and anything else the title through the
            // one-argument `Utils.StringToBytes`, which caps nothing.
            let membership_type = match facts.title.as_deref().filter(|title| !title.is_empty()) {
                Some(title) => ferroan_protocol::string_to_bytes_uncapped(title),
                None => vec![((facts.flags & 0x0f00) >> 8) as u8],
            };
            // 137-139: `Created` zero leaves 125's empty text standing.
            Some(Account {
                flags,
                membership_type,
                born: born_date(facts.created).unwrap_or_default(),
            })
        }
        // `Ok(None)` is a reply with no `result` map, which the connector reads as
        // the null account 1867 answers, and `Err` is the connector's own catch
        // (`UserAccountServicesConnector.cs` 383-386), which logs and hands the
        // caller the same null. Both are 1868's false.
        Ok(None) | Err(_) => None,
    }
}

/// 1794-1843's `GetProfileData` over one avatar, less the two things the header
/// does not carry: the OpenProfile second chance (1805-1824) and the
/// `cacheForeignImage` pair (1835-1839).
///
/// 1796-1799's blank-URI test is unreachable here. A blank URI is 122's `ok =
/// false`, and 146's `if (ok)` therefore never calls this.
async fn profile_data(
    services: &Services,
    endpoint: Option<&str>,
    target: Uuid,
    props: &mut UserProfileProperties,
) -> bool {
    // 1802-1803: `object Prop = properties; rpc.JsonRpcRequest(ref Prop, ...)`,
    // which deserializes the reply onto the model the request carried.
    // `ProfilesClient::request_members_to` (`crates/ferroan-region/src/profiles.rs`
    // 1269-1271) clones the params and applies the answer over the clone, which
    // is the same in-place read, and 144's `UserId` survives a reply that omits
    // it exactly as `Prop`'s does.
    let mut asked = UserProfileProperties::new();
    asked.user_id = target;
    match services
        .profiles()
        .request_members_to(
            endpoint,
            "avatar_properties_request",
            &asked,
            &random_json_id(),
        )
        .await
    {
        Ok(answered) => {
            *props = answered;
            true
        }
        // 1826-1831: the failure the OpenProfile second chance was for. Without
        // it this is the pin's `false`, which 147's `ok =` turns into 149-150's
        // text. The pin logs the URI and the id at 1828-1829; this names neither,
        // because 1828's text carries the service URI and AGENTS.md section 4
        // keeps configuration out of the logs.
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the profile service did not answer for {target}, so the page \
                 goes out with the not-available text: {error}"
            );
            false
        }
    }
}

/// 130's flags, 132-135's membership bytes and 137-139's birth text — the three
/// cells `GetUserAccountData`'s answer fills and 164-167 then writes into the
/// cache entry.
struct Account {
    /// `(uint)(acc.UserFlags & 0xff)` (130). The online bit is not in it:
    /// 174-177 lands after 171 and works on the caller's own copy.
    flags: u32,
    /// The account's title through the one-argument `Utils.StringToBytes` (135),
    /// or the one byte 124 seeded and 133 wrote with the middle nibble of
    /// `UserFlags` when the title is empty.
    membership_type: Vec<u8>,
    /// `Util.ToDateTime(acc.Created).ToString("M/d/yyyy", invariant)` (139), and
    /// 125's empty text when `Created` is zero (138).
    born: String,
}

/// 139's `Util.ToDateTime(val_born).ToString("M/d/yyyy",
/// CultureInfo.InvariantCulture)`: the UTC epoch plus the seconds
/// (`Util.cs` 1170-1172 over 184-186) and the month, day and year under the
/// invariant culture, which pads none of the three and carries no time and no
/// designator. `None` is out of `DateTime`'s range, which an `i32` second count
/// cannot reach — 1970 plus or minus 68 years — and is answered as the pin's
/// 216 would: logged by the caller's warning and no packet.
fn born_date(created: i32) -> Option<String> {
    let instant = chrono::DateTime::<chrono::Utc>::from_timestamp(i64::from(created), 0)?;
    use chrono::Datelike;
    let (year, month, day) = (instant.year(), instant.month(), instant.day());
    Some(format!("{month}/{day}/{year:04}"))
}

/// 1647-1655's `FindPresence(avatarID)`, which answers a root presence only
/// (1957-1964): a child agent is null and so is an id the frame holds nothing for.
async fn npc_presence(
    frame: &Arc<TerrainFrame>,
    target: Uuid,
) -> Option<ferroan_scene::npc::NpcAvatarProfile> {
    let pending = frame.avatar_properties(target).ok()?;
    // A stopped frame or a full queue answers no presence, which is the pin's null
    // at 1648: the (169) goes on to the cache and the fetch. The awaited value is
    // an `Option` already, so the `Err` arm's null is `Option`'s own `Default` and
    // nothing else, which is what `unwrap_or_default` writes here.
    pending.wait().await.unwrap_or_default()
}

/// 1966-1984's `IsFriendOnline`, in the pin's three legs and in its order.
async fn is_friend_online(services: &Services, asker: Uuid, target: Uuid) -> bool {
    // 1968-1971: on this region and not a child and not deleted, so online.
    // `PresenceRow` carries no `IsDeleted` — a presence in the frame's own list is
    // one the frame has not deleted — so the two tests that survive are the id and
    // the child flag.
    if let Ok(pending) = services.frame.presence_rows(None)
        && matches!(
            pending.wait().await,
            Ok(read) if read.rows.iter().any(|row| row.uuid == target && !row.child)
        )
    {
        return true;
    }
    // 1973-1975: the friends module. Nothing on main implements `IFriendsModule`,
    // so `RequestModuleInterface` answers null and this leg is false, as it is at
    // the pin on a grid with no friendships module. Q950 connects it.
    // 1977-1981: a viewer UI god asks the presence service, and a non-empty answer
    // is online. `live_god_flags` is the frame's live mirror, read the way
    // `group_bridge.rs` 266-269 reads it.
    if services
        .frame
        .live_god_flags()
        .get(asker)
        .is_some_and(|(_, viewer_god)| viewer_god)
    {
        let asked = [target.to_string()];
        return services
            .presence
            .get_agents(&asked)
            .await
            .is_some_and(|rows| !rows.is_empty());
    }
    false
}

/// 201-212's loop for one waiting viewer: the (171) and (172) through the frame's
/// own door and the (173) through the caps registry, the same three senders the
/// asker's reply goes through and built by the same two free functions
/// (`circuit_avatar_properties.rs` 375 and 404), because this viewer's circuit is
/// not the one the (169) arrived on.
fn notify_waiting(services: &Services, viewer: Uuid, target: Uuid, profile: &SceneAvatarProfile) {
    let properties = Box::new(ferroan_client::avatar_properties_packet(viewer, profile));
    let interests = Box::new(ferroan_client::avatar_interests_packet(viewer, profile));
    // A recipient with no viewer takes neither, which is what the frame's own send
    // does for every packet and what 203-204's `IsActive` test answers.
    if let Err(error) = services
        .frame
        .send_avatar_profile(viewer, properties, interests)
    {
        tracing::warn!(
            "ferroan-region: the profile pair for the waiting viewer {viewer} was not posted: \
             {error}"
        );
    }
    // 186-187, 198-199 and 210-211: the (173) goes out only when there are rows,
    // and a viewer whose queue is closed or full takes nothing, which the queue
    // has already reported through its own limit ids.
    if let Some(rows) = profile.groups.as_deref() {
        let event = ferroan_client::avatar_groups_reply_event(viewer, target, rows);
        let _ = services.caps.enqueue_for(viewer, event);
    }
}

/// 1638-1646's fixed system person: eleven literals and no service call, raised
/// through the same two senders the resident route uses.
fn system_person(avatar: Uuid) -> SceneAvatarProfile {
    SceneAvatarProfile {
        agent: avatar,
        about: "Creator of OpenSimulator shared assets library".to_string(),
        // `Constants.m_MrOpenSimBorn.ToString()` (`Constants.cs` 86), the no-format
        // `ToString()` on a `DateTime` and so the culture's general pattern, which
        // `ferroan_scene::npc::born_text` renders and whose fixture witnesses it.
        born: ferroan_scene::npc::born_text(MR_OPEN_SIM_BORN_MS),
        // The one-argument `Utils.StringToBytes` (1641), which caps nothing, so
        // `ferroan_protocol::string_to_bytes_uncapped` is the same shape.
        membership_type: ferroan_protocol::string_to_bytes_uncapped("System agent"),
        first_life_text: "MrOpenSim has no life".to_string(),
        flags: 0x10,
        first_life_image: Uuid::nil(),
        image: Uuid::nil(),
        profile_url: String::new(),
        partner_id: Uuid::nil(),
        // 1643-1644's five: two zeros and three literals, and no (173) — the arm
        // returns at 1645 and `SendAvatarGroupsReply` is never called on it.
        want_to_mask: 0,
        want_to_text: String::new(),
        skills_mask: 0,
        skills_text: "Getting into trouble".to_string(),
        language: "Droidspeak".to_string(),
        groups: None,
    }
}
