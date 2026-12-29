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
//   Source/OpenSim.Data.MySQL/MySQLEstateData.cs (LoadEstateSettings)
//   Source/OpenSim.Data.PGSQL/PGSQLEstateData.cs (LoadEstateSettings)
//   Source/OpenSim.Data.SQLite estate map and manager reads
//   OpenSim-NGC/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (GetRegionFlags) at OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendEstateList 6501–6567) at OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   Source/OpenSim.Framework/Constants.cs (MaxEstateManagers 38,
//     EstateAccessCodex 91–97, EstateAccessLimits 99–107) at
//     OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Estate owner, managers and the estate columns `SendLandProperties`,
//! `EstateManagementModule.GetRegionFlags` and
//! `LandObject.UpdateLandProperties` read for one region, plus the
//! `setaccess` reply the estate manager delta sends (Q617).
//!
//! `EstateDataService` (`Source/OpenSim.Services.EstateService/EstateDataService.cs`)
//! reads `[DatabaseService] ConnectionString`, then `EstateConnectionString`,
//! then `[EstateDataStore] ConnectionString`. The provider is `DatabaseService`
//! `StorageProvider`, then `[EstateDataStore] StorageProvider` when that key is
//! present. SQLite stores the region on `estate_map.RegionID` as `UUID.ToString()`.
//! MySQL does the same (`MySQLEstateData.cs` 100). PostgreSQL stores `RegionID`
//! as uuid (`PGSQLEstateData.cs` 103). Managers are `estate_managers.uuid`.
//! `Constants.MaxEstateManagers` is 20. This read stops there. It does not
//! create an estate. The full settings write is [`crate::estate_store`].
//!
//! [`estate_region_flags`] is the pin's
//! `EstateManagementModule.GetRegionFlags`
//! (`Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs`
//! 134–191), the word the sim stats report sends.

use ferroan_db::{Backend, Pool};
use uuid::Uuid;

use crate::estate_store::{EstateBan, StoredEstate, load_estate};
use crate::objects::ObjectStoreKind;
use crate::row_cell::{Cell, CellRow};
use crate::settings::RegionSettings;

/// `Constants.MaxEstateManagers` at the pin.
pub const MAX_ESTATE_MANAGERS: usize = 20;

/// `Constants.EstateAccessLimits.EstateBans` (`Constants.cs` 103) at the pin:
/// the estate ban list cap (Q618). The worker refuses the add past it with
/// `Estate Ban list is full` (`EstateManagementModule.cs` 1074-1081), and
/// `EstateSettings.AddBan` (`EstateSettings.cs` 435-441) refuses it again.
/// The refusal reports under
/// [`estate.max-bans`](../../../docs/limits/estate.max-bans.md), the observed
/// value the count the list would have reached; the manager cap Q617 recorded
/// its exemption for stays unreported (docs/found/Q617.md), and the ban cap's
/// adjudication is [docs/found/Q618.md](../../../docs/found/Q618.md)'s entry
/// of 19 December.
pub const ESTATE_BAN_LIMIT: usize = 500;

/// `Constants.EstateAccessLimits.AllowedAccess` (`Constants.cs` 101), which is
/// `Constants.MaxEstateAccessIds` (37), at the pin: the estate allow list cap
/// (Q619). The worker refuses the add past it with `Estate Allowed users list
/// is full` (`EstateManagementModule.cs` 960–970), and `EstateSettings
/// .AddEstateUser` (`EstateSettings.cs` 324–331) refuses it again inside the
/// branch the cap test let through. The refusal reports under
/// [`estate.max-access`](../../../docs/limits/estate.max-access.md), the
/// observed value the count the list would have reached, as the ban cap
/// reports under `estate.max-bans`.
pub const ESTATE_ACCESS_LIMIT: usize = 500;

/// `Constants.EstateAccessLimits.AllowedGroups` (`Constants.cs` 102) at the
/// pin: the estate allowed-groups cap (Q620). It is a literal in the enum and
/// not `MaxEstateAccessIds`, so unlike the two 500-id caps it is also exactly
/// [`estate_list_packets`]'s batch size — a full list is one packet, and one
/// past it would be two. The worker refuses the add past it with `Estate
/// Allowed groups list is full` (`EstateManagementModule.cs` 1017–1024), and
/// `EstateSettings.AddEstateGroup` (`EstateSettings.cs` 343–350) refuses it
/// again inside the branch the cap test let through. The refusal reports under
/// [`estate.max-groups`](../../../docs/limits/estate.max-groups.md), the
/// observed value the count the list would have reached, as the two id caps
/// report under `estate.max-access` and `estate.max-bans`.
pub const ESTATE_GROUP_LIMIT: usize = 63;

/// The estate Experience lists' cap (Q720): `Constants.EstateAccessLimits
/// .AllowedExperiences` (`Constants.cs` 105) and `.KeyExperiences` (106) at the
/// pin, both 8. The blocked list has no constant of its own — the pin's
/// `AddBlockedExperience` reuses the allowed cap (`EstateSettings.cs` 526–529)
/// and its worker tests `AllowedExperiences` against the blocked count too
/// (`EstateManagementModule.cs` 1518, 1534) — so one number covers all three.
/// Each add branch tests its own list's count before it adds (1409, 1462,
/// 1518) and `EstateSettings.AddAllowedExperience`, `.AddKeyExperience` and
/// `.AddBlockedExperience` (482–489, 502–509, 522–530) re-test inside the branch
/// the cap test let through. A refusal reports under
/// [`estate.max-experiences`](../../../docs/limits/estate.max-experiences.md),
/// the observed value the count the list would have reached, as the three id
/// caps report under their own ids. The remove branches have no cap and raise
/// nothing, as the allow, group and ban removes do.
///
/// The cap bounds what a *delta* adds, not what the reply carries: the three
/// lists come from the store, where `estate.list-rows` bounds each at 4096, so
/// [`estate_experience_packets`] answers at most 5 + 3 × 4096 blocks from a
/// region that loaded a list no delta could have filled. The pin's sender has
/// no batching either (`LLClientView.cs` 6567–6619 builds the whole reply as
/// one packet), so the transitive bound is `estate.list-rows` and not this one.
pub const ESTATE_EXPERIENCE_LIMIT: usize = 8;

/// Owner, managers and the estate columns `SendLandProperties`,
/// `EstateManagementModule.GetRegionFlags` and
/// `LandObject.UpdateLandProperties` read. `owner` is `None` when the
/// row has no usable id; the caller keeps its INI owner. A missing settings
/// row leaves the flags at the fresh `EstateSettings` defaults the pin's
/// `DoLoad` returns when its join reads no row: `AllowLandmark`,
/// `AllowSetHome` and `AllowVoice` true, the rest false.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EstateAccess {
    pub owner: Option<Uuid>,
    pub managers: Vec<Uuid>,
    /// `estate_settings.TaxFree`. Nonzero is true.
    pub tax_free: bool,
    /// `estate_settings.AllowEnviromentOverride`, the column's spelling.
    /// Nonzero is true.
    pub allow_environment_override: bool,
    /// `estate_settings.AllowLandmark`. Nonzero is true.
    pub allow_landmark: bool,
    /// `estate_settings.AllowSetHome`. Nonzero is true.
    pub allow_set_home: bool,
    /// `estate_settings.AllowVoice`. Nonzero is true.
    pub allow_voice: bool,
    /// `estate_settings.BlockDwell`. Nonzero is true.
    pub block_dwell: bool,
    /// `estate_settings.ResetHomeOnTeleport`. Nonzero is true.
    pub reset_home_on_teleport: bool,
    /// `estate_settings.DenyMinors`. Nonzero is true.
    /// `LandObject.UpdateLandProperties` forces it onto the parcel's flags
    /// (LandObject.cs 688-693 at Pin10).
    pub deny_minors: bool,
    /// `estate_settings.DenyAnonymous`, forced onto the parcel's flags the
    /// same way (694-699).
    pub deny_anonymous: bool,
}

/// `EstateManagementModule.GetRegionFlags` (`EstateManagementModule.cs`
/// 134–191 at Pin10 `7dbaf74dd6`): the word `statsHeartBeat` passes into the
/// `SimStats` report (`SimStatsReporter.cs` 260–266, 408) and
/// `LLClientView.SendSimStats` writes at offset 18 (6134–6137). It is not the
/// `LLClientView.GetRegionFlags` handshake word (842–919): that one also sets
/// `AllowParcelAccessOverride` from `!TaxFree`, `ExternallyVisible` from
/// `PublicAccess`, `AllowDirectTeleport`, `EstateSkipScripts`, `SunFixed` and
/// the four deny bits, none of which this method sets (TB152, D108).
///
/// `None` stands for the pin's fresh `RegionSettings` or `EstateSettings`,
/// which `RegionInfo`'s getters create when no row loaded: on the region side
/// only `AllowLandResell` and `AllowLandJoinDivide` default true, and on the
/// estate side `AllowLandmark`, `AllowSetHome` and `AllowVoice` do. The bits
/// are the `OpenMetaverse.RegionFlags` values of the pinned 1.2.9 package.
pub fn estate_region_flags(
    settings: Option<&RegionSettings>,
    estate: Option<&EstateAccess>,
) -> u32 {
    // `Scene.RegionInfo.RegionSettings` (140–169), whose fresh object defaults
    // only `AllowLandResell` and `AllowLandJoinDivide` to true.
    let (
        allow_damage,
        block_terraform,
        allow_land_resell,
        disable_collisions,
        disable_scripts,
        disable_physics,
        block_fly,
        restrict_pushing,
        allow_land_join_divide,
        block_show_in_search,
        god_block_search,
        casino,
        sandbox,
    ) = match settings {
        Some(row) => (
            row.allow_damage,
            row.block_terraform,
            row.allow_land_resell,
            row.disable_collisions,
            row.disable_scripts,
            row.disable_physics,
            row.block_fly,
            row.restrict_pushing,
            row.allow_land_join_divide,
            row.block_show_in_search,
            row.god_block_search,
            row.casino,
            row.sandbox,
        ),
        None => (
            false, false, true, false, false, false, false, false, true, false, false, false, false,
        ),
    };
    // `Scene.RegionInfo.EstateSettings` (170–182), whose fresh object defaults
    // only `AllowLandmark`, `AllowSetHome` and `AllowVoice` to true.
    let (
        allow_voice,
        allow_landmark,
        allow_set_home,
        block_dwell,
        reset_home_on_teleport,
        allow_environment_override,
    ) = match estate {
        Some(row) => (
            row.allow_voice,
            row.allow_landmark,
            row.allow_set_home,
            row.block_dwell,
            row.reset_home_on_teleport,
            row.allow_environment_override,
        ),
        None => (true, true, true, false, false, false),
    };
    let mut flags = 0_u32;
    if allow_damage {
        flags |= 1 << 0; // RegionFlags.AllowDamage
    }
    if block_terraform {
        flags |= 1 << 6; // RegionFlags.BlockTerraform
    }
    if !allow_land_resell {
        flags |= 1 << 7; // RegionFlags.BlockLandResell
    }
    if disable_collisions {
        flags |= 1 << 12; // RegionFlags.SkipCollisions
    }
    if disable_scripts {
        flags |= 1 << 13; // RegionFlags.SkipScripts
    }
    if disable_physics {
        flags |= 1 << 14; // RegionFlags.SkipPhysics
    }
    if block_fly {
        flags |= 1 << 19; // RegionFlags.NoFly
    }
    if restrict_pushing {
        flags |= 1 << 22; // RegionFlags.RestrictPushObject
    }
    if allow_land_join_divide {
        flags |= 1 << 26; // RegionFlags.AllowParcelChanges
    }
    if block_show_in_search {
        flags |= 1 << 29; // RegionFlags.BlockParcelSearch
    }
    if god_block_search {
        flags |= 1 << 11; // (RegionFlags)(1 << 11), the pin's literal at 161
    }
    if casino {
        flags |= 1 << 10; // (RegionFlags)(1 << 10), the pin's literal at 163
    }
    if sandbox {
        flags |= 1 << 8; // RegionFlags.Sandbox
    }
    if allow_voice {
        flags |= 1 << 28; // RegionFlags.AllowVoice
    }
    if allow_landmark {
        flags |= 1 << 1; // RegionFlags.AllowLandmark
    }
    if allow_set_home {
        flags |= 1 << 2; // RegionFlags.AllowSetHome
    }
    if block_dwell {
        flags |= 1 << 18; // RegionFlags.BlockDwell
    }
    if reset_home_on_teleport {
        flags |= 1 << 3; // RegionFlags.ResetHomeOnTeleport
    }
    if allow_environment_override {
        flags |= 1 << 9; // RegionFlags.AllowEnvironmentOverride
    }
    flags
}

/// `Constants.EstateAccessCodex.EstateManagers` (`Constants.cs` 91–97): the
/// `setaccess` reply code the manager list rides (Q617).
pub const ESTATE_CODE_MANAGERS: i32 = 8;

/// `Constants.EstateAccessCodex.AllowedAccess` (`Constants.cs` 91–97): the
/// `setaccess` reply code the allow list rides. The ban delta's flush sends
/// it beside the ban list (`EstateManagementModule.cs` 880–882, Q618).
pub const ESTATE_CODE_ALLOW: i32 = 1;

/// `Constants.EstateAccessCodex.EstateBans` (`Constants.cs` 91–97): the
/// `setaccess` reply code the ban list rides. `SendBannedUserList`
/// (`LLClientView.cs` 6621–6633) drops a null row and a zero
/// `BannedUserID` and sends the rest under this code; a Rust row is never
/// null, so the zero test is the whole of what is left (Q618).
pub const ESTATE_CODE_BANS: i32 = 4;

/// `Constants.EstateAccessCodex.AllowedGroups` (`Constants.cs` 94): the
/// `setaccess` reply code the allowed-groups list rides. The group delta's
/// flush reads a dictionary of its own — `sendGroups` (`EstateManagementModule.cs`
/// 848, written at 1043 and 1063, sent at 891–895 from `es.EstateGroups`) —
/// and that leg runs after the allow-and-ban pair (877–884) and the manager
/// list (886–889), so a delta carrying both the group bits and one of the
/// other two answers with three replies in that order (Q620).
pub const ESTATE_CODE_GROUPS: i32 = 2;

/// `LLClientView.SendEstateList` (`LLClientView.cs` 6501–6567, Q617): the
/// `setaccess` reply packets for one list. The method data carries the
/// request's invoice (6520) and `Utils.StringToBytes("setaccess")` (6521);
/// the parameters are the estate id and the codex code as decimal text
/// (6530–6531), the four per-kind counts — the code's bit selects which one
/// carries the id count and the other three carry `"0"` (6533–6553) — and
/// the ids as the raw 16-byte `UUID.GetBytes()` values (6555–6560). The pin
/// batches at 63 ids per packet (the `do`/`while` at 6507–6564), and an
/// empty list still sends one packet with a zero count, as the `do` runs
/// once before its condition. The manager list this row answers with cannot
/// pass 63 — the load bound and the add cap both hold it at
/// [`MAX_ESTATE_MANAGERS`] — so one packet is the recorded shape, and the
/// loop is the pin's for later codes.
///
/// The shape is the pin's and not this builder's: the `estate-list` and
/// `codex` rows of [fixtures/estate-delta](../../../fixtures/estate-delta)
/// run `SendEstateList` on a real `LLClientView` over a recording UDP server
/// and record every parameter block, the method bytes, the invoice, the
/// agent, the throttle category and the reliable flag, for the empty list,
/// one id, the 63-id batch, the 64-id split and the 127-id loop, and for each
/// of the four codex bits with the two combinations.
/// `the_estate_list_packets_match_the_recorded_reply` replays them.
///
/// `AgentData.SessionID` stays nil: `SessionId` is the circuit's own session,
/// which the frame does not hold, and the circuit stamps it as it does the
/// `RegionInfo` packet's (Q616a).
pub fn estate_list_packets(
    agent: Uuid,
    invoice: Uuid,
    estate_id: u32,
    code: i32,
    ids: &[Uuid],
) -> Vec<ferroan_protocol::msgs::EstateOwnerMessage> {
    /// `SendEstateList`'s batch: `TotalnumberIDs > 63` takes 63 (6509–6513).
    const CHUNK: usize = 63;
    let mut packets = Vec::new();
    let mut remaining = ids.len();
    let mut index = 0;
    loop {
        let number = remaining.min(CHUNK);
        remaining -= number;
        let parameter = |text: &str| ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: omv_string_to_bytes(text),
        };
        let count = number.to_string();
        let kind = |bit: i32| {
            if (code & bit) != 0 {
                count.clone()
            } else {
                "0".to_owned()
            }
        };
        let mut param_list = vec![
            parameter(&estate_id.to_string()),
            parameter(&code.to_string()),
            parameter(&kind(1)),
            parameter(&kind(2)),
            parameter(&kind(4)),
            parameter(&kind(8)),
        ];
        param_list.extend(ids[index..index + number].iter().map(|id| {
            ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: id.as_bytes().to_vec(),
            }
        }));
        packets.push(ferroan_protocol::msgs::EstateOwnerMessage {
            agent_data: ferroan_protocol::msgs::estate_owner_message::AgentData {
                agent_id: agent,
                session_id: Uuid::nil(),
                // `UUID.Random()` (6517): a fresh random id per packet, the
                // value unobservable.
                transaction_id: Uuid::new_v4(),
            },
            method_data: ferroan_protocol::msgs::estate_owner_message::MethodData {
                method: omv_string_to_bytes("setaccess"),
                invoice,
            },
            param_list,
            // The pin builds the block array to the full count (6521–6528);
            // every block is written.
            omitted_trailing_blocks: 0,
        });
        if remaining == 0 {
            break;
        }
        index += number;
    }
    packets
}

/// `Utils.StringToBytes` (the one-argument form the pin's `SendEstateList`
/// runs at `LLClientView.cs` 6521 and 6530–6553, in the
/// `UtopiaSkye.OpenMetaverse` 1.2.9 assembly the pin links): the text's
/// UTF-8 bytes and one NUL terminator; the empty string the empty field,
/// with no terminator. The mirror of the inbound `Utils.BytesToString`
/// (`UtilsConversions.cs` 1894–1902, the Q616 fixture's `param260` rows),
/// which drops one trailing NUL. The `param-bytes` rows of
/// `fixtures/estate-delta` measure this form on the assemblies: `"setaccess"`
/// is `73657461636365737300`, `"8"` is `3800`, and the empty field is empty.
fn omv_string_to_bytes(text: &str) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// The flush's allow-and-ban pair (`EstateManagementModule.cs` 877–884,
/// Q618 and Q619): one client's entry in the pin's `sendAllowedOrBanList`
/// dictionary (845) answers with `SendEstateList(invoice, AllowedAccess,
/// es.EstateAccess, es.EstateID)` and then `SendBannedUserList(invoice,
/// es.EstateBans, es.EstateID)`, read from the live settings after every
/// request in the batch ran. The allow list goes unfiltered and the ban list
/// through `SendBannedUserList`'s zero-id drop (`LLClientView.cs`
/// 6621–6633; a Rust row is never null, so the zero test is the whole of what
/// is left).
///
/// The dictionary is keyed by the client, so the four list branches
/// (allow add 990–991, allow remove 1011–1012, ban add 1155–1156, ban remove
/// 1198–1199) all write one entry per client and the flush sends the pair
/// once. Ferroan answers one delta at a time, and one delta is one client, so
/// the frame's arm ORs the branches' flags and builds this pair exactly once
/// — the branch that ran second sees the lists as the first left them.
pub fn estate_allowed_or_ban_packets(
    agent: Uuid,
    invoice: Uuid,
    estate_id: u32,
    allowed: &[Uuid],
    bans: &[EstateBan],
) -> Vec<ferroan_protocol::msgs::EstateOwnerMessage> {
    let banned: Vec<Uuid> = bans
        .iter()
        .map(|ban| ban.banned)
        .filter(|banned| !banned.is_nil())
        .collect();
    let mut packets = estate_list_packets(agent, invoice, estate_id, ESTATE_CODE_ALLOW, allowed);
    packets.extend(estate_list_packets(
        agent,
        invoice,
        estate_id,
        ESTATE_CODE_BANS,
        &banned,
    ));
    packets
}

/// `LLClientView.SendEstateExperiences` (`LLClientView.cs` 6567–6619, Q720):
/// the `setexperience` reply, the one the estate module's flush sends for a
/// client whose `sendExperienceLists` entry is set (1344–1345, through
/// `SendEstateExperienceLists` 1305–1310). The method data carries the
/// request's invoice (6573) and `Utils.StringToBytes("setexperience")` (6574);
/// the parameters are the estate id (6589), the literal `"0"` the pin's own
/// layout comment calls `send_to_agent_only` (6577, 6591), the three counts —
/// blocked, trusted (key) and allowed, in that order (6592–6594) — and then the
/// three id runs in the same order (6596–6614), each id the raw 16-byte
/// `UUID.GetBytes()` value and the counts NUL-terminated decimal text as
/// [`omv_string_to_bytes`] writes them.
///
/// The whole reply is **one packet**: the pin allocates `5 + numberIDs` blocks
/// (6580–6587) and never batches, unlike [`estate_list_packets`]'s 63-id
/// `do`/`while` (6507–6564), and the viewer replaces all three lists from it
/// (6578–6579), so every list is sent every time and an empty one is a zero
/// count and no id blocks — five blocks and nothing else.
///
/// The three lists are the pin's `es.AllowedExperiences`, `.KeyExperiences` and
/// `.BlockedExperiences` (1308–1309), which are the plain `List<UUID>.ToArray()`
/// properties (`EstateSettings.cs` 283–305): no filter and no zero drop, so an
/// id the store loaded as nil goes out as nil, as it would from the pin. A
/// delta cannot put one there — the three add methods skip it (484–485,
/// 504–505, 524–525) — so only a stored nil reaches the wire and both sides
/// send it, which is the opposite of [`estate_allowed_or_ban_packets`]'s ban
/// run and is what the pin does.
///
/// `AgentData.SessionID` stays nil, as [`estate_list_packets`] does: the
/// circuit stamps it (`LLClientView.cs` 6572 sets it to `SessionId`).
/// `Header.Reliable` is true and the category is `Task` (6617–6618).
pub fn estate_experience_packets(
    agent: Uuid,
    invoice: Uuid,
    estate_id: u32,
    blocked: &[Uuid],
    key: &[Uuid],
    allowed: &[Uuid],
) -> Vec<ferroan_protocol::msgs::EstateOwnerMessage> {
    let parameter = |text: &str| ferroan_protocol::msgs::estate_owner_message::ParamList {
        parameter: omv_string_to_bytes(text),
    };
    let ids = |run: &[Uuid]| -> Vec<ferroan_protocol::msgs::estate_owner_message::ParamList> {
        run.iter()
            .map(
                |id| ferroan_protocol::msgs::estate_owner_message::ParamList {
                    parameter: id.as_bytes().to_vec(),
                },
            )
            .collect()
    };
    let mut param_list = vec![
        parameter(&estate_id.to_string()),
        parameter("0"),
        parameter(&blocked.len().to_string()),
        parameter(&key.len().to_string()),
        parameter(&allowed.len().to_string()),
    ];
    param_list.extend(ids(blocked));
    param_list.extend(ids(key));
    param_list.extend(ids(allowed));
    vec![ferroan_protocol::msgs::EstateOwnerMessage {
        agent_data: ferroan_protocol::msgs::estate_owner_message::AgentData {
            agent_id: agent,
            session_id: Uuid::nil(),
            // `UUID.Random()` (6570): a fresh random id per reply, the value
            // unobservable, as `estate_list_packets` records of its own.
            transaction_id: Uuid::new_v4(),
        },
        method_data: ferroan_protocol::msgs::estate_owner_message::MethodData {
            method: omv_string_to_bytes("setexperience"),
            invoice,
        },
        // The pin allocates the block array to the full count (6582–6587) and
        // writes every one of them.
        omitted_trailing_blocks: 0,
        param_list,
    }]
}

/// What one estate access delta leaves for the frame side (Q617, Q618,
/// Q619, Q620, Q719): the alert the pin sends at once, the allow-list, group
/// and ban branches the frame runs against the live estate model — in the
/// pin's worker's own order, 960, 1015 and 1067 — the `setaccess` manager
/// list reply with the changed list, and the fan-out facts the gate attaches
/// when the request carries bit 1 or 2 (Q719). All `None` is the pin's drop
/// — the outer gate, the owner drop, or a request without a bit this region
/// routes; the gate never attaches facts to a drop, so `fan_out` is never
/// the one field a drop carries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EstateDeltaSend {
    /// `SendAlertMessage` (`LLClientView.cs` 3186–3192) text, `None` when
    /// the pin sends no alert. The alert fires at once (1208, 1219); the
    /// list reply waits for the worker's idle flush (866–895), and the frame
    /// queues the two in that order.
    pub alert: Option<String>,
    /// The allow branch instruction (Q619): what the frame runs against the
    /// live `EstateInfo` when the request carries bit 4 or 8. `None` when the
    /// request carries neither allow bit. The branch's own alert — the
    /// full list, 967 — needs the live list, which the gate does not hold, and
    /// it precedes this struct's `alert`, the owner-only gate's, because the
    /// pin's worker runs the allow branch (960–993) before it reaches the
    /// owner-only gate (1206–1210).
    pub access: Option<EstateAccessListDelta>,
    /// The group branch instruction (Q620): what the frame runs against the
    /// live `EstateInfo` when the request carries bit 16 or 32. `None` when
    /// the request carries neither group bit. The branch's own alert — the
    /// full list, 1022 — needs the live list, which the gate does not hold,
    /// and it precedes this struct's `alert`, the owner-only gate's, because
    /// the pin's worker runs the group branch (1015–1064) before it reaches
    /// the owner-only gate (1206–1210).
    pub groups: Option<EstateGroupsDelta>,
    /// The ban branch instruction (Q618): what the frame runs against the
    /// live `EstateInfo` when the request carries bit 64 or 128. `None` when
    /// the request carries neither ban bit. The ban branch's own alerts go
    /// out from the frame's commit — the cap, the duplicate and the
    /// not-on-list reads need the live lists, which the gate does not hold —
    /// and they precede this struct's `alert`, the owner-only gate's, because
    /// the pin's worker sends the ban branch's alerts (1067 onward) before it
    /// reaches the owner-only gate's (1208). The allow branch runs before it
    /// (960 before 1067) and the group branch between the two (1015), so the
    /// three branches' alerts go out in that order.
    pub bans: Option<EstateBansDelta>,
    /// The manager list reply when the add or the remove committed.
    pub managers: Option<EstateManagersReply>,
    /// The fan-out facts (Q719): present when the request carries bit 1 or 2
    /// (`doOtherEstates`, 920) and the gate's two drops did not fire,
    /// `None` otherwise. The frame's arm reduces these with the three
    /// branches' flags into the [`EstateDeltaVerdict`] the region's fan-out
    /// worker applies to the owner's other estates. The gate attaches them
    /// to the owner-only gate's refusal send too, with both manager flags
    /// false: the pin's `continue` (1209) skips the two manager loops, but
    /// the allow, group and ban loops before it already ran (972–984,
    /// 997–1006, 1027–1038, 1049–1058, 1097–1121, 1179–1188).
    pub fan_out: Option<EstateFanOut>,
}

impl EstateDeltaSend {
    /// The pin's drop: nothing the frame would send or change. The outer
    /// gate's silent return (11149), the owner drop (816–817) and a request
    /// without a routed bit all leave every field `None`.
    pub fn is_drop(&self) -> bool {
        self.alert.is_none()
            && self.access.is_none()
            && self.groups.is_none()
            && self.bans.is_none()
            && self.managers.is_none()
    }

    /// The invoice the request carried — `MethodData.Invoice`, which the flush
    /// echoes into the allow-and-ban pair (6520, 881–882), the manager list
    /// (886–889) and the group list (891–895). Every payload this struct holds
    /// is built from the one delta, so all four carry the same one and any of
    /// them answers; `None` is the drop, which sends nothing and needs no
    /// invoice.
    pub fn invoice(&self) -> Option<Uuid> {
        self.access
            .as_ref()
            .map(|access| access.invoice)
            .or_else(|| self.groups.as_ref().map(|groups| groups.invoice))
            .or_else(|| self.bans.as_ref().map(|bans| bans.invoice))
            .or_else(|| self.managers.as_ref().map(|managers| managers.invoice))
    }
}

/// What one estate branch leaves for the requesting viewer's feed (Q618's ban
/// branch, Q619's allow branch, Q620's group branch): the branch's own alerts
/// in the pin's inline order, and whether the branch queued one of the flush's
/// list replies. The flag is the pin's dictionary entry reduced to one delta —
/// `sendAllowedOrBanList` (846, written at 990–991, 1011–1012, 1155–1156 and
/// 1198–1199) or `sendGroups` (848, written at 1043 and 1063) — and the reply
/// itself is built once by the frame's arm through [`estate_allowed_or_ban_packets`]
/// or [`estate_list_packets`], after every branch ran, because the flush reads
/// the live lists (876, 889, 894) and a later branch changes them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EstateBranchSends {
    /// The branch's `SendAlertMessage` texts (967 for the allow branch, 1022
    /// for the group branch, 1071, 1078, 1152 and 1194 for the ban branch), in
    /// the order the pin's branch structure raises them.
    pub alerts: Vec<String>,
    /// Whether the branch queued a reply: `needReply` held and the branch ran
    /// past every refusal for the allow and ban branches (990–991, 1011–1012,
    /// 1155–1156, 1198–1199), or the branch ran past its refusal for the group
    /// branch, whose write (1043, 1063) is unconditional and reads no
    /// `needReply` at all.
    pub queued: bool,
    /// Whether the branch's add ran past the refusals the pin places before
    /// its fan-out loop (Q719) — the cap for the allow (962–970) and group
    /// (1017–1025) adds, and for the ban add the administrator (1068–1072),
    /// cap (1073–1080) and duplicate (1083–1095) reads — so the pin's
    /// `doOtherEstates` loop (972–984, 1027–1038, 1097–1121) would run for
    /// the owner's other estates. A loop body's own list ops may still be
    /// skips (`AddEstateUser`'s zero and duplicate), the way `changed[...]`
    /// is written at 982, 1036 and 1119 whatever the op stored; the flag
    /// says the loop ran, not that a list moved.
    pub ran_add: bool,
    /// Whether the branch's remove ran past its refusal, as [`ran_add`] does
    /// for the add: none for the allow (997–1006) and group (1049–1058)
    /// removes, and for the ban remove the duplicate's hit (1177–1192 — the
    /// loop at 1179–1188 runs inside the found row's branch; a miss raises
    /// only 1195).
    pub ran_remove: bool,
    /// Whether the branch ran the pin's `changed[thisEstateID] = thisSettings`
    /// (988, 1009, 1041, 1061, 1135 and 1191), which is what makes the worker's
    /// flush store at 871. It is not [`Self::queued`]: the flush stores whatever
    /// `changed` holds and sends whatever the three reply dictionaries hold, so
    /// a delta carrying bit 1024 changes the lists and stores the row while
    /// queuing no packet, and a branch that alerted a full list changes nothing
    /// and stores nothing. Q723 admits the estate write from this flag and not
    /// from `queued`.
    pub changed: bool,
}

/// The allow branch's one alert, the pin's own text
/// (`EstateManagementModule.cs` 967).
pub const ALLOW_FULL_ALERT: &str = "Estate Allowed users list is full";

/// The group branch's one alert, the pin's own text
/// (`EstateManagementModule.cs` 1022).
pub const GROUP_FULL_ALERT: &str = "Estate Allowed groups list is full";

/// The ban branch's four alerts, the pin's own text
/// (`EstateManagementModule.cs` 1071, 1078, 1152, 1194).
pub const BAN_ADMIN_ALERT: &str = "Cannot ban a Administrator";
pub const BAN_FULL_ALERT: &str = "Estate Ban list is full";
pub const BAN_ALREADY_ALERT: &str = "User is already on the region ban list";
pub const BAN_NOT_LIST_ALERT: &str = "User is not on the region ban list";

/// The Experience add branches' full-list alerts, the pin's own text
/// (`EstateManagementModule.cs` 1414 for the key branch and 1467 for the
/// allowed branch — the two are the same string, and 1414 is the pin's
/// copy-paste: the branch that is full is the *key* list, and the alert it
/// sends names the allowed one. Ferroan sends what the pin sends, and
/// docs/tranquillity-bugs/tb459-the-key-list-full-alert-names-the-allowed-list.md
/// records the text). One flag, `sentAllowedFull` (1323), guards all three add
/// branches (1411, 1464, 1520), so a delta that finds two lists full alerts
/// once — and Ferroan answers one delta at a time, so it alerts once per delta
/// where the pin alerts once per worker run.
pub const EXPERIENCE_ALLOWED_FULL_ALERT: &str = "Estate Allowed Experiences list is full";

/// The blocked add branch's full-list alert, the pin's own text
/// (`EstateManagementModule.cs` 1523) — the one of the three that names its
/// own list.
pub const EXPERIENCE_BLOCKED_FULL_ALERT: &str = "Estate Blocked Experiences list is full";

/// The allow branch one delta asks the frame to run (Q619). The gate answers
/// the two reads only it holds — the outer gate (11149) and the owner drop
/// (816–817) — and the frame runs the rest against the live `EstateInfo`: the
/// cap, `EstateSettings.AddEstateUser`'s own zero and duplicate skips
/// (324–331), `RemoveBan` (448–452), `RemoveEstateUser` (333–336) and the
/// allow-and-ban list reply (877–884). The branch reads no permission of the
/// target's, unlike the ban add (1068), so the gate answers nothing for it
/// beyond the actor's own standing.
#[derive(Clone, Debug, PartialEq)]
pub struct EstateAccessListDelta {
    /// `MethodData.Invoice`, echoed by the reply pair (6520).
    pub invoice: Uuid,
    /// The target user — parameter 2, the `new UUID(…)` the circuit decoded.
    pub target: Uuid,
    /// Bit 4 (960): add the target to the allow list and take it off the ban
    /// list.
    pub add: bool,
    /// Bit 8 (995): remove the target from the allow list.
    pub remove: bool,
    /// `needReply` (919): bit 1024 clear. Both branches queue the pair
    /// whenever they run past their refusals (990–991, 1011–1012).
    pub need_reply: bool,
}

/// One remote-admin edit of the estate allow list (P5.77b, Q698): the three
/// list operations `RemoteAdminPlugin.cs` runs against
/// `Scene.RegionInfo.EstateSettings.EstateAccess` directly, at 1991 (clear),
/// 2029–2038 (add) and 2078–2087 (remove).
///
/// These are **not** the estate module's allow branch
/// ([`EstateAccessListDelta`]), and the difference is the row's own: the three
/// remote-admin bodies never reach `EstateSettings.AddEstateUser` or
/// `RemoveEstateUser` (324–336), so the pin's route carries none of
/// `MaxEstateAccessIds`' 500 cap, none of the zero-id skip `AddEstateUser`
/// makes, and — for an add — none of the `RemoveBan` (448–452) row the
/// module's branch takes away with the entry it adds. The duplicate rule is
/// not among them: the add body carries it itself, an
/// `if (!accessControlList.Contains(uuid))` at 2032–2035, and that is the
/// test the `Add` variant reproduces. A user the region bans stays banned
/// after `admin_acl_add` puts them on the list, which is the pin's answer and
/// the opposite of the module's.
///
/// The one rule this port carries from the absent ones is the cap, on the
/// `Add` variant's append: one list under two doors with two rules is the
/// divergence
/// [docs/decisions/D-Q698-the-remote-admin-add-carries-the-cap.md](../../../docs/decisions/D-Q698-the-remote-admin-add-carries-the-cap.md)
/// records, reported under
/// [`estate.max-access`](../../../docs/limits/estate.max-access.md) where the
/// module's branch alerts.
#[derive(Clone, Debug, PartialEq)]
pub enum EstateAccessEdit {
    /// `XmlRpcAccessListClear` (1991): the list becomes empty. Its body sets no
    /// count member, so the frame answers zero for it.
    Clear,
    /// `XmlRpcAccessListAdd` (2029–2038): append each id the live list does not
    /// already hold, in the order given, up to [`ESTATE_ACCESS_LIMIT`]. The
    /// answer is the count of entries that were new and fit, the pin's
    /// `addedUsers` while the list stays under the cap; an id the full list
    /// would not take is dropped, counted in nothing, and the request reports
    /// once under
    /// [`estate.max-access`](../../../docs/limits/estate.max-access.md) with
    /// the observed value the count the list would have reached.
    Add(Vec<Uuid>),
    /// `XmlRpcAccessListRemove` (2078–2087): remove the first occurrence of
    /// each id, as `List.Remove` does, and answer how many were found — the
    /// pin's `removedUsers`. An id the list holds once, asked for twice, is
    /// removed once and counted once; the second pass finds no entry.
    Remove(Vec<Uuid>),
}

/// The group branch one delta asks the frame to run (Q620). The gate answers
/// the two reads only it holds — the outer gate (11149) and the owner drop
/// (816–817) — and the frame runs the rest against the live `EstateInfo`: the
/// cap at [`ESTATE_GROUP_LIMIT`], `EstateSettings.AddEstateGroup`'s own zero
/// and duplicate skips (`EstateSettings.cs` 343–350), `RemoveEstateGroup`'s
/// first-occurrence `List.Remove` with its silent miss (352–355) and the
/// code-2 list reply (891–895). The branch reads no permission of the
/// target's, unlike the ban add (1068), so the gate answers nothing for it
/// beyond the actor's own standing.
///
/// This payload carries no `need_reply`, and that absence is the row's own
/// closing case rather than an omission: the group branch writes
/// `sendGroups[remote_client] = invoice` (1043 for the add, 1063 for the
/// remove) inside its `else` and unconditionally, where the allow and ban
/// branches gate the same write on `needReply` (990–991, 1011–1012, 1155–1156,
/// 1198–1199). A delta carrying bit 1024 still answers with the group list, so
/// the frame's arm sends it whatever the request carried and this struct has no
/// field to condition it on.
#[derive(Clone, Debug, PartialEq)]
pub struct EstateGroupsDelta {
    /// `MethodData.Invoice`, echoed by the reply (6520, 894).
    pub invoice: Uuid,
    /// The target group — parameter 2, the `new UUID(…)` the circuit decoded.
    /// The pin's parameter is named `user` and its `AddEstateGroup` argument
    /// `avatarID` (`EstateSettings.cs` 343), and the list holds group ids; the
    /// circuit carries one UUID either way.
    pub target: Uuid,
    /// Bit 16 (1015): add the target to the allowed-groups list.
    pub add: bool,
    /// Bit 32 (1047): remove the target from the allowed-groups list.
    pub remove: bool,
}

/// The ban branch one delta asks the frame to run (Q618). The gate answers
/// the one read only the permissions side holds — whether the target is an
/// administrator, `Scene.Permissions.IsAdministrator(user)` at 1068 — and
/// the frame runs the rest against the live `EstateInfo`: the cap, the
/// duplicate, `EstateSettings.AddBan`'s own skip (435–441, the TB213 fold
/// D145 left at load), `RemoveEstateUser` (1134), `RemoveBan` (1194), the
/// allow and ban list reply (880–882) and the root-agent send-home leg
/// (1138–1150).
#[derive(Clone, Debug, PartialEq)]
pub struct EstateBansDelta {
    /// `MethodData.Invoice`, echoed by the two reply lists (6520).
    pub invoice: Uuid,
    /// The target user — parameter 2, the `new UUID(…)` the circuit decoded.
    pub target: Uuid,
    /// Bit 64 (1067): add the target to the ban list.
    pub add: bool,
    /// Bit 128 (1159): remove the target from the ban list.
    pub remove: bool,
    /// `Scene.Permissions.IsAdministrator(target)` (1068) as the gate's
    /// permissions world answers it: the handler-less default is true for
    /// everyone with no module (`Scene.Permissions.cs` 911–924), the
    /// module's bypass value for every non-nil target in the bypass world
    /// (`PermissionsModule.cs` 640–643 behind the nil check at 617–619), and
    /// the handler's own fold in the enforcing world.
    pub target_is_admin: bool,
    /// `needReply` (919): bit 1024 clear. The remove branch queues the reply
    /// whenever it runs (1198–1199); the add branch queues it only when the
    /// administrator and full-list refusals did not fire (1155–1156).
    pub need_reply: bool,
}

/// The `SendEstateList` manager reply: the invoice the request carried and
/// the changed list, which the parcel map's estate row mirror takes as well
/// (the two are the same list for the manager code).
#[derive(Clone, Debug, PartialEq)]
pub struct EstateManagersReply {
    /// `MethodData.Invoice`, echoed (6520).
    pub invoice: Uuid,
    /// The changed `EstateSettings.l_EstateManagers`: the flush at
    /// `EstateManagementModule.cs` 886–889 reads the live list after every
    /// request in the batch ran, so a batch's clients all answer with the
    /// final list and the last invoice (the dictionary at 847 is keyed by
    /// client). Ferroan answers each delta as it runs; the divergence is
    /// recorded in docs/found/Q617.md.
    pub managers: Vec<Uuid>,
}

/// One Experience list branch one delta asks the frame to run (Q720). The pin's
/// worker runs the three lists as six branches of one loop
/// (`EstateManagementModule.cs` 1407, 1440, 1460, 1493, 1516, 1549) and each
/// carries the same shape as [`EstateAccessListDelta`]: the echoed invoice, the
/// target — parameter 2, the `new UUID(…)` the circuit decoded at 11162, which
/// here is the **experience** id and not a user's — the two arm flags, and
/// `needReply` (1368). Unlike the group branch, whose reply write is
/// unconditional (1043, 1063), all six of these arms gate their write on it
/// (1435, 1456, 1488, 1509, 1544, 1565), so the payload carries the field.
#[derive(Clone, Debug, PartialEq)]
pub struct EstateExperienceListDelta {
    /// `MethodData.Invoice`, echoed by the `setexperience` reply (6573).
    pub invoice: Uuid,
    /// The experience — parameter 2, the id every branch adds or removes.
    pub target: Uuid,
    /// The list's add bit: 4 for the key list (1407), 16 for the allowed list
    /// (1460), 64 for the blocked list (1516).
    pub add: bool,
    /// The list's remove bit: 8 for the key list (1440), 32 for the allowed
    /// list (1493), 128 for the blocked list (1549).
    pub remove: bool,
    /// `needReply` (1368): bit 1024 clear.
    pub need_reply: bool,
}

/// What one `estateexperiencedelta` asks the frame to run (Q720): the three
/// Experience list branches in the pin's worker's own order — key add 1407, key
/// remove 1440, allowed add 1460, allowed remove 1493, blocked add 1516,
/// blocked remove 1549 — the recheck's alert, and the fan-out facts.
///
/// This is a second delta type and not a fourth branch of [`EstateDeltaSend`]
/// because the pin runs it on a **second worker**: its own queue (1279), its own
/// running flag and lock (1268–1269), its own `changed` and
/// `sendExperienceLists` dictionaries (1318–1319) and its own idle flush
/// (1334–1356). The two workers share nothing but the `EstateSettings` objects
/// they mutate, and a delta is either one or the other — the two UDP cases are
/// different method names (11147, 11156) — so the two payloads never meet.
///
/// All `None` is the pin's drop: the outer gate (11157) or a request carrying
/// none of the six bits this region routes. Unlike the access delta there is
/// **no owner drop** — `handleEstateExperienceDeltaRequest` (1281–1299) has no
/// counterpart of `HandleEstateAccessDeltaRequest`'s return at 816–817 — so the
/// estate owner is a manager here like any other and its delta commits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EstateExperienceDeltaSend {
    /// The recheck's `SendAlertMessage` text (1380), `None` when the pin sends
    /// no alert. It is the access worker's own string, and the frame queues it
    /// before the reply as the access arm queues its own.
    pub alert: Option<String>,
    /// The key list's branch instruction: bits 4 and 8 (1407, 1440).
    pub key: Option<EstateExperienceListDelta>,
    /// The allowed list's branch instruction: bits 16 and 32 (1460, 1493).
    pub allowed: Option<EstateExperienceListDelta>,
    /// The blocked list's branch instruction: bits 64 and 128 (1516, 1549).
    pub blocked: Option<EstateExperienceListDelta>,
    /// The fan-out facts (Q719's shape, Q720's worker): present when the
    /// request carries bit 1 or 2 (`doOtherEstates`, 1369) and the outer gate
    /// let it through, `None` otherwise. The frame's arm reduces these with the
    /// six branches' flags into the [`EstateExperienceVerdict`] the region's
    /// fan-out worker applies to the owner's other estates (1384–1405).
    pub fan_out: Option<EstateFanOut>,
}

impl EstateExperienceDeltaSend {
    /// The pin's drop: nothing the frame would send or change. The outer gate's
    /// silent return (11157) and a request without a routed bit both leave
    /// every field `None`. The loop recheck's refusal (1380) is **not** a drop
    /// by this test, whatever it routes: it carries the alert and nothing else,
    /// and the region's dispatch returns early only on a drop, so the alert has
    /// to be posted for the frame to queue it on the requester's feed.
    pub fn is_drop(&self) -> bool {
        self.alert.is_none()
            && self.key.is_none()
            && self.allowed.is_none()
            && self.blocked.is_none()
    }

    /// The invoice the request carried — `MethodData.Invoice`, which the flush
    /// echoes into the `setexperience` reply (6573). Every payload this struct
    /// holds is built from the one delta, so all three carry the same one and
    /// any of them answers; `None` is the drop, which sends nothing and needs
    /// no invoice.
    pub fn invoice(&self) -> Option<Uuid> {
        self.key
            .as_ref()
            .map(|key| key.invoice)
            .or_else(|| self.allowed.as_ref().map(|allowed| allowed.invoice))
            .or_else(|| self.blocked.as_ref().map(|blocked| blocked.invoice))
    }
}

/// The circuit one estate Experience delta arrived on (Q720): the session id
/// and the generation, the two halves of the pin's `remote_client` key.
///
/// The pin's request holds the client object it arrived on
/// (`EstateExperienceDeltaRequest.remote_client`, `EstateManagementModule.cs`
/// 1271–1277 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and both of
/// its dequeue-time answers are about that object: the `IsActive` skip
/// (1359–1360) and the flush's reply (1344–1345, through
/// `SendEstateExperienceLists`, which stamps the packet with the client's own
/// `AgentId` and `SessionId`, `LLClientView.cs` 6571–6572). Ferroan's circuit is
/// no object the frame can hold, so the request carries the circuit's identity
/// beside the packet's three fields — and the identity is the **pair**, because
/// a replayed admission can preserve the Presence session id while replacing
/// the circuit: the region's row then holds the same session under a generation
/// the retired circuit never had, and a session-only answer lets the retired
/// circuit's queued edit pass the dequeue and its queued invoice pass the flush
/// onto the replacement's feed. The generation is fresh per admission — the
/// region's `SimulationState::accept` makes one with `Uuid::new_v4()` — so it is
/// the half that always moves.
///
/// Both halves ride the three places the pin's key answers: the dequeue gate
/// ([`EstateExperienceDoor::circuit_current`]), the batch's reply coalescing
/// (whose entry is one client and not one agent) and the flush's delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EstateExperienceCircuit {
    /// The Presence session the circuit serves — the region's
    /// `CircuitExpect::session_id`, which the packet never carries:
    /// `estateexperiencedelta` (`LLClientView.cs` 11156–11164) carries the
    /// invoice, the access type and the experience and nothing else.
    pub session: Uuid,
    /// The generation the region's admission made for this circuit, which is
    /// what tells two circuits of one session apart.
    pub generation: Uuid,
}

/// The region's side of one queued estate experience request (Q720), installed
/// on the frame by [`TerrainFrame::set_experience_door`](crate::TerrainFrame::set_experience_door)
/// and asked when the frame **consumes** the request and not when the circuit
/// posted it.
///
/// The pin's worker asks three of these at dequeue (`EstateManagementModule.cs`
/// 1359–1360 for the session, then 1376 and 1376–1382 for the two rights reads)
/// and Ferroan's frame now asks them too, because the frame's request queue is a
/// queue of its own and a request can wait behind frame work long enough for all
/// three answers to move. The fourth is Ferroan's own, with no counterpart on the
/// pin: the place a posted request holds under the region's ingress bound, which
/// the pin needs no equivalent of because its `BlockingCollection` (1279) grows
/// without limit.
///
/// A frame with no door installed runs the pre-Q720 shape — every request read
/// as active, as entitled, and as holding the standing it arrived with, and no
/// place bounded. The region installs one; a test frame that wants the three pin
/// checks installs a spy.
pub trait EstateExperienceDoor: Send + Sync + 'static {
    /// The pin's `remote_client.IsActive` skip (1359–1360): `false` when the
    /// circuit that posted the request is no longer the agent's current one. The
    /// frame then discards the request silently — no branch runs, no alert, no
    /// reply and no store, exactly as the pin's `continue` leaves the rest of its
    /// batch alone.
    ///
    /// The question names the [`EstateExperienceCircuit`] and not only
    /// the agent, because the pin's question is about the **connection**:
    /// `EstateExperienceDeltaRequest` carries `public IClientAPI remote_client;`
    /// (`EstateManagementModule.cs` 1271–1277 at Pin10 `7dbaf74dd6`) and 1359
    /// tests that object, so an agent who logs out and back in inside the queue's
    /// wait meets a dead client there and a discarded request. An agent-keyed
    /// answer would say yes to the replacement and apply the old request to it.
    ///
    /// Both halves of the circuit are asked and not the session alone, because a
    /// replayed admission can preserve the Presence session id while replacing
    /// the circuit: the region's row then holds the same session under a
    /// generation the retired circuit never had, and a session-only answer would
    /// let the retired circuit's queued edit through onto its replacement.
    ///
    /// The flush asks this again before it sends a queued reply, for the same
    /// reason and from the other end: the pin's `sendExperienceLists` dictionary
    /// is keyed by that client object (1319) and `SendEstateExperienceLists`
    /// answers it (1344–1345), stamping the packet with the client's own
    /// `AgentId` and `SessionId` (`LLClientView.cs` 6571–6572), so the reply
    /// reaches the connection the request arrived on and not whichever connection
    /// answers the agent when the flush runs.
    fn circuit_current(&self, agent: Uuid, circuit: EstateExperienceCircuit) -> bool;

    /// The pin's rights recheck (1376–1382), read now and not when the packet
    /// arrived: `Some(text)` is the alert the pin sends before its `continue`,
    /// and `None` the requester who still holds the rights. The text is the
    /// region's because the sentence is the region's own constant and this
    /// crate holds no copy of it.
    ///
    /// The frame asks only where the gate's payload carries no alert of its
    /// own. The gate asks the same question at ingress and raises the same
    /// sentence there, so a request that failed both would send it twice where
    /// the pin sends it once.
    fn lost_rights_alert(&self, agent: Uuid) -> Option<&'static str>;

    /// `bool isadmin = Scene.Permissions.IsAdministrator(agentID);` (1376), read
    /// at consumption and not only at ingress (Q720).
    ///
    /// [`EstateFanOut::is_admin`] is computed once, where the circuit answers the
    /// packet, and the verdict copies it and the region's worker filters every
    /// estate it walks with the copy — the pin's 1400. The pin does not do that:
    /// it reads the flag at dequeue and filters with the value it read there, so
    /// a requester who lost the flag inside the idle interval but still manages
    /// this estate stops walking as an administrator and walks only the estates
    /// they manage or own. The frame re-asks here and writes the answer over the
    /// copy before it builds the verdict.
    ///
    /// It is the same predicate the gate asked at ingress and not a second one,
    /// so the two reads differ only in when they were asked. A frame with no door
    /// installed never asks and keeps the flag the gate computed, which is the
    /// pre-Q720 shape this trait's document names.
    fn is_administrator(&self, agent: Uuid) -> bool;

    /// One posted request has been answered, whatever the answer was, and the
    /// region may spend another place on the next packet. The frame calls this
    /// on every path through the arm, the two discards included: a place spent
    /// by a request the pin throws away is a place the next viewer's edit
    /// waits for.
    fn request_settled(&self);
}

/// The gate-side facts the pin's fan-out build loop carries (Q719): bits 1
/// and 2 of the estate access type (`doOtherEstates`, 920) ask the worker to
/// apply the same change to every other estate the owner holds, and the build
/// loop (936–956) reads three things the gate is the one to answer — the
/// requester's administrator fold (927, `Scene.Permissions.IsAdministrator(
/// agentID)`), the target every branch acts on, and whether each manager arm
/// ran past the refusals that precede its loop. The worker re-reads every
/// estate's own standing from the store where the pin re-reads it from
/// `LoadEstateSettings` (946–949); these facts are what the pin's flush-time
/// rechecks (951–952, 1101–1102, 1183–1184, 1228–1229, 1250–1251) read from
/// the loaded settings, and the two manager flags are the gate's half of the
/// owner-only gate's answer.
#[derive(Clone, Debug, PartialEq)]
pub struct EstateFanOut {
    /// The requesting agent (`remote_client.AgentId`, 925) — the
    /// administrator fold's subject at 927 and the ban row's `BanningUserID`
    /// (1113, 1129).
    pub agent: Uuid,
    /// The target user — parameter 2, the one `user` every branch adds or
    /// removes; the fan-out's per-estate standing filters read the agent
    /// against each estate's owner and managers, and this is the id the list
    /// ops act on. The manager-only delta carries no list payload of its own
    /// to take it from, which is why it rides here.
    ///
    /// Q720's experience delta puts the same field to the same use with a
    /// different kind of id: parameter 2 there is the **experience**
    /// (`EstateManagementModule.cs` 1364), and the list ops the worker's
    /// per-estate loops run (1427, 1448, 1480, 1501, 1536, 1557) act on it. The
    /// standing filters are unchanged and still read `agent`, never `target`.
    pub target: Uuid,
    /// `isadmin` (927): `Scene.Permissions.IsAdministrator(agentID)` as the
    /// gate's permissions world answers it — the same fold the ban branch's
    /// target read (1068) takes, the pin calling the one function at both —
    /// and the first arm of every fan-out filter (`!isadmin &&
    /// IsEstateManagerOrOwner(agentID)`, 951–952 and the loop rechecks). Q720's
    /// worker takes the same read at 1376 and filters the same way at 1400.
    pub is_admin: bool,
    /// Whether the manager add (1212) ran past the owner-only gate
    /// (1206–1210) and this estate's cap (1214–1222), so its fan-out loop
    /// (1224–1235) runs. The loop's own per-estate filter is
    /// `IsEstateOwner(agentID)` (1228–1229 — the pin's "redundante check?"
    /// comment) and its cap a silent `continue` (1230–1231), both the
    /// worker's to re-read from the store.
    ///
    /// The access worker's alone: Q720's experience worker has no manager bits
    /// and no owner-only gate, so an experience delta's facts carry both flags
    /// false and [`crate::estate_fanout`]'s experience walk never reads them.
    pub manager_add: bool,
    /// Whether the manager remove (1244) ran past the owner-only gate, so
    /// its fan-out loop (1246–1256) runs with the same owner filter
    /// (1250–1251). No cap precedes the loop: the remove arm has none.
    ///
    /// The access worker's alone, as [`manager_add`] is.
    pub manager_remove: bool,
}

/// What the frame's `EstateAccessDelta` arm answers the caller with (Q719):
/// everything the region's fan-out worker needs to apply the delta to the
/// owner's other estates, and nothing the worker can re-read for itself. The
/// gate's facts ride in [`EstateFanOut`]; the six branch flags reduce the
/// three branches' [`EstateBranchSends::ran_add`] and
/// [`EstateBranchSends::ran_remove`] — which arm the pin's fan-out loop would
/// run for, past the refusals the pin places before the loop — and the last
/// three fields are the reads the pin takes at request time (922–923, 938)
/// that the worker's store walk cannot answer: this estate's id, which the
/// build loop skips (942–943); the estate owner, whose estates the loop walks
/// (938–939, `GetEstatesByOwner`); and the stamp the ban rows carry (1114,
/// 1130 — `Util.UnixTimeSinceEpoch()`), which the frame reads through its
/// wall-clock seam once per delta so a replay pins the instant (Q510's
/// `wall_override`, Q724's `CovenantWriteJob` stamp precedent), the pin
/// reading its own clock per row.
#[derive(Clone, Debug, PartialEq)]
pub struct EstateDeltaVerdict {
    /// The gate's fan-out facts, `None` when the request carried neither bit
    /// 1 nor bit 2 — the pin's `doOtherEstates` false (920), where the change
    /// touches this estate alone and the worker has nothing to walk.
    pub fan_out: Option<EstateFanOut>,
    /// The allow add's fan-out loop would run (972–984): bit 4 and this
    /// estate's access list not full.
    pub access_add: bool,
    /// The allow remove's loop would run (997–1006): bit 8, which has no
    /// refusal.
    pub access_remove: bool,
    /// The group add's loop would run (1027–1038): bit 16 and this estate's
    /// group list not full.
    pub group_add: bool,
    /// The group remove's loop would run (1049–1058): bit 32.
    pub group_remove: bool,
    /// The ban add's loop would run (1097–1121): bit 64 and none of the
    /// administrator (1068–1072), full-list (1073–1080) or duplicate
    /// (1083–1095) refusals fired.
    pub ban_add: bool,
    /// The ban remove's loop would run (1179–1188): bit 128 and this estate's
    /// ban list held a row for the target (1177).
    pub ban_remove: bool,
    /// This estate's id — `(int)thisSettings.EstateID` (923), the id the
    /// build loop skips (942–943). Read at commit time from the live model,
    /// as the pin reads it before the loop.
    pub estate_id: u32,
    /// The estate owner — `Scene.RegionInfo.EstateSettings.EstateOwner`
    /// (938), whose estates `GetEstatesByOwner` (939) walks. The owner drop
    /// (816–817) guards the target, not this read.
    pub owner: Uuid,
    /// The instant the ban rows are stamped with, `Util.UnixTimeSinceEpoch()`
    /// (1114, 1130) through the frame's wall-clock seam — one reading for the
    /// delta, where the pin reads the clock per row; under the replay's
    /// injected instant the two agree, and on the host clock no wire-visible
    /// surface carries the difference (the ban list packet is UUIDs only).
    pub now: i32,
}

/// The frame's answer for one `estateexperiencedelta` (Q720): the sibling of
/// [`EstateDeltaVerdict`], carrying the gate's fan-out facts and the six
/// branches' flags with this estate's id and owner for the region's fan-out
/// worker to walk (1384–1405 and each add branch's loop at 1419–1430,
/// 1472–1483, 1528–1539, each remove's at 1442–1451, 1495–1504, 1551–1560).
///
/// It is a separate type and not six more flags on the access verdict because
/// the two deltas belong to the pin's two workers (1312 and the access
/// worker's own), the two carry different `EstateFanOut` facts — an experience
/// delta has no owner-only gate and so no manager flags — and the region's
/// fan-out queue holds one job per delta. There is no `now` field: the stamp
/// the access verdict carries is the ban row's (1114, 1130), and an Experience
/// list holds ids and no timestamps.
#[derive(Clone, Debug, PartialEq)]
pub struct EstateExperienceVerdict {
    /// The gate's fan-out facts, `None` when the request carried neither bit 1
    /// nor bit 2 — the pin's `doOtherEstates` false (1369).
    pub fan_out: Option<EstateFanOut>,
    /// The key add's loop would run (1419–1430): bit 4 and this estate's key
    /// list not full (1409).
    pub key_add: bool,
    /// The key remove's loop would run (1442–1451): bit 8, which has no
    /// refusal.
    pub key_remove: bool,
    /// The allowed add's loop would run (1472–1483): bit 16 and this estate's
    /// allowed list not full (1462).
    pub allowed_add: bool,
    /// The allowed remove's loop would run (1495–1504): bit 32.
    pub allowed_remove: bool,
    /// The blocked add's loop would run (1528–1539): bit 64 and this estate's
    /// blocked list not full (1518, the allowed cap).
    pub blocked_add: bool,
    /// The blocked remove's loop would run (1551–1560): bit 128.
    pub blocked_remove: bool,
    /// This estate's id — `(int)thisSettings.EstateID` (1372), the id the build
    /// loop skips (1391–1392). Read at commit time from the live model, as the
    /// pin reads it before the loop.
    pub estate_id: u32,
    /// The estate owner — `Scene.RegionInfo.EstateSettings.EstateOwner` (1387),
    /// whose estates `GetEstatesByOwner` (1388) walks.
    pub owner: Uuid,
}

/// A refused estate request, a missing settings row, or a store read that
/// cannot be used. `Database` keeps the driver message.
#[derive(Debug, thiserror::Error)]
pub enum EstateError {
    /// Estate id 0, an id past `i32::MAX`, a backend this call does not open,
    /// or a link that wrote no row.
    #[error("the estate store refused the request")]
    Refused,
    /// SQLite and PostgreSQL update a settings row and do not insert one.
    /// The lists for that id were still replaced.
    #[error("no row")]
    Missing,
    #[error("estate store database error: {0}")]
    Database(#[source] sqlx::Error),
    #[error("estate store cell {table}.{column} is not usable")]
    BadCell {
        table: &'static str,
        column: &'static str,
    },
    #[error("estate store exceeded {0}")]
    Limit(&'static str),
}

/// `None` when the file is absent or this region has no `estate_map` row.
/// A string that is not a SQLite file is [`EstateError::Refused`].
/// A pool that will not open, including a missing `EstateStore` or a version
/// mismatch, is [`EstateError::Database`] and keeps the driver message.
pub async fn open_estate(
    connection: &str,
    region: Uuid,
) -> Result<Option<EstateAccess>, EstateError> {
    let path = ferroan_db::sqlite_filename(connection).map_err(|_| EstateError::Refused)?;
    if !path.exists() {
        return Ok(None);
    }
    // `InvalidArgument` prints its string as itself, so the driver text stays.
    let pool = Pool::open(Backend::Sqlite, connection, &["EstateStore"])
        .await
        .map_err(|error| EstateError::Database(sqlx::Error::InvalidArgument(error.to_string())))?;
    let result = read_estate(&pool, region).await;
    pool.close().await;
    result
}

/// [`open_estate`] for the configured provider. A missing SQLite file is
/// `None`. A missing MySQL or PostgreSQL row is `None` and is not created.
pub async fn open_estate_on(
    connection: &str,
    kind: ObjectStoreKind,
    region: Uuid,
) -> Result<Option<EstateAccess>, EstateError> {
    if kind == ObjectStoreKind::Sqlite {
        return open_estate(connection, region).await;
    }
    let backend = match kind {
        ObjectStoreKind::Mysql => Backend::Mysql,
        ObjectStoreKind::Postgres => Backend::Postgres,
        ObjectStoreKind::Sqlite => Backend::Sqlite,
    };
    let pool = Pool::open(backend, connection, &["EstateStore"])
        .await
        .map_err(|error| EstateError::Database(sqlx::Error::InvalidArgument(error.to_string())))?;
    let result = read_remote_estate(&pool, kind, region).await;
    pool.close().await;
    result
}

/// [`crate::estate_store::load_estate`] for the configured provider: the full
/// estate row, which is what the `RegionInfo` packet reads, beside the four
/// access columns [`open_estate_on`] returns. The `None` cases are the same —
/// a missing SQLite file, and a MySQL or PostgreSQL store with no row for this
/// region, which is not created.
///
/// Every list this row carries is already bounded inside
/// [`crate::estate_store::load_estate`], which this makes reachable at startup
/// for the first time: each of the seven list queries runs with
/// `LIMIT LIST_FETCH` (4097, one past the cap), the loaded row is checked
/// against `LIST_ROWS` (4096) and the text cells against `TEXT_BYTES`, and a
/// list or a cell past its cap reports `estate.list-rows` or
/// `estate.text-bytes` through ferroan-diag and answers [`EstateError::Limit`].
/// Both ids have a [docs/LIMITS.md](../../../docs/LIMITS.md) row. Startup
/// treats that error as "no estate row", warns, and keeps the C# fresh
/// `EstateSettings` defaults, so a store whose lists are past the cap
/// starts the region rather than refusing it.
pub async fn open_stored_estate_on(
    connection: &str,
    kind: ObjectStoreKind,
    region: Uuid,
) -> Result<Option<StoredEstate>, EstateError> {
    if kind == ObjectStoreKind::Sqlite {
        let path = ferroan_db::sqlite_filename(connection).map_err(|_| EstateError::Refused)?;
        if !path.exists() {
            return Ok(None);
        }
    }
    let backend = match kind {
        ObjectStoreKind::Mysql => Backend::Mysql,
        ObjectStoreKind::Postgres => Backend::Postgres,
        ObjectStoreKind::Sqlite => Backend::Sqlite,
    };
    let pool = Pool::open(backend, connection, &["EstateStore"])
        .await
        .map_err(|error| EstateError::Database(sqlx::Error::InvalidArgument(error.to_string())))?;
    let result = load_estate(&pool, region).await;
    pool.close().await;
    result
}

/// The pool the remote-admin create row keeps open (P5.75, Q689): the one
/// `None` case the read paths treat as "no store" — a SQLite file that is not
/// on disk — and the opened pool otherwise. A connection string that
/// `sqlite_filename` refuses is [`EstateError::Refused`] here as on the read
/// path, and a store that will not open, or is not at the pinned
/// `EstateStore` migration, is `Err` with the driver's message; the caller
/// decides what that means for the listener (docs/found/Q689.md records the
/// decision). The caller holds the pool for the life of the process instead of
/// closing it after one read, because `CreateNewEstate`, `StoreEstateSettings`
/// and `LinkRegion` each run per create call.
pub async fn open_create_pool(
    connection: &str,
    kind: ObjectStoreKind,
) -> Result<Option<Pool>, EstateError> {
    if kind == ObjectStoreKind::Sqlite {
        let path = ferroan_db::sqlite_filename(connection).map_err(|_| EstateError::Refused)?;
        if !path.exists() {
            return Ok(None);
        }
    }
    let backend = match kind {
        ObjectStoreKind::Mysql => Backend::Mysql,
        ObjectStoreKind::Postgres => Backend::Postgres,
        ObjectStoreKind::Sqlite => Backend::Sqlite,
    };
    let pool = Pool::open(backend, connection, &["EstateStore"])
        .await
        .map_err(|error| EstateError::Database(sqlx::Error::InvalidArgument(error.to_string())))?;
    Ok(Some(pool))
}

async fn read_remote_estate(
    pool: &Pool,
    kind: ObjectStoreKind,
    region: Uuid,
) -> Result<Option<EstateAccess>, EstateError> {
    let failed = EstateError::Database;
    let limit = i64::try_from(MAX_ESTATE_MANAGERS).unwrap_or(i64::MAX);
    if kind == ObjectStoreKind::Mysql {
        let mysql = pool.mysql().ok_or(EstateError::Refused)?;
        let Some(row) = sqlx::query(MYSQL_ESTATE_SQL)
            .bind(region.as_hyphenated().to_string())
            .fetch_optional(mysql)
            .await
            .map_err(failed)?
        else {
            return Ok(None);
        };
        let Some(estate_id) = estate_id(&row)? else {
            return Ok(None);
        };
        let managers = sqlx::query(MYSQL_MANAGERS_SQL)
            .bind(estate_id)
            .bind(limit)
            .fetch_all(mysql)
            .await
            .map_err(failed)?;
        return access_from(&row, &managers);
    }
    let postgres = pool.postgres().ok_or(EstateError::Refused)?;
    let Some(row) = sqlx::query(POSTGRES_ESTATE_SQL)
        .bind(region)
        .fetch_optional(postgres)
        .await
        .map_err(failed)?
    else {
        return Ok(None);
    };
    let Some(estate_id) = estate_id(&row)? else {
        return Ok(None);
    };
    let estate_id = i32::try_from(estate_id).map_err(|_| EstateError::Refused)?;
    let managers = sqlx::query(POSTGRES_MANAGERS_SQL)
        .bind(estate_id)
        .bind(limit)
        .fetch_all(postgres)
        .await
        .map_err(failed)?;
    access_from(&row, &managers)
}

fn estate_id(row: &impl CellRow) -> Result<Option<i64>, EstateError> {
    Ok(
        match row
            .read_cell("EstateID")
            .map_err(|_| EstateError::BadCell {
                table: "estate_settings",
                column: "EstateID",
            })? {
            Cell::Int(value) if value > 0 => Some(value),
            _ => None,
        },
    )
}

fn access_from<R: CellRow, M: CellRow>(
    row: &R,
    managers: &[M],
) -> Result<Option<EstateAccess>, EstateError> {
    let mut ids = Vec::new();
    for manager in managers {
        let Some(id) = manager_id(manager)? else {
            continue;
        };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(Some(EstateAccess {
        owner: estate_owner(row)?,
        managers: ids,
        tax_free: estate_flag(row, "TaxFree")?,
        allow_environment_override: estate_flag(row, "AllowEnviromentOverride")?,
        allow_landmark: estate_flag(row, "AllowLandmark")?,
        allow_set_home: estate_flag(row, "AllowSetHome")?,
        allow_voice: estate_flag(row, "AllowVoice")?,
        block_dwell: estate_flag(row, "BlockDwell")?,
        reset_home_on_teleport: estate_flag(row, "ResetHomeOnTeleport")?,
        deny_minors: estate_flag(row, "DenyMinors")?,
        deny_anonymous: estate_flag(row, "DenyAnonymous")?,
    }))
}

const MYSQL_ESTATE_SQL: &str = "SELECT estate_settings.EstateID AS EstateID, estate_settings.EstateOwner AS EstateOwner, estate_settings.TaxFree AS TaxFree, estate_settings.AllowEnviromentOverride AS AllowEnviromentOverride, estate_settings.DenyMinors AS DenyMinors, estate_settings.DenyAnonymous AS DenyAnonymous, estate_settings.AllowLandmark AS AllowLandmark, estate_settings.AllowSetHome AS AllowSetHome, estate_settings.AllowVoice AS AllowVoice, estate_settings.BlockDwell AS BlockDwell, estate_settings.ResetHomeOnTeleport AS ResetHomeOnTeleport FROM estate_map LEFT JOIN estate_settings ON estate_map.EstateID = estate_settings.EstateID WHERE estate_settings.EstateID IS NOT NULL AND RegionID = ? LIMIT 1";

const POSTGRES_ESTATE_SQL: &str = "SELECT estate_settings.\"EstateID\" AS \"EstateID\", estate_settings.\"EstateOwner\" AS \"EstateOwner\", estate_settings.\"TaxFree\" AS \"TaxFree\", estate_settings.\"AllowEnviromentOverride\" AS \"AllowEnviromentOverride\", estate_settings.\"DenyMinors\" AS \"DenyMinors\", estate_settings.\"DenyAnonymous\" AS \"DenyAnonymous\", estate_settings.\"AllowLandmark\" AS \"AllowLandmark\", estate_settings.\"AllowSetHome\" AS \"AllowSetHome\", estate_settings.\"AllowVoice\" AS \"AllowVoice\", estate_settings.\"BlockDwell\" AS \"BlockDwell\", estate_settings.\"ResetHomeOnTeleport\" AS \"ResetHomeOnTeleport\" FROM estate_map LEFT JOIN estate_settings ON estate_map.\"EstateID\" = estate_settings.\"EstateID\" WHERE estate_settings.\"EstateID\" IS NOT NULL AND estate_map.\"RegionID\" = $1 LIMIT 1";

const MYSQL_MANAGERS_SQL: &str =
    "SELECT uuid FROM estate_managers WHERE EstateID = ? ORDER BY uuid LIMIT ?";

const POSTGRES_MANAGERS_SQL: &str =
    "SELECT uuid FROM estate_managers WHERE \"EstateID\" = $1 ORDER BY uuid LIMIT $2";

fn estate_owner(row: &impl CellRow) -> Result<Option<Uuid>, EstateError> {
    match row
        .read_cell("EstateOwner")
        .map_err(|_| EstateError::BadCell {
            table: "estate_settings",
            column: "EstateOwner",
        })? {
        Cell::Text(text) => Ok(parse_agent(&text)),
        Cell::Null => Ok(None),
        _ => Err(EstateError::BadCell {
            table: "estate_settings",
            column: "EstateOwner",
        }),
    }
}

fn estate_flag(row: &impl CellRow, name: &'static str) -> Result<bool, EstateError> {
    match row.read_cell(name).map_err(|_| EstateError::BadCell {
        table: "estate_settings",
        column: name,
    })? {
        Cell::Bool(value) => Ok(value),
        Cell::Int(value) => Ok(value != 0),
        Cell::Text(text) if text == "1" || text.eq_ignore_ascii_case("true") => Ok(true),
        Cell::Text(text) if text == "0" || text.eq_ignore_ascii_case("false") => Ok(false),
        Cell::Null => Ok(false),
        _ => Err(EstateError::BadCell {
            table: "estate_settings",
            column: name,
        }),
    }
}

fn manager_id(row: &impl CellRow) -> Result<Option<Uuid>, EstateError> {
    match row.read_cell("uuid").map_err(|_| EstateError::BadCell {
        table: "estate_managers",
        column: "uuid",
    })? {
        Cell::Text(text) => Ok(parse_agent(&text)),
        Cell::Null => Ok(None),
        _ => Ok(None),
    }
}

/// The `estate_settings` columns `read_estate` maps: the owner, tax-free, the
/// environment override, the two estate deny flags, and the five flags
/// `GetRegionFlags` reads.
type EstateSettingsRow = (String, i64, i64, i64, i64, i64, i64, i64, i64, i64);

async fn read_estate(pool: &Pool, region: Uuid) -> Result<Option<EstateAccess>, EstateError> {
    let Some(sqlite) = pool.sqlite() else {
        return Err(EstateError::Refused);
    };
    let estate: Option<(i64,)> =
        sqlx::query_as("SELECT EstateID FROM estate_map WHERE lower(RegionID) = ?1 LIMIT 1")
            .bind(region.as_hyphenated().to_string())
            .fetch_optional(sqlite)
            .await
            .map_err(EstateError::Database)?;
    let Some((estate,)) = estate else {
        return Ok(None);
    };
    let settings: Option<EstateSettingsRow> = sqlx::query_as(
        "SELECT EstateOwner, TaxFree, AllowEnviromentOverride, DenyMinors, DenyAnonymous, \
         AllowLandmark, AllowSetHome, AllowVoice, BlockDwell, ResetHomeOnTeleport FROM estate_settings \
         WHERE EstateID = ?1 LIMIT 1",
    )
    .bind(estate)
    .fetch_optional(sqlite)
    .await
    .map_err(EstateError::Database)?;
    // The pin's `DoLoad` (`SQLiteEstateData.cs` 108–163) starts from a fresh
    // `EstateSettings` and fills the row over it, returning that object even
    // when its join reads no row. A missing settings row therefore leaves the
    // flags at the fresh defaults, not at false.
    let (
        owner,
        tax_free,
        allow_environment_override,
        deny_minors,
        deny_anonymous,
        allow_landmark,
        allow_set_home,
        allow_voice,
        block_dwell,
        reset_home_on_teleport,
    ) = match settings {
        Some((
            text,
            tax,
            environment,
            minors,
            anonymous,
            landmark,
            set_home,
            voice,
            dwell,
            reset,
        )) => (
            parse_agent(&text),
            tax != 0,
            environment != 0,
            minors != 0,
            anonymous != 0,
            landmark != 0,
            set_home != 0,
            voice != 0,
            dwell != 0,
            reset != 0,
        ),
        None => (
            None, false, false, false, false, true, true, true, false, false,
        ),
    };
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT uuid FROM estate_managers WHERE EstateID = ?1 ORDER BY uuid LIMIT ?2",
    )
    .bind(estate)
    .bind(i64::try_from(MAX_ESTATE_MANAGERS).unwrap_or(i64::MAX))
    .fetch_all(sqlite)
    .await
    .map_err(EstateError::Database)?;
    let mut managers = Vec::new();
    for (text,) in rows {
        let Some(id) = parse_agent(&text) else {
            continue;
        };
        if !managers.contains(&id) {
            managers.push(id);
        }
    }
    Ok(Some(EstateAccess {
        owner,
        managers,
        tax_free,
        allow_environment_override,
        allow_landmark,
        allow_set_home,
        allow_voice,
        block_dwell,
        reset_home_on_teleport,
        deny_minors,
        deny_anonymous,
    }))
}

fn parse_agent(text: &str) -> Option<Uuid> {
    let id = text.trim().parse::<Uuid>().ok()?;
    (!id.is_nil()).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn empty_store(path: &std::path::Path) {
        let url = format!("sqlite://{}?mode=rwc", path.display());
        let pool = sqlx::SqlitePool::connect(&url).await.unwrap();
        for statement in [
            "CREATE TABLE migrations (name TEXT, version INTEGER)",
            "INSERT INTO migrations (name, version) VALUES ('migrations', 1)",
            "INSERT INTO migrations (name, version) VALUES ('EstateStore', 13)",
            "CREATE TABLE estate_map (RegionID TEXT, EstateID INTEGER)",
            "CREATE TABLE estate_settings (EstateID INTEGER PRIMARY KEY, EstateOwner TEXT, TaxFree INTEGER NOT NULL DEFAULT 0, AllowEnviromentOverride INTEGER NOT NULL DEFAULT 0, DenyMinors INTEGER NOT NULL DEFAULT 0, DenyAnonymous INTEGER NOT NULL DEFAULT 0, AllowLandmark INTEGER NOT NULL DEFAULT 0, AllowSetHome INTEGER NOT NULL DEFAULT 0, AllowVoice INTEGER NOT NULL DEFAULT 0, BlockDwell INTEGER NOT NULL DEFAULT 0, ResetHomeOnTeleport INTEGER NOT NULL DEFAULT 0)",
            "CREATE TABLE estate_managers (EstateID INTEGER, uuid TEXT)",
        ] {
            sqlx::query(statement).execute(&pool).await.unwrap();
        }
        ferroan_db::close_sqlx_pool(&pool).await;
    }

    #[tokio::test]
    async fn a_missing_file_has_no_estate() {
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-missing");
        let path = dir.path().join("missing.db");
        let connection = format!("Data Source={};Version=3", path.display());
        let access = open_estate(&connection, Uuid::from_u128(1)).await.unwrap();
        assert!(access.is_none());
    }

    #[tokio::test]
    async fn a_pool_that_will_not_open_keeps_the_driver_message() {
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-refused");
        let connection = format!("Data Source={};Version=3", dir.path().display());
        let error = open_estate(&connection, Uuid::from_u128(1))
            .await
            .unwrap_err();
        let text = error.to_string();
        assert!(matches!(error, EstateError::Database(_)));
        assert!(text.starts_with("estate store database error: "));
        assert!(text.len() > "estate store database error: ".len());
    }

    /// The create row's pool opener (`open_create_pool`, the wiring's call):
    /// the faces the create flow's store question rests on — a SQLite file
    /// that is not on disk answers `None`, a connection string the filename
    /// reader refuses answers `Refused`, a store that will not open or is not
    /// at the `EstateStore` migration answers `Err` with the driver's message
    /// inside, and a store at the migration hands its pool back.
    #[tokio::test]
    async fn the_create_opener_answers_the_faces_the_wiring_reads() {
        // None: the file is not on disk.
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-create-none");
        let connection = format!(
            "Data Source={};Version=3",
            dir.path().join("absent.db").display()
        );
        let opened = open_create_pool(&connection, ObjectStoreKind::Sqlite)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(opened.is_none());

        // Refused: the filename reader does not take the string.
        let error = open_create_pool("Server=127.0.0.1;Database=nope", ObjectStoreKind::Sqlite)
            .await
            .unwrap_err();
        assert!(matches!(error, EstateError::Refused));

        // Err: the file exists but holds no store at the migration.
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-create-unmigrated");
        let path = dir.path().join("empty.db");
        std::fs::write(&path, []).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let error = open_create_pool(&connection, ObjectStoreKind::Sqlite)
            .await
            .unwrap_err();
        assert!(matches!(error, EstateError::Database(_)));
        let text = error.to_string();
        assert!(text.starts_with("estate store database error: "));
        assert!(text.len() > "estate store database error: ".len());

        // The opened face: a store at the migration hands the pool back.
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-create-open");
        let path = dir.path().join("estate.db");
        empty_store(&path).await;
        let connection = format!("Data Source={};Version=3", path.display());
        let pool = open_create_pool(&connection, ObjectStoreKind::Sqlite)
            .await
            .unwrap_or_else(|error| panic!("{error}"))
            .expect("a store at the migration opens");
        pool.close().await;
    }

    #[tokio::test]
    async fn owner_and_managers_come_from_the_region_row() {
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-row");
        let path = dir.path().join("estate.db");
        empty_store(&path).await;
        let region = Uuid::from_u128(0x0e57_a7e0_0000_4000_8000_0000_0000_0001);
        let owner = Uuid::from_u128(0x0e57_a7e0_0000_4000_8000_0000_0000_0002);
        let manager = Uuid::from_u128(0x0e57_a7e0_0000_4000_8000_0000_0000_0003);
        let url = format!("sqlite://{}?mode=rwc", path.display());
        let pool = sqlx::SqlitePool::connect(&url).await.unwrap();
        sqlx::query("INSERT INTO estate_map (RegionID, EstateID) VALUES (?1, 7)")
            .bind(region.as_hyphenated().to_string().to_ascii_uppercase())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO estate_settings (EstateID, EstateOwner, TaxFree, AllowEnviromentOverride, \
             DenyMinors, DenyAnonymous, AllowLandmark, AllowSetHome, AllowVoice, BlockDwell, \
             ResetHomeOnTeleport) VALUES (7, ?1, 1, 1, 1, 0, 0, 1, 0, 1, 0)",
        )
        .bind(owner.as_hyphenated().to_string())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO estate_managers (EstateID, uuid) VALUES (7, ?1)")
            .bind(manager.as_hyphenated().to_string())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO estate_managers (EstateID, uuid) VALUES (7, ?1)")
            .bind(manager.as_hyphenated().to_string())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO estate_managers (EstateID, uuid) VALUES (7, 'not-a-uuid')")
            .execute(&pool)
            .await
            .unwrap();
        ferroan_db::close_sqlx_pool(&pool).await;
        let connection = format!("Data Source={};Version=3", path.display());
        let access = open_estate(&connection, region).await.unwrap().unwrap();
        assert_eq!(access.owner, Some(owner));
        assert_eq!(access.managers, vec![manager]);
        assert!(access.tax_free);
        assert!(access.allow_environment_override);
        // The columns `EstateManagementModule.GetRegionFlags` reads, each at a
        // value its neighbours do not share, so a wrong column read is caught.
        assert!(!access.allow_landmark);
        assert!(access.allow_set_home);
        assert!(!access.allow_voice);
        assert!(access.block_dwell);
        assert!(!access.reset_home_on_teleport);
        assert!(access.deny_minors);
        assert!(!access.deny_anonymous);
        assert!(
            open_estate(&connection, Uuid::from_u128(9))
                .await
                .unwrap()
                .is_none()
        );
    }

    /// The estate module's word from a stored row: the flags above map to
    /// their `OpenMetaverse.RegionFlags` bits. With no settings row the fresh
    /// region defaults contribute `AllowParcelChanges` (26) from
    /// `AllowLandJoinDivide`; `TaxFree` is not a bit this method reads.
    #[test]
    fn the_stored_row_maps_to_the_estate_word_bits() {
        let estate = EstateAccess {
            owner: None,
            managers: Vec::new(),
            tax_free: true,
            allow_environment_override: true,
            allow_landmark: false,
            allow_set_home: true,
            allow_voice: false,
            block_dwell: true,
            reset_home_on_teleport: false,
            deny_minors: false,
            deny_anonymous: false,
        };
        let flags = estate_region_flags(None, Some(&estate));
        assert_eq!(flags, (1 << 2) | (1 << 9) | (1 << 18) | (1 << 26));
    }

    /// A fresh region: the pin's `RegionInfo` getters create default settings,
    /// and the word is `AllowLandmark`, `AllowSetHome`, `AllowParcelChanges`
    /// (from `AllowLandJoinDivide`) and `AllowVoice` — 0x14000006, which the
    /// oracle records for the fresh pair.
    #[test]
    fn a_fresh_pair_is_the_four_default_bits() {
        assert_eq!(estate_region_flags(None, None), 0x1400_0006);
    }

    /// The handshake word's extra bits are not the estate method's: a stored
    /// estate that clears `AllowVoice` and sets `ResetHomeOnTeleport` and
    /// `BlockDwell` moves those bits and leaves `ExternallyVisible`,
    /// `AllowDirectTeleport` and `AllowParcelAccessOverride` clear, however
    /// the handshake word was built.
    #[test]
    fn the_estate_word_does_not_carry_the_handshake_bits() {
        let estate = EstateAccess {
            owner: None,
            managers: Vec::new(),
            tax_free: false,
            allow_environment_override: false,
            allow_landmark: true,
            allow_set_home: true,
            allow_voice: false,
            block_dwell: true,
            reset_home_on_teleport: true,
            deny_minors: false,
            deny_anonymous: false,
        };
        let flags = estate_region_flags(None, Some(&estate));
        assert_eq!(flags & (1 << 5), 0, "AllowParcelAccessOverride");
        assert_eq!(flags & (1 << 15), 0, "ExternallyVisible");
        assert_eq!(flags & (1 << 20), 0, "AllowDirectTeleport");
        assert_eq!(flags & (1 << 3), 1 << 3, "ResetHomeOnTeleport");
        assert_eq!(flags & (1 << 18), 1 << 18, "BlockDwell");
        assert_eq!(flags & (1 << 28), 0, "AllowVoice");
        // The four deny bits and SunFixed stay clear: the method never sets
        // them (TB152, D108).
        assert_eq!(
            flags & ((1 << 23) | (1 << 24) | (1 << 25) | (1 << 30) | (1 << 4)),
            0
        );
    }

    fn script_stats_fixture(name: &str) -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/script-stats")
            .join(name);
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// The region settings a recorded case names, with the pin's fresh defaults
    /// for the flags it does not name (`RegionSettings.cs` 134–470: only
    /// `AllowLandResell` and `AllowLandJoinDivide` default true). The fields
    /// the word does not read carry fixed values.
    fn case_settings(json: &serde_json::Value) -> RegionSettings {
        let flag = |name: &str, default: bool| {
            json.get(name)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(default)
        };
        RegionSettings {
            region_id: Uuid::nil(),
            block_terraform: flag("block_terraform", false),
            block_fly: flag("block_fly", false),
            allow_damage: flag("allow_damage", false),
            restrict_pushing: flag("restrict_pushing", false),
            allow_land_resell: flag("allow_land_resell", true),
            allow_land_join_divide: flag("allow_land_join_divide", true),
            block_show_in_search: flag("block_show_in_search", false),
            agent_limit: 40,
            object_bonus: 1.0,
            maturity: 0,
            disable_scripts: flag("disable_scripts", false),
            disable_collisions: flag("disable_collisions", false),
            disable_physics: flag("disable_physics", false),
            terrain_textures: [Uuid::nil(); 4],
            terrain_pbr: [Uuid::nil(); 4],
            terrain_start_heights: [10.0; 4],
            terrain_height_ranges: [60.0; 4],
            water_height: 20.0,
            terrain_raise_limit: 100.0,
            terrain_lower_limit: -100.0,
            use_estate_sun: true,
            sandbox: flag("sandbox", false),
            sun_vector: [0.0; 3],
            fixed_sun: false,
            sun_position: 0.0,
            covenant: Uuid::nil(),
            covenant_datetime: 0,
            map_tile_id: Uuid::nil(),
            telehub_object: Uuid::nil(),
            parcel_tile_id: Uuid::nil(),
            god_block_search: flag("god_block_search", false),
            casino: flag("casino", false),
            cache_id: None,
            loaded_creation_datetime: 0,
            loaded_creation_id: String::new(),
            spawn_points: Vec::new(),
        }
    }

    /// The estate settings a recorded case names, with the pin's fresh
    /// defaults for the flags it does not name (`EstateSettings.cs` 59–247:
    /// `AllowLandmark`, `AllowSetHome` and `AllowVoice` default true).
    fn case_estate(json: &serde_json::Value) -> EstateAccess {
        let flag = |name: &str, default: bool| {
            json.get(name)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(default)
        };
        EstateAccess {
            owner: None,
            managers: Vec::new(),
            tax_free: flag("tax_free", false),
            allow_environment_override: flag("allow_environment_override", false),
            allow_landmark: flag("allow_landmark", true),
            allow_set_home: flag("allow_set_home", true),
            allow_voice: flag("allow_voice", true),
            block_dwell: flag("block_dwell", false),
            reset_home_on_teleport: flag("reset_home_on_teleport", false),
            deny_minors: flag("deny_minors", false),
            deny_anonymous: flag("deny_anonymous", false),
        }
    }

    /// The word the pinned `EstateManagementModule.GetRegionFlags` computed
    /// for each recorded settings pair, against the oracle's recording
    /// (`fixtures/script-stats`, whose `estate-fresh` and `estate-stored`
    /// cases run the method on a fresh pair and on one with every flag the
    /// method reads flipped away from its default). The expectation is the
    /// recording's and the value is this crate's function's, so a wrong bit,
    /// a wrong fresh default or a dropped flag fails here.
    #[test]
    fn the_estate_word_matches_the_oracle_recording() {
        let cases = script_stats_fixture("cases.json");
        let literals = script_stats_fixture("literals.json");
        let cases = cases.as_array().unwrap();
        let rows = literals["cases"].as_array().unwrap();
        assert_eq!(rows.len(), cases.len());
        let mut estate_cases = 0;
        for (case, row) in cases.iter().zip(rows) {
            assert_eq!(row["name"], case["name"]);
            let (Some(region), Some(estate)) =
                (case.get("region_settings"), case.get("estate_settings"))
            else {
                continue;
            };
            estate_cases += 1;
            let settings = case_settings(region);
            let access = case_estate(estate);
            let word = estate_region_flags(Some(&settings), Some(&access));
            assert_eq!(
                format!("{word:08x}"),
                row["region_flags"].as_str().unwrap(),
                "{} region flags",
                case["name"].as_str().unwrap()
            );
            // An empty pair builds the same word the `None` branch computes,
            // which is what a region with no stored rows installs.
            let empty = |value: &serde_json::Value| {
                value.as_object().is_some_and(serde_json::Map::is_empty)
            };
            if empty(region) && empty(estate) {
                assert_eq!(word, estate_region_flags(None, None));
            }
        }
        assert_eq!(
            estate_cases, 2,
            "the recording carries the two estate cases"
        );
    }

    /// `SendEstateList` (LLClientView.cs 6501–6567, Q617): the `setaccess`
    /// reply the builder produces, compared packet for packet against the
    /// packets the pin's own method handed its UDP server.
    /// [fixtures/estate-delta](../../../fixtures/estate-delta)'s `estate-list`
    /// rows run `LLClientView.SendEstateList` on a real client view over a
    /// `TestLLUDPServer` that records what it is given to send — the harness
    /// the pin's own `EstateExperienceReplyTests.SendThroughClientView`
    /// builds, and whose socket it never starts — for the empty list, one id,
    /// the 63-id batch, the 64-id split and the 127-id three-batch loop on the
    /// manager code, and for each of the four codex bits with the two
    /// combinations a reply carries more than one of. The `codex` rows are the
    /// pin's enum values (`Constants.cs` 91–97), and the manager code the
    /// flush passes (889) is one of them. Every parameter block, the method
    /// bytes, the invoice and the agent are read off the pin's packet, so a
    /// reordered header, a count block the code's bit does not select, a batch
    /// carrying the whole list's count, an id block in another order or a
    /// different batch size fails here rather than against a literal this test
    /// writes. What the rows cannot carry is Ferroan's own half — the session
    /// the circuit stamps at send and the random transaction id — asserted on
    /// every packet below; the circuit's own test carries the wire's reliable
    /// and zero-coded flags and the session it puts back
    /// (`crates/ferroan-client/src/circuit_tests.rs`,
    /// `the_estate_access_list_packet_carries_the_circuits_own_session`).
    #[test]
    fn the_estate_list_packets_match_the_recorded_reply() {
        assert_eq!(
            include_str!("../../../fixtures/estate-delta/revision.txt").trim(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        let text = include_str!("../../../fixtures/estate-delta/cases.txt");
        fn hex(bytes: &[u8]) -> String {
            bytes.iter().map(|byte| format!("{byte:02X}")).collect()
        }
        fn unhex(value: &str, line: &str) -> Vec<u8> {
            assert!(
                value.len().is_multiple_of(2),
                "{line}: the hex has an odd length"
            );
            (0..value.len() / 2)
                .map(|index| {
                    u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
                        .unwrap_or_else(|error| panic!("{line}: {error}"))
                })
                .collect()
        }
        fn count(value: &str, line: &str) -> usize {
            value
                .parse()
                .unwrap_or_else(|error: std::num::ParseIntError| panic!("{line}: {error}"))
        }

        /// One recorded packet: what the pin's method handed the server.
        struct Packet {
            agent: Uuid,
            invoice: Uuid,
            method: Vec<u8>,
            category: String,
            reliable: bool,
            blocks: usize,
            params: Vec<Vec<u8>>,
        }
        /// One recorded call: the arguments it ran with and the packets it
        /// produced.
        struct Case {
            shape: String,
            code: i32,
            estate: u32,
            base: u128,
            ids: usize,
            declared: usize,
            packets: Vec<Packet>,
        }

        let mut cases: Vec<Case> = Vec::new();
        let mut codex: Vec<(String, i32)> = Vec::new();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("codex ") {
                let (name, value) = rest
                    .split_once(" -> ")
                    .unwrap_or_else(|| panic!("{line} carries no outcome"));
                codex.push((
                    name.to_owned(),
                    value
                        .parse::<i32>()
                        .unwrap_or_else(|error| panic!("{line}: {error}")),
                ));
                continue;
            }
            let Some(rest) = line.strip_prefix("estate-list ") else {
                continue;
            };
            let (head, outcome) = match rest.split_once(" -> ") {
                Some((head, outcome)) => (head, Some(outcome)),
                None => (rest, None),
            };
            let words: Vec<&str> = head.split_whitespace().collect();
            let shape = words
                .first()
                .copied()
                .unwrap_or_else(|| panic!("{line} names no shape"))
                .to_owned();
            let field = |key: &str| -> &str {
                let prefix = format!("{key}=");
                words
                    .iter()
                    .skip(1)
                    .find_map(|word| word.strip_prefix(prefix.as_str()))
                    .unwrap_or_else(|| panic!("{line} carries no {key}"))
            };
            match outcome {
                Some(outcome) => {
                    let declared = outcome
                        .strip_prefix("packets=")
                        .unwrap_or_else(|| panic!("{line}: the outcome is not a packet count"));
                    let (base, ids) = field("ids")
                        .split_once(',')
                        .unwrap_or_else(|| panic!("{line}: the ids are not a base and a count"));
                    cases.push(Case {
                        shape: shape.clone(),
                        code: field("code")
                            .parse()
                            .unwrap_or_else(|error| panic!("{line}: {error}")),
                        estate: field("estate")
                            .parse()
                            .unwrap_or_else(|error| panic!("{line}: {error}")),
                        base: u128::from_str_radix(
                            base.strip_prefix("base=")
                                .unwrap_or_else(|| panic!("{line}: the ids carry no base")),
                            16,
                        )
                        .unwrap_or_else(|error| panic!("{line}: {error}")),
                        ids: count(
                            ids.strip_prefix("count=")
                                .unwrap_or_else(|| panic!("{line}: the ids carry no count")),
                            line,
                        ),
                        declared: count(declared, line),
                        packets: Vec::new(),
                    });
                }
                None => {
                    let case = cases
                        .last_mut()
                        .unwrap_or_else(|| panic!("{line} follows no estate-list case"));
                    assert_eq!(case.shape, shape, "{line} follows another shape");
                    let index = count(field("packet"), line);
                    assert_eq!(index, case.packets.len(), "{line} is out of order");
                    case.packets.push(Packet {
                        agent: field("agent")
                            .parse()
                            .unwrap_or_else(|error| panic!("{line}: {error}")),
                        invoice: field("invoice")
                            .parse()
                            .unwrap_or_else(|error| panic!("{line}: {error}")),
                        method: unhex(field("method"), line),
                        category: field("category").to_owned(),
                        reliable: match field("reliable") {
                            "True" => true,
                            "False" => false,
                            other => panic!("{line}: the flag is {other}"),
                        },
                        blocks: count(field("blocks"), line),
                        params: field("params")
                            .split(',')
                            .map(|parameter| unhex(parameter, line))
                            .collect(),
                    });
                }
            }
        }

        // The codex rows are the pin's enum values, and the manager code the
        // builder's constant claims is the one the flush passes (889).
        assert_eq!(codex.len(), 4, "the fixture's codex rows");
        let codex_value = |name: &str| -> i32 {
            codex
                .iter()
                .find(|(key, _)| key == name)
                .unwrap_or_else(|| panic!("the fixture records no {name} codex"))
                .1
        };
        assert_eq!(codex_value("AllowedAccess"), 1);
        assert_eq!(codex_value("AllowedGroups"), 2);
        assert_eq!(codex_value("EstateBans"), 4);
        assert_eq!(codex_value("EstateManagers"), ESTATE_CODE_MANAGERS);

        // The shapes the row names, so a dropped case cannot pass unnoticed.
        let shapes: Vec<&str> = cases.iter().map(|case| case.shape.as_str()).collect();
        assert_eq!(
            shapes,
            [
                "empty",
                "one",
                "batch63",
                "split64",
                "loop127",
                "allow-bit",
                "groups-bit",
                "bans-bit",
                "managers-bit",
                "allow-and-managers",
                "all-four-bits",
            ],
            "the recorded estate-list shapes"
        );

        let agent = Uuid::from_u128(0x11);
        let invoice = Uuid::from_u128(0x22);
        // The harness's own client and the request's invoice, as the fixture's
        // role table names them: the pin writes the client's agent id into
        // `AgentData` (6518) and echoes the invoice it was given (6520).
        let reply_agent = Uuid::parse_str("00000000-0000-0000-0000-00000000002e").unwrap();
        let reply_invoice = Uuid::parse_str("00000000-0000-0000-0000-000000000077").unwrap();
        let owner = Uuid::parse_str("00000000-0000-0000-0000-00000000002a").unwrap();
        for case in &cases {
            // The row names its ids by the seeded manager words, the spelling
            // the harness parses (`00000000-0000-0000-0000-<word>`), so the
            // replay builds the same ids and the recording pins their bytes.
            let ids: Vec<Uuid> = (0..case.ids)
                .map(|index| {
                    let word = case.base + u128::try_from(index).unwrap();
                    let id = Uuid::from_u128(word);
                    assert_eq!(
                        id.hyphenated().to_string(),
                        format!("00000000-0000-0000-0000-{word:012x}"),
                        "{}: the word the row names",
                        case.shape
                    );
                    id
                })
                .collect();
            let built = estate_list_packets(agent, invoice, case.estate, case.code, &ids);
            assert_eq!(
                built.len(),
                case.declared,
                "{}: the packet count",
                case.shape
            );
            assert_eq!(
                built.len(),
                case.packets.len(),
                "{}: the recorded packets",
                case.shape
            );
            for (index, packet) in built.iter().enumerate() {
                let row = &case.packets[index];
                let label = format!("{} packet {index}", case.shape);
                assert_eq!(
                    packet.param_list.len(),
                    row.blocks,
                    "{label}: the block count"
                );
                assert_eq!(row.blocks, row.params.len(), "{label}: the recorded blocks");
                for (slot, (block, parameter)) in
                    packet.param_list.iter().zip(&row.params).enumerate()
                {
                    assert_eq!(
                        hex(&block.parameter),
                        hex(parameter),
                        "{label}: block {slot} of {}",
                        case.shape
                    );
                }
                assert_eq!(
                    hex(&packet.method_data.method),
                    hex(&row.method),
                    "{label}: the method bytes"
                );
                assert_eq!(packet.agent_data.agent_id, agent, "{label}: the agent");
                assert_eq!(packet.method_data.invoice, invoice, "{label}: the invoice");
                assert_eq!(row.agent, reply_agent, "{label}: the pin's own client");
                assert_ne!(row.agent, owner, "{label}: not the estate owner's");
                assert_eq!(row.invoice, reply_invoice, "{label}: the echoed invoice");
                assert_eq!(
                    row.category, "Task",
                    "{label}: the category the circuit copies"
                );
                assert!(row.reliable, "{label}: the pin marks the reply reliable");
                // Ferroan's half, which the pin's packet cannot carry: the
                // circuit stamps the session, and the transaction is the pin's
                // `UUID.Random()` (6517), which no recording can pin.
                assert_eq!(
                    packet.agent_data.session_id,
                    Uuid::nil(),
                    "{label}: the circuit stamps the session"
                );
                assert!(
                    !packet.agent_data.transaction_id.is_nil(),
                    "{label}: UUID.Random() at 6517"
                );
                assert_eq!(packet.omitted_trailing_blocks, 0, "{label}");
            }
        }
    }

    /// `SendEstateExperiences` (LLClientView.cs 6567–6619, Q720): the
    /// `setexperience` reply the builder produces, compared block for block
    /// against the packets the pin's own method handed its UDP server. The
    /// `experience-list` rows run that method on the same recording client view
    /// the estate-list and ban-list rows use, over the empty estate, the
    /// blocked list alone, the trusted and the allowed lists, all three and all
    /// three at their caps of 8 — 29 blocks in one packet, which is the
    /// no-batching claim (6580–6587 allocate `5 + numberIDs` and write every
    /// one, where `SendEstateList` splits at 63 ids). Every parameter block,
    /// the method bytes, the invoice and the agent are read off the pin's
    /// packet, so a reordered header, a count block in another of the three
    /// lists' order, a blocked run after the trusted one, an id block in another
    /// byte order or a different packet size fails here rather than against a
    /// literal this test writes. The estate-list replay's half that the rows
    /// cannot carry — the session the circuit stamps at send and the random
    /// transaction id — is asserted on the one packet below.
    #[test]
    fn the_experience_list_packets_match_the_recorded_reply() {
        assert_eq!(
            include_str!("../../../fixtures/estate-delta/revision.txt").trim(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        let text = include_str!("../../../fixtures/estate-delta/cases.txt");
        fn hex(bytes: &[u8]) -> String {
            bytes.iter().map(|byte| format!("{byte:02X}")).collect()
        }
        fn unhex(value: &str, line: &str) -> Vec<u8> {
            assert!(
                value.len().is_multiple_of(2),
                "{line}: the hex has an odd length"
            );
            (0..value.len() / 2)
                .map(|index| {
                    u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
                        .unwrap_or_else(|error| panic!("{line}: {error}"))
                })
                .collect()
        }

        /// One recorded run, in the `base=<12 hex>,count=<n>` form the fixture's
        /// comment convention names: the ids run up from the word, as the
        /// harness parses them and as `UUID.GetBytes()` writes them.
        fn run(value: &str, line: &str) -> Vec<Uuid> {
            let (base, count) = value
                .split_once(',')
                .unwrap_or_else(|| panic!("{line}: the run is not a base and a count"));
            let base = u128::from_str_radix(
                base.strip_prefix("base=")
                    .unwrap_or_else(|| panic!("{line}: the run carries no base")),
                16,
            )
            .unwrap_or_else(|error| panic!("{line}: {error}"));
            let count: usize = count
                .strip_prefix("count=")
                .unwrap_or_else(|| panic!("{line}: the run carries no count"))
                .parse()
                .unwrap_or_else(|error| panic!("{line}: {error}"));
            (0..count)
                .map(|index| Uuid::from_u128(base + u128::try_from(index).unwrap()))
                .collect()
        }

        /// One recorded packet: what the pin's method handed the server.
        struct Packet {
            agent: Uuid,
            invoice: Uuid,
            method: Vec<u8>,
            category: String,
            reliable: bool,
            blocks: usize,
            params: Vec<Vec<u8>>,
        }
        /// One recorded call: the three lists it ran with and the packets it
        /// produced. No `code=` field, unlike the estate-list rows — this reply
        /// carries no codex, the three lists riding in one packet whatever they
        /// hold (6592–6594).
        struct Case {
            shape: String,
            estate: u32,
            blocked: Vec<Uuid>,
            key: Vec<Uuid>,
            allowed: Vec<Uuid>,
            declared: usize,
            packets: Vec<Packet>,
        }

        let mut cases: Vec<Case> = Vec::new();
        for line in text.lines() {
            let Some(rest) = line.strip_prefix("experience-list ") else {
                continue;
            };
            let (head, outcome) = match rest.split_once(" -> ") {
                Some((head, outcome)) => (head, Some(outcome)),
                None => (rest, None),
            };
            let words: Vec<&str> = head.split_whitespace().collect();
            let shape = words
                .first()
                .copied()
                .unwrap_or_else(|| panic!("{line} names no shape"))
                .to_owned();
            let field = |key: &str| -> &str {
                let prefix = format!("{key}=");
                words
                    .iter()
                    .skip(1)
                    .find_map(|word| word.strip_prefix(prefix.as_str()))
                    .unwrap_or_else(|| panic!("{line} carries no {key}"))
            };
            match outcome {
                Some(outcome) => {
                    let declared = outcome
                        .strip_prefix("packets=")
                        .unwrap_or_else(|| panic!("{line}: the outcome is not a packet count"))
                        .parse::<usize>()
                        .unwrap_or_else(|error| panic!("{line}: {error}"));
                    cases.push(Case {
                        shape: shape.clone(),
                        estate: field("estate")
                            .parse()
                            .unwrap_or_else(|error| panic!("{line}: {error}")),
                        blocked: run(field("blocked"), line),
                        key: run(field("key"), line),
                        allowed: run(field("allowed"), line),
                        declared,
                        packets: Vec::new(),
                    });
                }
                None => {
                    let case = cases
                        .last_mut()
                        .unwrap_or_else(|| panic!("{line} follows no experience-list case"));
                    assert_eq!(case.shape, shape, "{line} follows another shape");
                    let index: usize = field("packet")
                        .parse()
                        .unwrap_or_else(|error| panic!("{line}: {error}"));
                    assert_eq!(index, case.packets.len(), "{line} is out of order");
                    case.packets.push(Packet {
                        agent: field("agent")
                            .parse()
                            .unwrap_or_else(|error| panic!("{line}: {error}")),
                        invoice: field("invoice")
                            .parse()
                            .unwrap_or_else(|error| panic!("{line}: {error}")),
                        method: unhex(field("method"), line),
                        category: field("category").to_owned(),
                        reliable: match field("reliable") {
                            "True" => true,
                            "False" => false,
                            other => panic!("{line}: the flag is {other}"),
                        },
                        blocks: field("blocks")
                            .parse()
                            .unwrap_or_else(|error| panic!("{line}: {error}")),
                        params: field("params")
                            .split(',')
                            .map(|parameter| unhex(parameter, line))
                            .collect(),
                    });
                }
            }
        }

        // The shapes the row names, so a dropped case cannot pass unnoticed.
        let shapes: Vec<&str> = cases.iter().map(|case| case.shape.as_str()).collect();
        assert_eq!(
            shapes,
            [
                "empty",
                "blocked-only",
                "key-and-allowed",
                "all-three",
                "all-three-full"
            ],
            "the recorded experience-list shapes"
        );

        let agent = Uuid::from_u128(0x11);
        let invoice = Uuid::from_u128(0x22);
        // The harness's own client and the request's invoice, as the fixture's
        // role table names them: the pin writes the client's agent id into
        // `AgentData` (6569) and echoes the invoice it was given (6573).
        let reply_agent = Uuid::parse_str("00000000-0000-0000-0000-00000000002e").unwrap();
        let reply_invoice = Uuid::parse_str("00000000-0000-0000-0000-000000000077").unwrap();
        for case in &cases {
            let built = estate_experience_packets(
                agent,
                invoice,
                case.estate,
                &case.blocked,
                &case.key,
                &case.allowed,
            );
            assert_eq!(
                built.len(),
                case.declared,
                "{}: the packet count",
                case.shape
            );
            assert_eq!(
                built.len(),
                case.packets.len(),
                "{}: the recorded packets",
                case.shape
            );
            let ids = case.blocked.len() + case.key.len() + case.allowed.len();
            for (index, packet) in built.iter().enumerate() {
                let row = &case.packets[index];
                let label = format!("{} packet {index}", case.shape);
                assert_eq!(
                    packet.param_list.len(),
                    row.blocks,
                    "{label}: the block count"
                );
                assert_eq!(row.blocks, row.params.len(), "{label}: the recorded blocks");
                // `5 + numberIDs` (6582–6587), read off the pin's own block
                // count and off the three counts its blocks carry, and not off
                // the arguments this test passed: the two halves agree or one of
                // them is wrong.
                assert_eq!(
                    row.blocks,
                    5 + ids,
                    "{label}: the pin allocates `5 + numberIDs` blocks"
                );
                let counts: Vec<usize> = row.params[2..5]
                    .iter()
                    .map(|block| {
                        let text = block.strip_suffix(&[0u8]).unwrap_or(block);
                        std::str::from_utf8(text)
                            .unwrap_or_else(|error| panic!("{label}: {error}"))
                            .parse()
                            .unwrap_or_else(|error| panic!("{label}: {error}"))
                    })
                    .collect();
                assert_eq!(
                    counts,
                    [case.blocked.len(), case.key.len(), case.allowed.len()],
                    "{label}: the three counts at blocks 2, 3 and 4, in the wire's order"
                );
                for (slot, (block, parameter)) in
                    packet.param_list.iter().zip(&row.params).enumerate()
                {
                    assert_eq!(
                        hex(&block.parameter),
                        hex(parameter),
                        "{label}: block {slot} of {}",
                        case.shape
                    );
                }
                assert_eq!(
                    hex(&packet.method_data.method),
                    hex(&row.method),
                    "{label}: the method bytes"
                );
                assert_eq!(
                    packet.method_data.method, b"setexperience\0",
                    "{label}: the method name the circuit dispatches on"
                );
                assert_eq!(packet.agent_data.agent_id, agent, "{label}: the agent");
                assert_eq!(packet.method_data.invoice, invoice, "{label}: the invoice");
                assert_eq!(row.agent, reply_agent, "{label}: the pin's own client");
                assert_eq!(row.invoice, reply_invoice, "{label}: the echoed invoice");
                assert_eq!(
                    row.category, "Task",
                    "{label}: the category the circuit copies"
                );
                assert!(row.reliable, "{label}: the pin marks the reply reliable");
                // Ferroan's half, which the pin's packet cannot carry: the
                // circuit stamps the session (6572) and the transaction is the
                // pin's `UUID.Random()` (6570).
                assert_eq!(
                    packet.agent_data.session_id,
                    Uuid::nil(),
                    "{label}: the circuit stamps the session"
                );
                assert!(
                    !packet.agent_data.transaction_id.is_nil(),
                    "{label}: UUID.Random() at 6570"
                );
                assert_eq!(packet.omitted_trailing_blocks, 0, "{label}");
            }
        }
    }

    /// The ban list's recorded packets replay through the reply builder
    /// (Q618): the `ban-list` rows run the pin's `SendBannedUserList`
    /// (`LLClientView.cs` 6621-6633) — the zero-id drop and the batch the
    /// filtered list feeds — over the same recording client view the
    /// estate-list rows use. Each row's arguments carry the raw ban list;
    /// the replay applies the port's drop — a Rust row is never null, so
    /// the zero test is the whole of what is left — and compares every
    /// packet, the estate-list replay's fields.
    #[test]
    fn the_recorded_ban_list_rows_match_the_reply() {
        assert_eq!(
            include_str!("../../../fixtures/estate-delta/revision.txt").trim(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        let text = include_str!("../../../fixtures/estate-delta/cases.txt");
        let hex =
            |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02X}")).collect() };

        /// One recorded packet: the fields the estate-list replay reads.
        struct Packet {
            agent: Uuid,
            invoice: Uuid,
            method: String,
            category: String,
            reliable: bool,
            params: Vec<String>,
        }
        /// One recorded call: the shape, the estate, the arguments' ids
        /// after the port's zero drop, and the packets.
        struct Case {
            shape: String,
            estate: u32,
            ids: Vec<Uuid>,
            declared: usize,
            packets: Vec<Packet>,
        }

        /// The arguments' ids: the entry form's banned columns, or the
        /// base/count form the seeded uniform lists record.
        fn seeded_ids(field: &str, line: &str) -> Vec<Uuid> {
            if field.is_empty() {
                return Vec::new();
            }
            if let Some(rest) = field.strip_prefix("base=") {
                let (base, count) = rest
                    .split_once(",count=")
                    .unwrap_or_else(|| panic!("{line}: the base form"));
                let base = u128::from_str_radix(base, 16)
                    .unwrap_or_else(|error| panic!("{line}: {error}"));
                let count: usize = count
                    .parse()
                    .unwrap_or_else(|error| panic!("{line}: {error}"));
                return (0..count)
                    .map(|index| Uuid::from_u128(base + index as u128))
                    .collect();
            }
            field
                .split(',')
                .map(|entry| {
                    Uuid::parse_str(&entry[..36]).unwrap_or_else(|error| panic!("{line}: {error}"))
                })
                .collect()
        }

        let mut cases: Vec<Case> = Vec::new();
        for line in text.lines() {
            let Some(rest) = line.strip_prefix("ban-list ") else {
                continue;
            };
            let words: Vec<&str> = rest.split_whitespace().collect();
            let shape = words
                .first()
                .copied()
                .unwrap_or_else(|| panic!("{line} names no shape"))
                .to_owned();
            let field = |key: &str| -> &str {
                let prefix = format!("{key}=");
                words
                    .iter()
                    .skip(1)
                    .find_map(|word| word.strip_prefix(prefix.as_str()))
                    .unwrap_or_else(|| panic!("{line} carries no {key}"))
            };
            match rest.split_once(" -> ") {
                Some((_head, outcome)) => {
                    let declared = outcome
                        .strip_prefix("packets=")
                        .unwrap_or_else(|| panic!("{line}: the outcome is not a packet count"))
                        .parse::<usize>()
                        .unwrap_or_else(|error| panic!("{line}: {error}"));
                    cases.push(Case {
                        shape: shape.clone(),
                        estate: field("estate")
                            .parse()
                            .unwrap_or_else(|error| panic!("{line}: {error}")),
                        // The port's drop: the zero id goes, and a Rust row
                        // is never null (6624-6631's whole remainder).
                        ids: seeded_ids(field("bans"), line)
                            .into_iter()
                            .filter(|id| !id.is_nil())
                            .collect(),
                        declared,
                        packets: Vec::new(),
                    });
                }
                None => {
                    let case = cases
                        .last_mut()
                        .unwrap_or_else(|| panic!("{line} follows no ban-list case"));
                    assert_eq!(case.shape, shape, "{line} follows another shape");
                    let params: Vec<String> =
                        field("params").split(',').map(str::to_owned).collect();
                    let blocks: usize = field("blocks")
                        .parse()
                        .unwrap_or_else(|error| panic!("{line}: {error}"));
                    assert_eq!(blocks, params.len(), "{line}: the recorded blocks");
                    case.packets.push(Packet {
                        agent: field("agent").parse().unwrap(),
                        invoice: field("invoice").parse().unwrap(),
                        method: field("method").to_owned(),
                        category: field("category").to_owned(),
                        reliable: match field("reliable") {
                            "True" => true,
                            "False" => false,
                            other => panic!("{line}: the flag is {other}"),
                        },
                        params,
                    });
                }
            }
        }

        // The shapes the row names, so a dropped case cannot pass unnoticed.
        let shapes: Vec<&str> = cases.iter().map(|case| case.shape.as_str()).collect();
        assert_eq!(shapes, ["empty", "one", "zero-drop", "split65"]);

        // The harness's own client and the request's invoice, as the fixture's
        // role table names them: the pin writes the client's agent id into
        // `AgentData` (6518) and echoes the invoice it was given (6520).
        let reply_agent = Uuid::parse_str("00000000-0000-0000-0000-00000000002e").unwrap();
        let reply_invoice = Uuid::parse_str("00000000-0000-0000-0000-000000000077").unwrap();
        for case in &cases {
            let built = estate_list_packets(
                reply_agent,
                reply_invoice,
                case.estate,
                ESTATE_CODE_BANS,
                &case.ids,
            );
            assert_eq!(
                built.len(),
                case.declared,
                "{}: the packet count",
                case.shape
            );
            assert_eq!(
                built.len(),
                case.packets.len(),
                "{}: the recorded packets",
                case.shape
            );
            for (index, (packet, row)) in built.iter().zip(&case.packets).enumerate() {
                let label = format!("{} packet {index}", case.shape);
                let built_params: Vec<String> = packet
                    .param_list
                    .iter()
                    .map(|block| hex(&block.parameter))
                    .collect();
                assert_eq!(built_params, row.params, "{label}: the blocks");
                assert_eq!(
                    hex(&packet.method_data.method),
                    row.method,
                    "{label}: the method"
                );
                assert_eq!(
                    packet.agent_data.agent_id, reply_agent,
                    "{label}: the agent"
                );
                assert_eq!(
                    packet.method_data.invoice, reply_invoice,
                    "{label}: the invoice"
                );
                assert_eq!(row.agent, reply_agent, "{label}: the pin's own client");
                assert_eq!(row.invoice, reply_invoice, "{label}: the echoed invoice");
                assert_eq!(
                    row.category, "Task",
                    "{label}: the category the circuit copies"
                );
                assert!(row.reliable, "{label}: the pin marks the reply reliable");
                assert_eq!(
                    packet.agent_data.session_id,
                    Uuid::nil(),
                    "{label}: the circuit stamps the session"
                );
                assert!(
                    !packet.agent_data.transaction_id.is_nil(),
                    "{label}: UUID.Random() at 6517"
                );
                assert_eq!(packet.omitted_trailing_blocks, 0, "{label}");
            }
        }
    }

    /// The recorded reply bytes replay through the reply builder's two
    /// forms: the `param-bytes string` rows measure
    /// `Utils.StringToBytes` — the one-argument form the pin's
    /// `SendEstateList` runs — and the `param-bytes uuid` rows
    /// `UUID.GetBytes()`, on the `UtopiaSkye.OpenMetaverse` 1.2.9
    /// assemblies the pin links ([fixtures/estate-delta](../../../fixtures/estate-delta/README.md),
    /// Q617). Both tables compare against what [`omv_string_to_bytes`]
    /// and the uuid crate's own byte order write, so a form the builder
    /// writes differently from the pin fails the recording.
    #[test]
    fn the_recorded_param_bytes_rows_match_the_reply_forms() {
        assert_eq!(
            include_str!("../../../fixtures/estate-delta/revision.txt").trim(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        let text = include_str!("../../../fixtures/estate-delta/cases.txt");
        let hex = |bytes: &[u8]| -> String {
            bytes
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join("")
        };
        // The rows carry no escapes — the text set is digits, the method
        // name and the fixed ids — so the quotes are the delimiters and
        // the outcome follows ` -> `.
        let mut string_rows = 0;
        let mut uuid_rows = 0;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("param-bytes string '") {
                let (field, outcome) = rest
                    .split_once("' -> ")
                    .unwrap_or_else(|| panic!("{line} carries no outcome"));
                assert_eq!(hex(&omv_string_to_bytes(field)), outcome, "{line}");
                string_rows += 1;
            } else if let Some(rest) = line.strip_prefix("param-bytes uuid '") {
                let (field, outcome) = rest
                    .split_once("' -> ")
                    .unwrap_or_else(|| panic!("{line} carries no outcome"));
                let id = Uuid::parse_str(field).unwrap_or_else(|error| panic!("{line}: {error}"));
                assert_eq!(hex(id.as_bytes()), outcome, "{line}");
                uuid_rows += 1;
            }
        }
        assert_eq!(string_rows, 8, "the fixture's param-bytes string rows");
        assert_eq!(uuid_rows, 6, "the fixture's param-bytes uuid rows");
    }
}
