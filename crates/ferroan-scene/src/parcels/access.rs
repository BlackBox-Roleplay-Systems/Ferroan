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
//     1075-1113, UpdateAccessList 1115-1172, ExpireAccessList 2122-2150 with
//     the OnFrame 2080-2088 call that runs it every 50 frames,
//     m_listTransactions 64-65)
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

use ferroan_diag::{Kind, REGION_PARCEL_ACCESS_UPDATE, refuse};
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

/// The access and ban rows one parcel may hold when a `ParcelAccessListUpdate`
/// appends to the live list (Q651, `region.parcel-access-update`). The pin caps
/// none of the three paths that fill `Parcel.access`: `UpdateAccessList`
/// (1155-1165) appends without limit, and the region load and the archive load
/// are Ferroan's own bounds at the same 65,536 (`region.parcel-access`,
/// `oar.parcel-access`). The three share the value and not the scope — those
/// two count a region's rows on load and one load's parcel files, this one
/// counts a parcel — so the aggregate across parcels grown by updates is
/// bounded by none of them, which `docs/found/Q651.md` records as a residual
/// rather than closing here. Each row is 24 bytes in the stored vector, so the
/// cap is also a byte cap of about 1.5 MiB per parcel.
///
/// It counts live rows: an update the cap refuses first reaps the rows
/// `ExpireAccessList` (2122-2150) would have taken, so a parcel's list cannot
/// fill with rows no reply carries (1085) and refuse every later update while
/// its visible bucket is empty.
pub const MAX_PARCEL_ACCESS: usize = 65_536;

/// The reply's fixed wire bytes (Q651): the **four** bytes a `Low` message id
/// writes — `FF FF` and a big-endian `u16` (`ferroan-protocol`'s `MsgId::encode`,
/// `src/lib.rs` 70-81, and the generated `Msg::ID` for this packet is
/// `MsgId::Low(216)`) — `Data`'s 28 (AgentID 16, SequenceID 4, Flags 4,
/// LocalID 4) and the variable list's one-byte count, `message_template.msg`
/// 4892-4905. 33 and not 31: counting that id as two bytes under-reports
/// every refused bucket by two, and `circuit_tests` now asserts the exact
/// counts, which is what caught it.
const REPLY_FIXED_BYTES: usize = 33;
/// One `List` block: ID 16, Time 4, Flags 4 (4900-4905).
const REPLY_BLOCK_BYTES: usize = 24;

/// The largest access or ban bucket one `ParcelAccessListReply` carries under
/// `udp.datagram` (Q651). Ferroan's encoder bounds the raw payload plus the
/// six-byte header (`ferroan-client`'s `encode_payload`), so the budget is what
/// `MAX_DATAGRAM` leaves for the blocks. The pin sends this packet whole up to
/// 55 blocks and splits it from 56 up (`LLUDPServer.cs` 691-701), and since Q884
/// the circuit splits it the same way; this bound still refuses a bucket past
/// one datagram before the walk copies it, which `docs/found/Q884.md` leaves
/// open. `circuit_tests::the_access_list_reply_budget_constant_is_the_encoder_s_own`
/// pins the number against the encoder in both directions.
pub const MAX_REPLY_ENTRIES: usize = (ferroan_protocol::packet::MAX_DATAGRAM
    .saturating_sub(ferroan_protocol::packet::HEADER_SIZE)
    .saturating_sub(REPLY_FIXED_BYTES))
    / REPLY_BLOCK_BYTES;

/// The raw datagram bytes a bucket of `rows` blocks puts on the wire: the
/// header `encode_payload` adds, the reply's fixed bytes and one block per row.
/// It is the observed value a refused bucket reports under `udp.datagram`, and
/// the number the encoder's own check computes for the same message.
pub fn reply_datagram_bytes(rows: usize) -> usize {
    ferroan_protocol::packet::HEADER_SIZE + REPLY_FIXED_BYTES + REPLY_BLOCK_BYTES * rows
}

/// One reply bucket, as `SendAccessList` sends it: the access bucket then the
/// ban bucket (1098-1112), each with its own `AccessList` value as the flag.
#[derive(Debug, Clone, PartialEq)]
pub struct ListReply {
    /// `(uint)AccessList.Access` or `(uint)AccessList.Ban`. `SendLandAccessListData`
    /// stamps this value on every block of the packet, including the one zero
    /// entry an empty bucket sends (6907-6917).
    pub flags: u32,
    /// The entries in stored order. The parcel's local id is not part of the
    /// bucket: the frame reads the packet's `LocalID` (6899) off the parcel.
    /// An empty bucket arrives as the single zero entry `new LandAccessEntry()`
    /// (1100, 1108): a nil agent, expiry 0 and the unnamed flags value 0; the
    /// wire block's flags are the bucket's, not the entry's.
    ///
    /// A refused bucket (`overflow`) carries no entries at all, so a caller
    /// that ignores the flag cannot send a truncated bucket by mistake.
    pub entries: Vec<LandAccess>,
    /// Ferroan's guard, not the pin's (Q651): the bucket holds more unexpired
    /// rows than `udp.datagram` lets leave in one datagram, so the walk stopped
    /// copying it at `MAX_REPLY_ENTRIES` and the frame refuses this reply
    /// instead of building a message the encoder would drop. The pin has no
    /// such refusal — it splits the packet (1098-1112 send whatever the bucket
    /// holds), and since Q884 the circuit splits this one too, so the divergence
    /// `docs/found/Q651.md` records stands only above this bound.
    pub overflow: bool,
    /// The bucket's unexpired row count, the number `overflow` was decided on
    /// and the one the refusal reports as `udp.datagram`'s observed value.
    pub rows: usize,
}

/// `LandObject.SendAccessList` (1075-1113): the two buckets in the pin's
/// order, each empty bucket replaced by the one zero entry (1098-1112).
///
/// `now` is `Util.UnixTimeSinceEpoch()` (1078). A row goes when it is expired:
/// it stays only while `Expires > now || Expires == 0` (1085), so a row whose
/// expiry equals `now` is already gone. The bucket test is equality on the
/// stored flags (1087-1090), not a mask test: a row stored under `Both` (3) or
/// an experience flag joins neither bucket.
///
/// Ferroan's guard, not the pin's, is the `overflow` and `rows` pair: a bucket
/// holding more unexpired rows than `udp.datagram` lets leave in one datagram
/// is counted exactly and not copied, so the frame can refuse it before it
/// builds a message the encoder would drop.
pub fn list_replies(parcel: &Parcel, now: i32) -> [ListReply; 2] {
    let mut access: Vec<LandAccess> = Vec::new();
    let mut ban: Vec<LandAccess> = Vec::new();
    let mut rows = [0usize; 2];
    let mut over = [false; 2];
    for entry in &parcel.access {
        // 1085: the expiry keeps a future row and the never-expiring one.
        if entry.expires > now || entry.expires == 0 {
            let (target, row, overflow) = match entry.flags {
                ACCESS => (&mut access, &mut rows[0], &mut over[0]),
                BAN => (&mut ban, &mut rows[1], &mut over[1]),
                // 1091-1094: the pin buckets 8 and 0x10 into lists it never
                // sends (Q662), and every other stored value joins nothing.
                _ => continue,
            };
            // The count is exact even once the bucket is refused: it is the
            // number the readout reports.
            *row += 1;
            if *overflow || target.len() == MAX_REPLY_ENTRIES {
                // Ferroan's guard, not the pin's: past the budget the bucket
                // cannot leave in one datagram, so the walk stops copying it.
                // Counting here costs a comparison per row; copying a bucket
                // the encoder then drops costs the rows and the message.
                *overflow = true;
                continue;
            }
            target.push(entry.clone());
        }
    }
    [
        ListReply {
            flags: ACCESS,
            entries: bucket_entries(access, over[0]),
            overflow: over[0],
            rows: rows[0],
        },
        ListReply {
            flags: BAN,
            entries: bucket_entries(ban, over[1]),
            overflow: over[1],
            rows: rows[1],
        },
    ]
}

/// 1098-1105 and 1106-1112: an empty bucket goes as one zero entry, and a
/// refused bucket goes as nothing at all.
fn bucket_entries(entries: Vec<LandAccess>, overflow: bool) -> Vec<LandAccess> {
    if overflow {
        Vec::new()
    } else {
        or_zero_entry(entries)
    }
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
    ///
    /// It only reads. The pin's `Add` at 1128-1130 runs inside the lock on the
    /// one path that then stores `ParcelAccessList` (1155-1171), and Ferroan's
    /// cap refusal is a path the pin has no equivalent of, so the id is
    /// recorded by [`ListTransactions::record`] after the cap has decided. A
    /// first packet the cap refuses therefore leaves the cache as it found it,
    /// and the next packet of that transaction is still its first and still
    /// clears (Q651, `docs/found/Q651.md`).
    pub fn is_first(&self, flags: u32, transaction: Uuid, now_ms: u64) -> bool {
        match self.entries.get(&flags) {
            Some((id, added)) => {
                !(*id == transaction && now_ms.saturating_sub(*added) < TRANSACTION_EXPIRE_MS)
            }
            None => true,
        }
    }

    /// 1128-1130's `m_listTransactions.Add(flags, transactionID)`: the id the
    /// next packet of this transaction appends to. `update_access_list` calls
    /// it only once the update has decided to store, so a refused packet
    /// records nothing and an update that fits records exactly what the pin
    /// would have.
    pub fn record(&mut self, flags: u32, transaction: Uuid, now_ms: u64) {
        self.entries.insert(flags, (transaction, now_ms));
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

/// `LandObject.ExpireAccessList`'s removal predicate (LandObject.cs
/// 2126-2129): `entry.Expires != 0 && entry.Expires < now`, `now` being the
/// `Util.UnixTimeSinceEpoch()` (2125) that function reads and the one
/// `SendAccessList` reads at 1078 and `list_replies` takes.
///
/// It is `< now`, one second wider than the reply's keep rule at 1085
/// (`expires > now || expires == 0`): a row whose expiry equals `now` is
/// already out of every reply and still stored, and the next reap takes it.
/// `tests::the_reap_is_the_pins_removal_predicate` pins both edges.
pub fn removed_by_expiry(entry: &LandAccess, now: i32) -> bool {
    entry.expires != 0 && entry.expires < now
}

/// `LandObject.UpdateAccessList` (1115-1172) on the parcel the frame passes as
/// its work copy's source.
///
/// `entries` are the packet's blocks as the pin's handler builds them
/// (`LLClientView.HandleParcelAccessListUpdate` 10846-10872): the block's own
/// flags never reach a stored entry — 1157-1162 stores the packet's masked
/// flags on every entry — so only the agent and the expiry travel here.
///
/// `now_ms` is the monotonic instant the 30 s transaction window reads
/// (`ExpiringCacheOS.cs` 34-62); `now` is `Util.UnixTimeSinceEpoch()` in
/// seconds, the expiry clock, and only the guard below reads it.
pub fn update_access_list(
    parcel: &mut Parcel,
    flags: u32,
    transaction: Uuid,
    entries: &[LandAccess],
    transactions: &mut ListTransactions,
    now_ms: u64,
    now: i32,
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
    let first = transactions.is_first(flags, transaction, now_ms);
    if first {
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
    // Ferroan's guard, not the pin's (Q651, `region.parcel-access-update`):
    // 1155-1165 appends every entry of the packet with no cap, and a resend of
    // a transaction id inside its 30 s window appends again with no dedup
    // (1126-1152), so the stored list is the one quantity outside this packet
    // with no ceiling. Past `MAX_PARCEL_ACCESS` the update stores nothing: the
    // work copy goes with the refusal, the Use flags stay as they were, the
    // transaction cache keeps no id for the packet and the packet answers as
    // one the pin's own gates refuse does — no packet, the stored list
    // untouched. The delete-all path above runs before this and so is never
    // refused: it shrinks the list.
    //
    // The reap below belongs to the guard and runs only where the cap is the
    // thing in the way. The pin never lets expired rows stand: `OnFrame`
    // (2080-2088) calls `ExpireAccessList` every 50 frames and 2126-2129
    // removes a row whose expiry has passed, so whatever a parcel reaches on
    // the pin, it reaches on rows a reply still carries. Ferroan ports no
    // frame reaper — the ejection and alert the pin's reap also carries
    // (2135-2144) is enforcement, Q653 (P5.4c) — and a cap that counted rows
    // no reply ever sends (1085 drops them) would refuse every later update
    // while the visible bucket was empty. So an update the cap refuses first
    // drops exactly the rows the pin's reap would have dropped, on the work
    // copy, and measures the room again; a list still past the cap afterwards
    // is past it on live rows and refuses with the reap's count as observed.
    // An update that fits is never reaped, so a parcel holds what the viewer's
    // last update stored. `docs/found/Q651.md` records the divergence and the
    // two things the pin's reap does that this does not.
    let mut room = MAX_PARCEL_ACCESS.saturating_sub(work.len());
    if entries.len() > room {
        work.retain(|entry| !removed_by_expiry(entry, now));
        room = MAX_PARCEL_ACCESS.saturating_sub(work.len());
    }
    if entries.len() > room {
        refuse(
            REGION_PARCEL_ACCESS_UPDATE,
            Kind::Hard,
            MAX_PARCEL_ACCESS as u64,
            (work.len() + entries.len()) as u64,
            "land",
        );
        return UpdateOutcome::default();
    }
    // 1128-1130, and only now: the pin adds the transaction id inside the lock
    // on the one path that then stores, so a refused first packet must not have
    // recorded it. Recording after the cap is what keeps the next packet of a
    // refused transaction the first packet of that transaction — it clears the
    // rows it was meant to replace instead of appending onto them (Q651,
    // `docs/found/Q651.md`).
    if first {
        transactions.record(flags, transaction, now_ms);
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
    use std::sync::Arc;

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
            music_url: Arc::from(""),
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
            stored_bitmap: None,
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
            fixture.cases.len() >= 44,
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
                        // The fixture's reference second, the instant
                        // `absolute` measures the recorded offsets from. The
                        // guard's reap reads it and runs only inside the cap
                        // refusal, which no recorded case reaches; handing over
                        // the real instant rather than a sentinel keeps a case
                        // that did reach one a failure instead of a no-op.
                        REF_SECS,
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
    /// stale id at the read, and the delete-all path removes the entry. The
    /// read and the record are two calls here because they are two in
    /// `update_access_list`: `is_first` only reads, and `record` runs once the
    /// update has decided to store.
    #[test]
    fn the_transaction_cache_follows_the_pins_expiry() {
        let mut cache = ListTransactions::default();
        let t1 = Uuid::from_u128(0x7a1);
        let t2 = Uuid::from_u128(0x7a2);
        assert!(cache.is_first(ACCESS, t1, 0), "the first packet clears");
        cache.record(ACCESS, t1, 0);
        assert!(!cache.is_first(ACCESS, t1, 29_999), "the same id appends");
        assert!(
            cache.is_first(ACCESS, t2, 29_999),
            "a different id clears and refreshes"
        );
        cache.record(ACCESS, t2, 29_999);
        assert!(
            !cache.is_first(ACCESS, t2, 59_998),
            "t2's expiry runs from its own add: 29_999 ms old is still fresh"
        );
        assert!(
            cache.is_first(ACCESS, t2, 59_999),
            "t2 is gone at thirty seconds from its own add"
        );
        let mut cache = ListTransactions::default();
        assert!(cache.is_first(ACCESS, t1, 0));
        cache.record(ACCESS, t1, 0);
        assert!(!cache.is_first(ACCESS, t1, 29_999));
        assert!(
            cache.is_first(ACCESS, t1, 30_000),
            "the id is gone at its expiry"
        );
        cache.remove(ACCESS);
        assert!(cache.is_first(ACCESS, t1, 30_001), "the delete-all removal");

        // A read records nothing, which is the whole of what a refused first
        // packet leaves behind: the next packet of that transaction is a first
        // packet again. `the_stored_list_bound_refuses_an_update_past_its_live_rows`
        // measures it through the list the two packets leave.
        let reader = ListTransactions::default();
        assert!(reader.is_first(ACCESS, t1, 0));
        assert!(reader.is_first(ACCESS, t1, 1), "a read does not record");
        assert!(reader.is_first(BAN, t1, 1), "the entry is keyed by flags");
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

    /// A parcel carrying `rows` never-expiring access rows and nothing else,
    /// built directly so the two bound tests do not have to seed a fixture's
    /// user table.
    fn parcel_with_rows(rows: usize) -> Parcel {
        let mut parcel = parcel_for(
            &HashMap::new(),
            &Input {
                id: "bound".into(),
                actor: "owner".into(),
                member: false,
                powers: 0,
                user_level: 0,
                group_owned: false,
                group_id: None,
                owner_id: Some("11111111-1111-1111-1111-111111111111".into()),
                seed_flags: None,
                seed: None,
                tax_free: false,
                estate_managers: false,
                no_permissions_module: false,
                request: None,
                updates: None,
            },
        );
        parcel.access = (0..rows)
            .map(|index| LandAccess {
                agent: Uuid::from_u128(index as u128 + 1),
                flags: ACCESS,
                expires: 0,
            })
            .collect();
        parcel
    }

    /// The refusal count of one limit id, read off the diag metrics. The
    /// counters are process global, and exactly one test in this module drives
    /// each of the two ids below, so the delta is exact —
    /// `tests/bot_persistence_cap_readout.rs` is a separate binary for the case
    /// of six tests driving three caps, which this is not.
    fn refuse_hits(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(0)
    }

    /// `region.parcel-access-update` (Q651): the update past the cap stores
    /// nothing and leaves the parcel as it was, the delete-all that runs before
    /// the cap is never refused, and the update with a row of room stores. Each
    /// case counts the readout too, because a bound that refuses without
    /// reporting reads as zero.
    ///
    /// The last three cases are the cap's reap (the pin's `ExpireAccessList`,
    /// 2126-2129, on the work copy and only where the cap is in the way): a
    /// parcel full of rows the reap would take still accepts the update, a
    /// parcel past the cap on live rows still refuses and keeps every row, and
    /// an update that fits is never reaped. The two cases after them are what a
    /// refusal leaves in the transaction cache — nothing recorded and nothing
    /// taken back, so the next packet of a refused transaction is still a first
    /// packet and an id an earlier stored update recorded still appends. Every
    /// readout delta in this file stays in this one function, because the
    /// counters are process global and libtest runs these tests in parallel.
    #[test]
    fn the_stored_list_bound_refuses_an_update_past_its_live_rows() {
        let id = ferroan_diag::REGION_PARCEL_ACCESS_UPDATE;
        let entries = || {
            vec![
                LandAccess {
                    agent: Uuid::from_u128(0x61),
                    flags: 0,
                    expires: 0,
                },
                LandAccess {
                    agent: Uuid::from_u128(0x62),
                    flags: 0,
                    expires: 0,
                },
            ]
        };
        // The append path: the id is already the parcel's transaction, so the
        // clear at 1132-1139 does not run and the rows append as a resend
        // inside the window does. The record here stands for a packet that
        // stored, which is the only path the pin's `Add` (1128-1130) runs on.
        let appended = |transaction: Uuid| -> ListTransactions {
            let mut cache = ListTransactions::default();
            assert!(cache.is_first(ACCESS, transaction, 0));
            cache.record(ACCESS, transaction, 0);
            cache
        };

        // At the cap: refused, nothing stored, and the readout counts.
        let mut parcel = parcel_with_rows(MAX_PARCEL_ACCESS);
        let flags_before = parcel.flags;
        let hits = refuse_hits(id);
        let mut cache = appended(Uuid::from_u128(0x7a1));
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            Uuid::from_u128(0x7a1),
            &entries(),
            &mut cache,
            0,
            REF_SECS,
        );
        assert!(!outcome.stored, "the update past the cap stores nothing");
        assert!(!outcome.cleared);
        assert_eq!(
            parcel.access.len(),
            MAX_PARCEL_ACCESS,
            "the stored list is untouched"
        );
        assert_eq!(
            parcel.flags, flags_before,
            "the Use flags stay as they were"
        );
        assert_eq!(
            refuse_hits(id) - hits,
            1,
            "the refusal reported region.parcel-access-update"
        );

        // The delete-all path runs before the bound, so at the cap it still
        // clears the list and takes the transaction entry (1142-1151). The bit
        // is set by hand first, because the fixture's base flags do not carry
        // it and a clear of an unset bit would prove nothing.
        let mut parcel = parcel_with_rows(MAX_PARCEL_ACCESS);
        parcel.flags |= USE_ACCESS_LIST;
        let hits = refuse_hits(id);
        let mut cache = ListTransactions::default();
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            Uuid::from_u128(0x7b2),
            &[LandAccess {
                agent: Uuid::nil(),
                flags: 0,
                expires: 0,
            }],
            &mut cache,
            0,
            REF_SECS,
        );
        assert!(
            outcome.stored && outcome.cleared,
            "the delete-all is never refused"
        );
        assert!(parcel.access.is_empty(), "the list is cleared");
        assert_eq!(
            parcel.flags & USE_ACCESS_LIST,
            0,
            "the Use bit clears with it (1145-1146)"
        );
        assert_eq!(
            refuse_hits(id) - hits,
            0,
            "a shrinking update reports nothing"
        );

        // One row of room: the update that lands exactly on the cap stores.
        let mut parcel = parcel_with_rows(MAX_PARCEL_ACCESS - 2);
        let hits = refuse_hits(id);
        let mut cache = appended(Uuid::from_u128(0x7a3));
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            Uuid::from_u128(0x7a3),
            &entries(),
            &mut cache,
            0,
            REF_SECS,
        );
        assert!(outcome.stored, "the update with a row of room stores");
        assert_eq!(parcel.access.len(), MAX_PARCEL_ACCESS);
        assert_ne!(
            parcel.flags & USE_ACCESS_LIST,
            0,
            "the stored update turns the Use bit on (1168-1169)"
        );
        assert_eq!(
            refuse_hits(id) - hits,
            0,
            "the update that fits reports nothing"
        );

        // A parcel whose every row expired ten seconds before the fixture's
        // instant: rows the pin's reap takes (2126-2129) and no reply carries
        // (1085). At the cap the reap runs before the refusal is decided, so
        // the parcel is not full of rows that block every later update.
        let stale = |rows: usize| -> Parcel {
            let mut parcel = parcel_with_rows(rows);
            for entry in &mut parcel.access {
                entry.expires = REF_SECS - 10;
            }
            parcel
        };
        let mut parcel = stale(MAX_PARCEL_ACCESS);
        let hits = refuse_hits(id);
        let mut cache = appended(Uuid::from_u128(0x7c4));
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            Uuid::from_u128(0x7c4),
            &entries(),
            &mut cache,
            0,
            REF_SECS,
        );
        assert!(
            outcome.stored,
            "a parcel full of expired rows still accepts the update"
        );
        assert_eq!(
            parcel
                .access
                .iter()
                .map(|row| row.agent)
                .collect::<Vec<_>>(),
            vec![Uuid::from_u128(0x61), Uuid::from_u128(0x62)],
            "the reap left the packet's two rows and took the rest"
        );
        assert_ne!(
            parcel.flags & USE_ACCESS_LIST,
            0,
            "the stored update turns the Use bit on (1168-1169)"
        );
        assert_eq!(refuse_hits(id) - hits, 0, "a reaped update reports nothing");

        // The reap does not carry a refusal through: 136 of the 65,536 rows are
        // expired and go, but 255 new rows — the most one packet's single-byte
        // count carries — still do not fit the 65,400 that stay, so the refusal
        // stands and not one stored row went with it.
        const EXPIRED_ROWS: usize = 136;
        let mut parcel = parcel_with_rows(MAX_PARCEL_ACCESS);
        for entry in parcel.access.iter_mut().take(EXPIRED_ROWS) {
            entry.expires = REF_SECS - 10;
        }
        let many = || {
            (0..255u128)
                .map(|index| LandAccess {
                    agent: Uuid::from_u128(index + 0x1000),
                    flags: 0,
                    expires: 0,
                })
                .collect::<Vec<_>>()
        };
        let hits = refuse_hits(id);
        let mut cache = appended(Uuid::from_u128(0x7c5));
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            Uuid::from_u128(0x7c5),
            &many(),
            &mut cache,
            0,
            REF_SECS,
        );
        assert!(
            !outcome.stored,
            "a parcel past the cap on live rows is still refused"
        );
        assert_eq!(
            parcel.access.len(),
            MAX_PARCEL_ACCESS,
            "the refusal stores nothing, reaped rows included"
        );
        assert_eq!(
            parcel.access[0].expires,
            REF_SECS - 10,
            "the expired row the reap would have taken is still stored"
        );
        assert_eq!(
            refuse_hits(id) - hits,
            1,
            "the refusal reported region.parcel-access-update"
        );

        // One row of room and the whole list expired: the update fits, so the
        // reap never runs and the rows a fitting update passes over are left
        // exactly as they were. This is the case that tells a reap standing
        // where the cap is apart from one that reaps every update.
        let mut parcel = stale(MAX_PARCEL_ACCESS - 2);
        let hits = refuse_hits(id);
        let mut cache = appended(Uuid::from_u128(0x7c6));
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            Uuid::from_u128(0x7c6),
            &entries(),
            &mut cache,
            0,
            REF_SECS,
        );
        assert!(outcome.stored, "the update that fits stores");
        assert_eq!(parcel.access.len(), MAX_PARCEL_ACCESS);
        assert_eq!(
            parcel.access[0].expires,
            REF_SECS - 10,
            "the expired rows a fitting update passes over are left alone"
        );
        assert_eq!(refuse_hits(id) - hits, 0, "nothing is reported");

        // What a refusal leaves in the transaction cache. The pin adds the id
        // at 1128-1130 inside the lock on the one path that then stores
        // `ParcelAccessList` (1155-1171) and takes it back out on the
        // delete-all (1149), so the pin has no path where a recorded id meets a
        // list that did not change. Ferroan's cap is such a path, and an id
        // recorded before the cap decided would make the next packet of that
        // transaction an append onto the rows it was meant to replace.
        //
        // The shape is the reachable one: 65,400 live ban rows and 100 live
        // access rows, then a fresh access transaction whose first packet
        // carries 255 entries — the most its one-byte count holds, and the same
        // set the reap case above refuses with. The clear at 1132-1139 drops
        // the 100, 136 rows of room stay, 255 do not fit and not one row has an
        // expiry for the reap to take, so the packet is refused. A continuation
        // of 30 entries on the same id inside the 30 s window then has to be a
        // first packet again and clear the 100; with the id left recorded it
        // instead fits the 36 rows of room and appends onto them — the 255 gone
        // and the list still the one it was supposed to replace.
        const BAN_ROWS: usize = 65_400;
        const OLD_ROWS: usize = 100;
        const CONTINUATION: usize = 30;
        // A parcel of `ban` live ban rows and then `access` live access rows,
        // agents 1..=ban+access and every expiry 0, so the reap has nothing to
        // take and the cap is reached by live rows. `parcel_with_rows` seeds
        // every row with the access word, so moving the first `ban` to the ban
        // word leaves the rest under the word an access packet's clear drops.
        let mixed = |ban: usize, access: usize| -> Parcel {
            let mut parcel = parcel_with_rows(ban + access);
            for row in parcel.access.iter_mut().take(ban) {
                row.flags = BAN;
            }
            parcel
        };
        let mut parcel = mixed(BAN_ROWS, OLD_ROWS);
        let continuation = || {
            (0..CONTINUATION as u128)
                .map(|index| LandAccess {
                    agent: Uuid::from_u128(index + 0x2000),
                    flags: 0,
                    expires: 0,
                })
                .collect::<Vec<_>>()
        };
        let transaction = Uuid::from_u128(0x7c7);
        let mut cache = ListTransactions::default();
        let hits = refuse_hits(id);
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            transaction,
            &many(),
            &mut cache,
            0,
            REF_SECS,
        );
        assert!(
            !outcome.stored,
            "the transaction's first packet is refused at the cap"
        );
        assert_eq!(
            parcel.access.len(),
            BAN_ROWS + OLD_ROWS,
            "the refusal stores nothing, the 100 old rows included"
        );
        assert_eq!(
            refuse_hits(id) - hits,
            1,
            "the refusal reported region.parcel-access-update"
        );

        // The continuation: thirty entries, one second into the window, on the
        // id the refused packet carried.
        let hits = refuse_hits(id);
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            transaction,
            &continuation(),
            &mut cache,
            1_000,
            REF_SECS,
        );
        assert!(
            outcome.stored,
            "the continuation fits the 136 rows the clear left"
        );
        let want = (0..CONTINUATION as u128)
            .map(|index| Uuid::from_u128(index + 0x2000))
            .collect::<Vec<_>>();
        let stored_access = parcel
            .access
            .iter()
            .filter(|row| row.flags == ACCESS)
            .map(|row| row.agent)
            .collect::<Vec<_>>();
        assert_eq!(
            stored_access, want,
            "the continuation cleared the 100 rows it was meant to replace and \
             stored its own thirty, so a refused first packet recorded no id"
        );
        assert_eq!(
            parcel.access.len(),
            BAN_ROWS + CONTINUATION,
            "the list is the ban rows and the continuation, and nothing else"
        );
        assert_eq!(
            refuse_hits(id) - hits,
            0,
            "the continuation that fits reports nothing"
        );

        // The same no-op on the other side of the cache: a refusal must not
        // disturb an id an earlier **stored** update recorded either. 1126-1152
        // appends on a matched id, and an undo written as a `remove` on the
        // refusal would drop that id and turn the resend below into a clear the
        // pin does not perform — the thirty rows the stored update put there
        // would go with it. So the record runs after the cap rather than the
        // entry being taken back out, and this is the case that tells the two
        // apart.
        let mut parcel = mixed(BAN_ROWS, 0);
        let first_id = Uuid::from_u128(0x7c8);
        let other_id = Uuid::from_u128(0x7c9);
        let resend = || {
            (0..5u128)
                .map(|index| LandAccess {
                    agent: Uuid::from_u128(index + 0x3000),
                    flags: 0,
                    expires: 0,
                })
                .collect::<Vec<_>>()
        };
        let mut cache = ListTransactions::default();
        let hits = refuse_hits(id);
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            first_id,
            &continuation(),
            &mut cache,
            0,
            REF_SECS,
        );
        assert!(
            outcome.stored,
            "the thirty entries fit the 136 rows of room the ban list leaves"
        );
        assert_eq!(
            refuse_hits(id) - hits,
            0,
            "the update that fits reports nothing"
        );

        // A different transaction id on the same parcel, refused at the cap for
        // the same 255 entries the case above refuses with.
        let hits = refuse_hits(id);
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            other_id,
            &many(),
            &mut cache,
            1_000,
            REF_SECS,
        );
        assert!(
            !outcome.stored,
            "the other transaction's first packet is refused at the cap"
        );
        assert_eq!(
            refuse_hits(id) - hits,
            1,
            "the refusal reported region.parcel-access-update"
        );

        // The first transaction's id, resent two seconds into its window: a
        // matched id appends (1126-1152), so the thirty stored rows stand and
        // the five join them.
        let hits = refuse_hits(id);
        let outcome = update_access_list(
            &mut parcel,
            ACCESS,
            first_id,
            &resend(),
            &mut cache,
            2_000,
            REF_SECS,
        );
        assert!(outcome.stored, "the resend fits the room it has");
        let want = (0..CONTINUATION as u128)
            .map(|index| Uuid::from_u128(index + 0x2000))
            .chain((0..5u128).map(|index| Uuid::from_u128(index + 0x3000)))
            .collect::<Vec<_>>();
        let stored_access = parcel
            .access
            .iter()
            .filter(|row| row.flags == ACCESS)
            .map(|row| row.agent)
            .collect::<Vec<_>>();
        assert_eq!(
            stored_access, want,
            "the refused update left the recorded id alone, so the resend appended \
             onto the rows the stored update put there"
        );
        assert_eq!(
            parcel.access.len(),
            BAN_ROWS + CONTINUATION + 5,
            "the list is the ban rows, the stored thirty and the resend's five"
        );
        assert_eq!(
            refuse_hits(id) - hits,
            0,
            "the resend that fits reports nothing"
        );
    }

    /// `LandObject.ExpireAccessList`'s removal predicate on its own
    /// (2126-2129): the absolute 0 never goes, a passed expiry goes, and the
    /// edge is the pin's `<` and not `<=`. The edge is the case that matters.
    /// A row whose expiry equals `now` is already out of every reply — 1085
    /// keeps `> now` — and still stored, so a reap written with `<=`, or
    /// lifted from the reply's rule, would drop a row the pin keeps.
    #[test]
    fn the_reap_is_the_pins_removal_predicate() {
        let row = |expires: i32| LandAccess {
            agent: Uuid::from_u128(1),
            flags: ACCESS,
            expires,
        };
        assert!(
            !removed_by_expiry(&row(0), REF_SECS),
            "the absolute 0 is the never-expiring row and never goes"
        );
        assert!(
            removed_by_expiry(&row(REF_SECS - 1), REF_SECS),
            "an expiry a second past goes"
        );
        assert!(
            !removed_by_expiry(&row(REF_SECS), REF_SECS),
            "the boundary stays: 2128 removes `< now`, not `<= now`"
        );
        assert!(
            !removed_by_expiry(&row(REF_SECS + 1), REF_SECS),
            "a future row stays"
        );
        assert!(
            removed_by_expiry(&row(i32::MIN), REF_SECS),
            "the most negative expiry goes"
        );
    }

    /// `udp.datagram`'s block budget on the reply side: a bucket past
    /// `MAX_REPLY_ENTRIES` is refused before it is copied — its rows are counted
    /// exactly and it carries no entries — while the bucket that fits is
    /// untouched, and the other bucket is never affected by either.
    #[test]
    fn the_reply_budget_refuses_a_bucket_past_it() {
        let parcel = parcel_with_rows(MAX_REPLY_ENTRIES + 1);
        let [access, ban] = list_replies(&parcel, REF_SECS);
        assert!(access.overflow, "the bucket past the budget is refused");
        assert_eq!(
            access.rows,
            MAX_REPLY_ENTRIES + 1,
            "the refused bucket's count is exact"
        );
        assert!(
            access.entries.is_empty(),
            "a refused bucket carries no entries, so no caller can send a \
             truncated bucket by ignoring the flag"
        );
        assert!(!ban.overflow);
        assert_eq!(ban.rows, 0);
        assert_eq!(
            ban.entries,
            vec![LandAccess {
                agent: Uuid::nil(),
                flags: 0,
                expires: 0
            }],
            "the empty ban bucket is still the one zero entry"
        );

        let parcel = parcel_with_rows(MAX_REPLY_ENTRIES);
        let [access, _ban] = list_replies(&parcel, REF_SECS);
        assert!(!access.overflow, "the budget itself is not refused");
        assert_eq!(access.rows, MAX_REPLY_ENTRIES);
        assert_eq!(access.entries.len(), MAX_REPLY_ENTRIES);
        assert_eq!(
            access.entries.last().map(|entry| entry.agent),
            Some(Uuid::from_u128(MAX_REPLY_ENTRIES as u128)),
            "stored order is kept to the last row"
        );
    }
}
