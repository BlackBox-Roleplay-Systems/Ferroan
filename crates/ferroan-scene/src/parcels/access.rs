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
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs (SendAccessList
//     1075-1113, UpdateAccessList 1115-1172, m_listTransactions 64-65)
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (ClientOnParcelAccessListRequest 672-681, ClientOnParcelAccessListUpdateRequest
//      683-730)
//   Source/OpenSim.Framework/ExpiringCacheOS.cs (the 30 s transaction expiry,
//     34-62 and 100-117)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// AccessList, ParcelFlags and GroupPowers follow OpenMetaverse at
// libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b (NuGet
// UtopiaSkye.OpenMetaverse 1.2.9), read out of the assembly: AccessList.Access
// 1, AccessList.Ban 2, AccessList.Both 3, GroupPowers.LandManageAllowed
// 536870912, GroupPowers.LandManageBanned 1073741824.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `LandObject.SendAccessList` (1075-1113) and `LandObject.UpdateAccessList`
//! (1115-1172): the parcel access and ban lists behind the UDP
//! `ParcelAccessListRequest` and `ParcelAccessListUpdate` (Q651).
//!
//! The request handler (`LandManagementModule.cs` 672-681) looks the parcel up
//! by local id and calls `SendAccessList` on it; a missing parcel answers with
//! nothing (`land?.`). The update handler (683-730) gates on the `0x1B` mask
//! (689-690), the estate's `TaxFree` (692-693), the powers the flags ask for
//! (703-714) and `CanEditParcelProperties` (716-717), then calls
//! `UpdateAccessList` and stores the parcel (719-723). The gate functions here
//! are the pure half; the frame composes them with the permission module.
//!
//! The pin also buckets flags 8 and `0x10` (the experience entries) into
//! allowed and blocked lists (1081-1082, 1091-1094) and sends neither. Q662
//! (P5.4b) owns those entries; this port keeps the two buckets the pin sends.
//! `UpdateAccessList` stores every masked flag bit alike, so an experience
//! entry stores here already, under the packet's flags (1161).

use std::collections::HashMap;

use uuid::Uuid;

use super::edit::flags::{USE_ACCESS_LIST, USE_BAN_LIST};
use super::{LandAccess, Parcel};

/// `AccessList.Access`. The reply's `Data.Flags` and every block's `Flags`
/// carry it (`LLClientView.SendLandAccessListData` 6895-6920).
pub const ACCESS: u32 = 1;
/// `AccessList.Ban`. `AccessList.Both` (3) carries both bits and matches no
/// bucket on its own (1087-1094 compare with `==`).
pub const BAN: u32 = 2;
/// The experience allow bit (1091) and the experience block bit (1093). Q662
/// (P5.4b) owns those entries; both are inside the mask.
pub const EXPERIENCE_ALLOW: u32 = 8;
/// `0x10`.
pub const EXPERIENCE_BLOCK: u32 = 0x10;
/// The mask both gates apply: `ClientOnParcelAccessListUpdateRequest` 689 and
/// `UpdateAccessList` 1117.
pub const MASK: u32 = 0x1B;

/// `GroupPowers.LandManageAllowed`, the power the access bit and the
/// experience allow bit ask for (704-709).
pub const LAND_MANAGE_ALLOWED: u64 = 536_870_912;
/// `GroupPowers.LandManageBanned`, the power the ban bit and the experience
/// block bit ask for (706-711).
pub const LAND_MANAGE_BANNED: u64 = 1_073_741_824;

/// One reply bucket, as `SendAccessList` sends it: the access bucket then the
/// ban bucket (1098-1112), each with its own `AccessList` value as the flag.
#[derive(Debug, Clone, PartialEq)]
pub struct ListReply {
    /// `(uint)AccessList.Access` or `(uint)AccessList.Ban`. `SendLandAccessListData`
    /// stamps this value on every block of the packet, including the one zero
    /// entry an empty bucket sends (6907-6917).
    pub flags: u32,
    /// The parcel's local id, the packet's `LocalID` (6899).
    ///
    /// The entries in stored order, for the packet's `LocalID` the frame reads
    /// off the parcel. An empty bucket arrives as the single zero entry
    /// `new LandAccessEntry()` (1100, 1108): a nil agent, expiry 0 and the
    /// unnamed flags value 0; the wire block's flags are the bucket's, not the
    /// entry's.
    pub entries: Vec<LandAccess>,
}

/// `LandObject.SendAccessList` (1075-1113): the two buckets in the pin's
/// order, each empty bucket replaced by the one zero entry (1098-1112).
///
/// `now` is `Util.UnixTimeSinceEpoch()` (1078). A row goes when it is expired:
/// it stays only while `Expires > now || Expires == 0` (1085), so a row whose
/// expiry equals `now` is already gone. The bucket test is equality on the
/// stored flags (1087-1090), not a mask test: a row stored under `Both` (3) or
/// an experience flag joins neither bucket.
pub fn list_replies(parcel: &Parcel, now: i32) -> [ListReply; 2] {
    let mut access: Vec<LandAccess> = Vec::new();
    let mut ban: Vec<LandAccess> = Vec::new();
    for entry in &parcel.access {
        // 1085: the expiry keeps a future row and the never-expiring one.
        if entry.expires > now || entry.expires == 0 {
            match entry.flags {
                ACCESS => access.push(entry.clone()),
                BAN => ban.push(entry.clone()),
                // 1091-1094: the pin buckets 8 and 0x10 into lists it never
                // sends (Q662), and every other stored value joins nothing.
                _ => {}
            }
        }
    }
    [
        ListReply {
            flags: ACCESS,
            entries: or_zero_entry(access),
        },
        ListReply {
            flags: BAN,
            entries: or_zero_entry(ban),
        },
    ]
}

/// 1098-1105 and 1106-1112: an empty bucket goes as one zero entry. The entry
/// itself carries the unnamed `AccessList` value 0 (`new LandAccessEntry()`,
/// LandData.cs 34-39); the packet's blocks carry the bucket's flag.
fn or_zero_entry(entries: Vec<LandAccess>) -> Vec<LandAccess> {
    if entries.is_empty() {
        vec![LandAccess {
            agent: Uuid::nil(),
            flags: 0,
            expires: 0,
        }]
    } else {
        entries
    }
}

/// `LandObject.m_listTransactions` (64): the `ExpiringCacheOS<uint, UUID>`
/// that makes the first packet of a transaction clear the lists before adding.
///
/// The pin's cache answers a stored id until its purge timer, which runs every
/// 30 s from the first add and drops the ids whose expiry passed
/// (ExpiringCacheOS.cs 100-137, 152-165); an id added at t stays readable
/// until the first purge at or after t+30 s, so a resend of the same id can
/// skip a clear for up to 30 s past its expiry. Ferroan drops an expired id at
/// the read instead, which answers the same from 30 s on and differs only
/// inside that purge window (docs/found/Q651.md).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListTransactions {
    /// flags → (transaction id, the clock ms of the pin's `Add`, 1130).
    entries: HashMap<u32, (Uuid, u64)>,
}

/// The cache's expiry check period in milliseconds: `ExpiringCacheOS(30000)`
/// (LandObject.cs 64; ExpiringCacheOS.cs 55-62).
pub const TRANSACTION_EXPIRE_MS: u64 = 30_000;

impl ListTransactions {
    /// `UpdateAccessList` 1126-1130: true when the flags hold no id or a
    /// different one, so this packet is the transaction's first and the lists
    /// clear before the add. A matching id answers without refreshing its
    /// expiry, as the pin's `TryGetValue` does (ExpiringCacheOS.cs 286-294).
    pub fn take(&mut self, flags: u32, transaction: Uuid, now_ms: u64) -> bool {
        let fresh = match self.entries.get(&flags) {
            Some((id, added)) => {
                *id == transaction && now_ms.saturating_sub(*added) < TRANSACTION_EXPIRE_MS
            }
            None => false,
        };
        if fresh {
            return false;
        }
        self.entries.insert(flags, (transaction, now_ms));
        true
    }

    /// 1149: the delete-all path removes the flags' entry, so the next packet
    /// on the same transaction clears again.
    pub fn remove(&mut self, flags: u32) {
        self.entries.remove(&flags);
    }
}

/// What one `UpdateAccessList` call stored.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UpdateOutcome {
    /// The call ran past the mask gate (1117-1120), so the frame stores the
    /// parcel and runs the pin's `UpdateLandObject` (721-723).
    pub stored: bool,
    /// The delete-all path ran (1142-1151): the matching rows went, the Use
    /// bits for the masked flags cleared and the transaction entry was removed.
    pub cleared: bool,
}

/// `LandObject.UpdateAccessList` (1115-1172) on the parcel the frame passes as
/// its work copy's source.
///
/// `entries` are the packet's blocks as the pin's handler builds them
/// (`LLClientView.HandleParcelAccessListUpdate` 10846-10872): the block's own
/// flags never reach a stored entry — 1157-1162 stores the packet's masked
/// flags on every entry — so only the agent and the expiry travel here.
pub fn update_access_list(
    parcel: &mut Parcel,
    flags: u32,
    transaction: Uuid,
    entries: &[LandAccess],
    transactions: &mut ListTransactions,
    now_ms: u64,
) -> UpdateOutcome {
    // 1117-1120: we only have access and ban.
    let flags = flags & MASK;
    if flags == 0 {
        return UpdateOutcome::default();
    }
    // 1121-1123: a work copy of the lists.
    let mut work = parcel.access.clone();
    // 1124-1152: the first packet on a transaction clears before adding,
    // because the viewer protocol does not seem reliable.
    if transactions.take(flags, transaction, now_ms) {
        // 1132-1139: every row whose flags touch the packet's goes.
        work.retain(|entry| entry.flags & flags == 0);
        // 1141-1151: a delete all command?
        if entries.len() == 1 && entries[0].agent.is_nil() {
            parcel.access = work;
            if flags & ACCESS != 0 {
                parcel.flags &= !USE_ACCESS_LIST;
            }
            if flags & BAN != 0 {
                parcel.flags &= !USE_BAN_LIST;
            }
            transactions.remove(flags);
            return UpdateOutcome {
                stored: true,
                cleared: true,
            };
        }
    }
    // 1155-1165: each block stores under the packet's masked flags.
    for entry in entries {
        work.push(LandAccess {
            agent: entry.agent,
            expires: entry.expires,
            flags,
        });
    }
    parcel.access = work;
    // 1168-1171: the matching Use flags turn on.
    if flags & ACCESS != 0 {
        parcel.flags |= USE_ACCESS_LIST;
    }
    if flags & BAN != 0 {
        parcel.flags |= USE_BAN_LIST;
    }
    UpdateOutcome {
        stored: true,
        cleared: false,
    }
}

/// `ClientOnParcelAccessListUpdateRequest` (683-730)'s two gates before the
/// lookup: the `0x1B` mask (689-690) and the estate's `TaxFree` (692-693). A
/// `TaxFree` estate keeps the stored lists — the pin returns before it reads
/// the parcel, so an unknown local id on a `TaxFree` estate also stays silent
/// without the 726-729 warning.
pub fn update_gate(flags: u32, tax_free: bool) -> bool {
    flags & MASK != 0 && !tax_free
}

/// The powers the flags ask for (703-711): the access bit and the experience
/// allow bit ask `LandManageAllowed`; the ban bit and the experience block bit
/// ask `LandManageBanned`. The gates read the packet's raw flags, before the
/// mask. 713-714's `None` refusal is unreachable behind the mask gate and the
/// frame keeps it as the pin writes it.
pub fn required_powers(flags: u32) -> u64 {
    let mut powers = 0u64;
    if flags & ACCESS != 0 {
        powers |= LAND_MANAGE_ALLOWED;
    }
    if flags & BAN != 0 {
        powers |= LAND_MANAGE_BANNED;
    }
    if flags & EXPERIENCE_ALLOW != 0 {
        powers |= LAND_MANAGE_ALLOWED;
    }
    if flags & EXPERIENCE_BLOCK != 0 {
        powers |= LAND_MANAGE_BANNED;
    }
    powers
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::client_flags::PermissionMode;
    use crate::parcels::edit::{EditContext, can_edit_parcel_properties};
    use serde::Deserialize;
    use std::collections::HashMap;
    use std::path::Path;

    /// The fixed instant the replay seeds its offsets from. The oracle ran at
    /// its own wall clock; the fixture stores offsets from it, and the replay
    /// stores its own, so the two agree on every classification.
    const REF_SECS: i32 = 1_700_000_000;

    /// `LandData`'s own default flags (LandData.cs 60-64), the value the
    /// oracle's cases start from when the input leaves `seedFlags` null.
    const BASE_FLAGS: u32 = 0x2800_204b;

    /// The pin the fixture records at: Pin10, the row's pin.
    const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    fn fixture_path() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/access-list/observations.json")
    }

    fn fixture() -> Fixture {
        let text = std::fs::read_to_string(fixture_path()).expect("the fixture reads");
        serde_json::from_str(&text).expect("the fixture parses")
    }

    #[derive(Deserialize)]
    struct Fixture {
        revision: String,
        users: HashMap<String, String>,
        cases: Vec<Row>,
    }

    #[derive(Deserialize)]
    struct Row {
        input: Input,
        observed: Observed,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Input {
        id: String,
        actor: String,
        #[serde(default)]
        member: bool,
        powers: u64,
        #[serde(default)]
        user_level: i32,
        #[serde(default)]
        group_owned: bool,
        #[serde(default)]
        group_id: Option<String>,
        #[serde(default)]
        owner_id: Option<String>,
        #[serde(default)]
        seed_flags: Option<u32>,
        #[serde(default)]
        seed: Option<Vec<Seed>>,
        #[serde(default)]
        tax_free: bool,
        #[serde(default)]
        estate_managers: bool,
        #[serde(default)]
        no_permissions_module: bool,
        request: Option<RequestInput>,
        #[serde(default)]
        updates: Option<Vec<UpdateInput>>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Seed {
        agent: String,
        expires_offset: Option<i32>,
        flags: u32,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RequestInput {
        flags: u32,
        #[serde(default)]
        sequence_id: i32,
        #[serde(default)]
        land_local_id: Option<i32>,
    }

    #[derive(Clone, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct UpdateInput {
        flags: u32,
        transaction: String,
        #[serde(default)]
        entries: Vec<EntryInput>,
    }

    #[derive(Clone, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct EntryInput {
        agent: String,
        #[serde(default)]
        expires_offset: Option<i32>,
        block_flags: u32,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Observed {
        id: String,
        local_id: i32,
        replies: Option<Vec<ReplyRecord>>,
        steps: Vec<StepRecord>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ReplyRecord {
        flags: u32,
        local_id: i32,
        entries: Vec<EntryRecord>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct EntryRecord {
        agent: String,
        expires_offset: Option<i32>,
        entry_flags: u32,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct StepRecord {
        flags: u32,
        access: Vec<StoredRecord>,
        update_land_object: bool,
        land_object_updated_events: i32,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct StoredRecord {
        agent: String,
        expires_offset: Option<i32>,
        flags: u32,
    }

    fn uuid(users: &HashMap<String, String>, name: &str) -> Uuid {
        let text = users
            .get(name)
            .unwrap_or_else(|| panic!("the fixture's users carry {name}"));
        Uuid::parse_str(text).unwrap_or_else(|error| panic!("the fixture's {name} parses: {error}"))
    }

    /// The absolute expiry an offset stands for in the replay: the null
    /// offset is the absolute 0, the never-expiring row (1085).
    fn absolute(offset: Option<i32>) -> i32 {
        offset.map_or(0, |offset| REF_SECS + offset)
    }

    /// The transaction id each name stands for. The fixture never records one;
    /// the same name must be the same id across a case's steps.
    fn transaction(name: &str) -> Uuid {
        match name {
            "t1" => Uuid::from_u128(0x7a1),
            "t2" => Uuid::from_u128(0x7a2),
            other => panic!("unknown transaction {other}"),
        }
    }

    /// The parcel the case seeds: its flags, owner, group and access rows.
    fn parcel_for(users: &HashMap<String, String>, input: &Input) -> Parcel {
        Parcel {
            id: Uuid::nil(),
            local_id: 1,
            // The case's owner and group are raw UUID strings in the
            // fixture, the ids the oracle's LandData carries.
            owner: input
                .owner_id
                .as_ref()
                .map(|owner| Uuid::parse_str(owner).expect("the case's owner id parses"))
                .unwrap_or_else(|| uuid(users, "parcelOwner")),
            group: input
                .group_id
                .as_ref()
                .map(|group| Uuid::parse_str(group).expect("the case's group id parses"))
                .unwrap_or_default(),
            group_owned: input.group_owned,
            name: "Your Parcel".into(),
            description: String::new(),
            area: 0,
            simwide_area: 0,
            auction: 0,
            category: 0,
            claim_date: 0,
            claim_price: 0,
            sale_price: 0,
            status: 0,
            flags: input.seed_flags.unwrap_or(BASE_FLAGS),
            landing_type: 2,
            media_auto_scale: 0,
            media_id: Uuid::nil(),
            media_url: String::new(),
            music_url: String::new(),
            pass_hours: 0.0,
            pass_price: 0,
            snapshot: Uuid::nil(),
            dwell: 0.0,
            media_type: "none/none".into(),
            media_description: String::new(),
            media_size: [0; 2],
            media_loop: false,
            obscure_media: false,
            obscure_music: false,
            see_avs: true,
            any_av_sounds: true,
            group_av_sounds: true,
            location: [0.0; 3],
            look_at: [0.0; 3],
            aabb_min: [0.0; 3],
            aabb_max: [0.0; 3],
            auth_buyer: Uuid::nil(),
            other_clean_time: 0,
            environment: None,
            environment_version: -1,
            access: input
                .seed
                .iter()
                .flatten()
                .map(|seed| LandAccess {
                    agent: uuid(users, &seed.agent),
                    flags: seed.flags,
                    expires: absolute(seed.expires_offset),
                })
                .collect(),
        }
    }

    /// The region's answers for one case, derived the way the oracle's scene
    /// derives them: the stock `[Startup]` settings (grid gods allowed,
    /// neither region flag a god, server-side permissions on), the case's
    /// membership flag and powers for the parcel's own group, and the actor's
    /// user level for the grid administrator rule.
    struct CaseContext {
        memberships: Box<dyn Fn(Uuid) -> Option<u64>>,
        contains: Box<dyn Fn(i32, i32) -> bool>,
        administrator: bool,
        estate_staff: bool,
        permissions: PermissionMode,
    }

    fn context_from(users: &HashMap<String, String>, input: &Input, actor: Uuid) -> CaseContext {
        let member = input.member;
        let powers = input.powers;
        // The groups proxy answers a membership for the parcel's own group
        // and nothing else (the oracle's MemberOf), whatever the powers: the
        // `member` flag stands in for the membership row's existence.
        let held = input
            .group_id
            .as_ref()
            .map(|group| Uuid::parse_str(group).expect("the case's group id parses"))
            .unwrap_or_default();
        let memberships = Box::new(move |group: Uuid| -> Option<u64> {
            (member && group == held).then_some(powers)
        });
        // IsEstateManagerOrOwner (EstateSettings.cs 376-379).
        let estate_staff = actor == uuid(users, "estateOwner")
            || (input.estate_managers && actor == uuid(users, "manager"));
        // IsGridAdministrator (641-660): the oracle scene holds no presence,
        // so the account service answers the case's user level; the stock
        // settings allow grid admins.
        let grid_admin = input.user_level >= 200;
        // IsAdministrator (617-631).
        let administrator = !input.no_permissions_module && !actor.is_nil() && grid_admin;
        let permissions = if input.no_permissions_module {
            PermissionMode::NoModule
        } else {
            PermissionMode::Enforce
        };
        // ContainsPoint over the oracle's whole-region bitmap.
        let contains = Box::new(|_x: i32, _y: i32| -> bool { true });
        CaseContext {
            memberships,
            contains,
            administrator,
            estate_staff,
            permissions,
        }
    }

    fn edit_context<'a>(
        derived: &'a CaseContext,
        input: &'a Input,
        actor: Uuid,
    ) -> EditContext<'a> {
        EditContext {
            agent: actor,
            memberships: derived.memberships.as_ref(),
            administrator: derived.administrator,
            permissions: derived.permissions,
            estate_staff: derived.estate_staff,
            allow_land_resell: true,
            tax_free: input.tax_free,
            deny_minors: false,
            deny_anonymous: false,
            contains: derived.contains.as_ref(),
        }
    }

    /// Every fixture case: the port buckets the request's rows exactly, runs
    /// the update gates and the transaction exactly, and stores exactly.
    #[test]
    fn every_case_matches_the_pin() {
        let fixture = fixture();
        assert_eq!(fixture.revision, PIN, "the fixture records the row's pin");
        assert!(
            fixture.cases.len() >= 33,
            "the fixture carries {} cases",
            fixture.cases.len()
        );
        for row in &fixture.cases {
            check_case(&fixture.users, row);
        }
    }

    fn check_case(users: &HashMap<String, String>, row: &Row) {
        let case = &row.input.id;
        assert_eq!(case, &row.observed.id, "the row's two halves agree");
        let actor = match row.input.actor.as_str() {
            "owner" => uuid(users, "parcelOwner"),
            "estate-owner" => uuid(users, "estateOwner"),
            "manager" => uuid(users, "manager"),
            "stranger" | "admin" | "member" => uuid(users, "stranger"),
            other => panic!("{case}: unknown actor {other}"),
        };
        let mut parcel = parcel_for(users, &row.input);
        let derived = context_from(users, &row.input, actor);
        let ctx = edit_context(&derived, &row.input, actor);

        // The request: `ClientOnParcelAccessListRequest` (672-681) looks the
        // parcel up and sends what `SendAccessList` (1075-1113) buckets. A
        // missing parcel answers nothing.
        if let Some(request) = &row.input.request {
            let observed =
                row.observed.replies.as_ref().unwrap_or_else(|| {
                    panic!("{case}: the pin answered, the row carries no replies")
                });
            // 1075-1077: `SendAccessList` reads neither the request's flags
            // nor its sequence — the fixture's request-flags-ignored case
            // asks with 0x1B and sequence 42, and every recorded reply still
            // carries the bucket flags. No recorded reply may carry the word
            // the request asked with.
            let asked = request.flags;
            assert!(
                observed.iter().all(|reply| reply.flags != asked),
                "{case}: a reply carried the request's flags {asked:#x} (sequence {})",
                request.sequence_id
            );
            let target = request.land_local_id.unwrap_or(row.observed.local_id);
            if target == parcel.local_id {
                let replies = list_replies(&parcel, REF_SECS);
                assert_eq!(
                    replies.len(),
                    observed.len(),
                    "{case}: the pin sent {} replies",
                    observed.len()
                );
                for (got, want) in replies.iter().zip(observed) {
                    assert_eq!(got.flags, want.flags, "{case}: reply flag");
                    assert_eq!(
                        want.local_id, row.observed.local_id,
                        "{case}: the reply names the parcel"
                    );
                    assert_eq!(
                        got.entries.len(),
                        want.entries.len(),
                        "{case}: reply {} carries {} entries",
                        want.flags,
                        want.entries.len()
                    );
                    for (entry, recorded) in got.entries.iter().zip(&want.entries) {
                        assert_eq!(
                            entry.agent,
                            uuid(users, &recorded.agent),
                            "{case}: reply {} entry agent",
                            want.flags
                        );
                        assert_eq!(
                            entry.expires,
                            absolute(recorded.expires_offset),
                            "{case}: reply {} entry expiry",
                            want.flags
                        );
                        // The stored flags travel as they are; the wire block's
                        // flag is the bucket's, which the frame stamps
                        // (LLClientView.cs 6907-6917) and the circuit test
                        // reads off the bytes.
                        assert_eq!(
                            entry.flags, recorded.entry_flags,
                            "{case}: reply {} entry flags",
                            want.flags
                        );
                    }
                }
            } else {
                assert!(
                    observed.is_empty(),
                    "{case}: a missing parcel answers nothing"
                );
            }
        } else {
            assert!(
                row.observed.replies.is_none(),
                "{case}: the case sends no request"
            );
        }

        // The updates: the gates (689-717), then `UpdateAccessList`
        // (1115-1172) on the parcel, with the pin's per-parcel transaction
        // cache. A stored step is the pin's `UpdateLandObject` (721-723)
        // having run: the swap and its one event.
        let mut transactions = ListTransactions::default();
        let updates = row.input.updates.clone().unwrap_or_default();
        assert_eq!(
            updates.len(),
            row.observed.steps.len(),
            "{case}: one step per update"
        );
        for (update, step) in updates.iter().zip(&row.observed.steps) {
            let mut work = parcel.clone();
            let stored = if !update_gate(update.flags, ctx.tax_free) {
                false
            } else {
                let required = required_powers(update.flags);
                // 713-714 is unreachable behind the mask gate; the pin
                // writes it, so the replay keeps both refusals as the one
                // false answer they are.
                if required == 0 || !can_edit_parcel_properties(&ctx, &work, required, false) {
                    false
                } else {
                    let entries: Vec<LandAccess> = update
                        .entries
                        .iter()
                        .map(|entry| LandAccess {
                            agent: uuid(users, &entry.agent),
                            // The handler (10846-10872) reads only the
                            // block's ID and Time, and `UpdateAccessList`
                            // stores the packet's masked word (1157-1162),
                            // never the block's flags: the replay hands the
                            // recorded block flags over and the stored rows
                            // must still be the masked word.
                            flags: entry.block_flags,
                            expires: absolute(entry.expires_offset),
                        })
                        .collect();
                    let outcome = update_access_list(
                        &mut work,
                        update.flags,
                        transaction(&update.transaction),
                        &entries,
                        &mut transactions,
                        0,
                    );
                    outcome.stored
                }
            };
            assert_eq!(stored, step.update_land_object, "{case}: stored");
            assert_eq!(
                step.land_object_updated_events,
                i32::from(stored),
                "{case}: the updated event fires once per store"
            );
            assert_eq!(work.flags, step.flags, "{case}: stored flags");
            assert_eq!(work.access.len(), step.access.len(), "{case}: stored rows");
            for (got, want) in work.access.iter().zip(&step.access) {
                assert_eq!(got.agent, uuid(users, &want.agent), "{case}: row agent");
                assert_eq!(
                    got.expires,
                    absolute(want.expires_offset),
                    "{case}: row expiry"
                );
                assert_eq!(got.flags, want.flags, "{case}: row flags");
            }
            parcel = work;
        }
    }

    /// The expiry rules of 1085 on their own: `> now` keeps, `== 0` keeps,
    /// `== now` and `< now` go, and the bucket test is equality, not a mask.
    #[test]
    fn the_expiry_and_bucket_rules_are_the_pins() {
        let users = fixture().users;
        let parcel = parcel_for(
            &users,
            &Input {
                id: "unit".into(),
                actor: "owner".into(),
                member: false,
                powers: 0,
                user_level: 0,
                group_owned: false,
                group_id: None,
                owner_id: None,
                seed_flags: None,
                seed: Some(vec![
                    Seed {
                        agent: "agentF".into(),
                        expires_offset: Some(60),
                        flags: ACCESS,
                    },
                    Seed {
                        agent: "agentA".into(),
                        expires_offset: Some(0),
                        flags: ACCESS,
                    },
                    Seed {
                        agent: "agentB".into(),
                        expires_offset: Some(-1),
                        flags: ACCESS,
                    },
                    Seed {
                        agent: "agentC".into(),
                        expires_offset: None,
                        flags: ACCESS,
                    },
                    Seed {
                        agent: "agentD".into(),
                        expires_offset: None,
                        flags: 3,
                    },
                ]),
                tax_free: false,
                estate_managers: false,
                no_permissions_module: false,
                request: None,
                updates: None,
            },
        );
        let future = uuid(&users, "agentF");
        let never = uuid(&users, "agentC");
        let [access, ban] = list_replies(&parcel, REF_SECS);
        assert_eq!(
            access
                .entries
                .iter()
                .map(|entry| entry.agent)
                .collect::<Vec<_>>(),
            vec![future, never],
            "the future and never rows stay; the row at `now`, the expired row \
             and the `Both` row do not"
        );
        assert_eq!(access.flags, ACCESS);
        assert_eq!(
            ban.entries,
            vec![LandAccess {
                agent: Uuid::nil(),
                flags: 0,
                expires: 0
            }],
            "the empty ban bucket is the one zero entry"
        );
        assert_eq!(ban.flags, BAN);
    }

    /// The transaction cache (1126-1152): a first or changed id clears, a
    /// matching id answers without refreshing, the 30-second expiry drops a
    /// stale id at the read, and the delete-all path removes the entry.
    #[test]
    fn the_transaction_cache_follows_the_pins_expiry() {
        let mut cache = ListTransactions::default();
        let t1 = Uuid::from_u128(0x7a1);
        let t2 = Uuid::from_u128(0x7a2);
        assert!(cache.take(ACCESS, t1, 0), "the first packet clears");
        assert!(!cache.take(ACCESS, t1, 29_999), "the same id appends");
        assert!(
            cache.take(ACCESS, t2, 29_999),
            "a different id clears and refreshes"
        );
        assert!(
            !cache.take(ACCESS, t2, 59_998),
            "t2's expiry runs from its own add: 29_999 ms old is still fresh"
        );
        assert!(
            cache.take(ACCESS, t2, 59_999),
            "t2 is gone at thirty seconds from its own add"
        );
        let mut cache = ListTransactions::default();
        assert!(cache.take(ACCESS, t1, 0));
        assert!(!cache.take(ACCESS, t1, 29_999));
        assert!(
            cache.take(ACCESS, t1, 30_000),
            "the id is gone at its expiry"
        );
        cache.remove(ACCESS);
        assert!(cache.take(ACCESS, t1, 30_001), "the delete-all removal");
    }

    /// The gates and the powers word (689-714): the mask refuses 0 and 4,
    /// `TaxFree` refuses every flag, and each bit asks its own power.
    #[test]
    fn the_gates_and_powers_are_the_pins() {
        assert!(!update_gate(0, false));
        assert!(!update_gate(4, false));
        assert!(!update_gate(1, true), "TaxFree keeps the stored lists");
        assert!(update_gate(0x1B, false));
        assert_eq!(required_powers(0), 0);
        assert_eq!(required_powers(4), 0);
        assert_eq!(required_powers(ACCESS), LAND_MANAGE_ALLOWED);
        assert_eq!(required_powers(BAN), LAND_MANAGE_BANNED);
        assert_eq!(required_powers(EXPERIENCE_ALLOW), LAND_MANAGE_ALLOWED);
        assert_eq!(required_powers(EXPERIENCE_BLOCK), LAND_MANAGE_BANNED);
        assert_eq!(
            required_powers(0x1B),
            LAND_MANAGE_ALLOWED | LAND_MANAGE_BANNED
        );
    }
}
