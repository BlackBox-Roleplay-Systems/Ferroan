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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleEstateChangeInfo 2216-2277: the pre-write `lastallowEnvOvr` read
//       2218, the nine flag tests 2220-2266, the store 2268, the environment
//       clear guard 2270-2273, the trigger 2275 and the detail packet 2277;
//       handleEstateChangeInfoCap 2280-2306: the pre-write read 2287, the
//       seven assignments 2289-2298, the store 2300, the clear guard
//       2301-2302 and the trigger 2304)
//   Source/OpenSim.Region.ClientStack.LindenCaps/EstateChangeInfo.cs
//     (ProcessRequest 132-196: the seven required keys 171-175, the negated
//       `override_public_access` 176-180 and the optional
//       `override_environment` 182-184 whose defaults are the live settings)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate flag write: the nine `EstateSettings` assignments
//! `HandleEstateChangeInfo` makes from one UDP bit word, and the seven
//! `handleEstateChangeInfoCap` makes from the `EstateChangeInfo` cap's body.
//!
//! Both handlers are the same shape and this module carries the part they
//! share. Each reads `AllowEnvironmentOverride` **before** it assigns
//! anything (2218, 2287) — that read is the guard's first half and the only
//! ordering dependency in either body, since no assignment reads another
//! field — then assigns, then calls
//! `Scene.EstateDataService.StoreEstateSettings` (2268, 2300), then clears
//! the parcel environments when the override went from allowed to disallowed
//! (2270-2273, 2301-2302), then raises `TriggerEstateInfoChange` (2275,
//! 2304). Only the UDP path ends with a packet: 2277 sends
//! `SendDetailedEstateData`, the one `estateupdateinfo`, and **not**
//! `SendEstateLists`, so the four `setaccess` lists belong to `getinfo`
//! (495-499) and not to this write.
//!
//! The two handlers' assignment orders differ — the UDP path runs
//! `PublicAccess`, `TaxFree`, `AllowEnvironmentOverride`,
//! `AllowDirectTeleport`, `DenyAnonymous`, `DenyIdentified`, `DenyTransacted`,
//! `AllowVoice`, `DenyMinors` (2220-2266) and the cap's runs `PublicAccess`,
//! `AllowDirectTeleport`, `DenyAnonymous`, `AllowVoice`, `TaxFree`,
//! `DenyMinors`, `AllowEnvironmentOverride` (2289-2298) — and neither is
//! observable: every assignment writes one field and reads nothing, the
//! fields are independent, and the one read that does happen (2218, 2287)
//! precedes both. [`EstateFlagWrite::apply`] walks the UDP order for both.
//!
//! The cap's `TaxFree` is the pin's double negation and is **not** simplified
//! here. `EstateChangeInfo.cs` 178 seeds `overridePublicAccess` with
//! `!EstateSettings.TaxFree`, 179-180 replaces it with `!tmp.AsBoolean()` when
//! the key is present, and 2296 assigns it straight to `TaxFree`. So a body
//! that carries `override_public_access` writes its negation, and a body
//! without it writes `!TaxFree` — which flips the stored bit. The UDP path's
//! bit `0x20` is the same inversion in the other direction (2226-2229: the bit
//! set stores `false`). Both are recorded, and the fixture measures them.
//!
//! `StoreEstateSettings` (2268, 2300) is not this row's: TASKS.md P5.13f says
//! the store swap waits on P2.0e4.w4, so the write lands on the live model
//! only. `TriggerEstateInfoChange` (2275, 2304) raises `OnEstateInfoChange`,
//! whose one subscriber in the pin is `EstateModule.OnEstateInfoChange`
//! (`EstateModule.cs` 206-214) handing the estate to
//! `m_EstateConnector.SendUpdateEstate` — the estate connector, P5.17c
//! (Q725), which the region layer drives from the cap's completion rather
//! than the scene. There is no arm for it here and
//! [docs/found/Q716.md](../../../docs/found/Q716.md) records that.

use crate::region_info::EstateInfo;
use uuid::Uuid;

/// The nine `EstateSettings` bits the two estate flag handlers write, in
/// [`HandleEstateChangeInfo`]'s source order (2220-2266).
///
/// `deny_identified` and `deny_transacted` are `Option` because the cap's
/// handler (2280-2306) does not assign them: the UDP packet writes both from
/// its bits `0x01000000` and `0x02000000` under the pin's own comments "no
/// longer in used, may be reassigned" (2246, 2252), and the cap leaves the
/// stored values alone. `None` means "this handler does not assign it", which
/// [`EstateFlagWrite::apply`] skips; it is not a third value of the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EstateFlagWrite {
    /// `EstateSettings.PublicAccess` (213), from bit `0x00008000` (2220-2223)
    /// or `is_externally_visible` (2289).
    pub public_access: bool,
    /// `EstateSettings.TaxFree` (206). Bit `0x00000020` **inverts** (2226-2229,
    /// "taxfree is now !AllowAccessOverride (note the negate)"); the cap writes
    /// the negated `override_public_access` (2296).
    pub tax_free: bool,
    /// `EstateSettings.AllowEnviromentOverride` (242, the column's spelling),
    /// from bit `0x00000200` (2231-2234) or `override_environment` (2298).
    pub allow_environment_override: bool,
    /// `EstateSettings.AllowDirectTeleport` (148), from bit `0x00100000`
    /// (2236-2239) or `allow_direct_teleport` (2290).
    pub allow_direct_teleport: bool,
    /// `EstateSettings.DenyAnonymous` (155), from bit `0x00800000`
    /// (2241-2244) or `deny_anonymous` (2292).
    pub deny_anonymous: bool,
    /// `EstateSettings.DenyIdentified` (163), from bit `0x01000000`
    /// (2247-2250). The cap does not assign it.
    pub deny_identified: Option<bool>,
    /// `EstateSettings.DenyTransacted` (171), from bit `0x02000000`
    /// (2253-2256). The cap does not assign it.
    pub deny_transacted: Option<bool>,
    /// `EstateSettings.AllowVoice` (141), from bit `0x10000000` (2258-2261) or
    /// `allow_voice_chat` (2293). An input to Phase 6 (P6.4c).
    pub allow_voice: bool,
    /// `EstateSettings.DenyMinors` (235), from bit `0x40000000` (2263-2266) or
    /// `deny_age_unverified` (2297).
    pub deny_minors: bool,
}

/// What one estate flag write did, for the two callers and the read-back.
///
/// The nine settings themselves are not carried: the live model is the record
/// of them and [`TerrainFrame::region_info_state`]
/// (`crate::frame`) reads it back, so a second copy here could only disagree.
///
/// [`TerrainFrame::region_info_state`]: crate::TerrainFrame::region_info_state
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EstateFlagWriteOutcome {
    /// The environment clear ran: `lastallowEnvOvr && LandChannel != null &&
    /// !AllowEnvironmentOverride` (2270-2273) on the UDP path and
    /// `lastallowEnvOvr && !allowEnvironmentOverride` (2301-2302) on the cap's.
    ///
    /// The two guards differ in their middle term and the difference is not
    /// observable here. `Scene.ClearAllParcelEnvironments` (`Scene.cs`
    /// 6334-6342) opens with `if(LandChannel is not null && envM is not null)`
    /// and answers nothing when either is null, so a region with no land
    /// channel clears nothing whatever the UDP guard's extra term says; and
    /// Ferroan's frame holds no land channel of its own — the parcel map is
    /// the land channel's rows — so the term is the map's presence, which both
    /// guards then share.
    pub environments_cleared: bool,
    /// Parcels whose stored environment version moved, and so got
    /// `UpdateLandObject` and, in the pin, `SendLandUpdateToAvatarsOverMe`
    /// (`LandObject.StoreEnvironment` 2152-2168: the version is set to `-1`
    /// for a null environment and the two calls run only when
    /// `lastVersion != LandData.EnvironmentVersion`). A parcel that held no
    /// environment already carries `-1` and is not counted. The count is
    /// every parcel that moved: the frame budgets the per-parcel send walk at
    /// `region.estate-clear-walks` and drops the walks past it, while the
    /// clear itself — the map replacement every moved parcel got — is not
    /// budgeted.
    pub parcels_cleared: usize,
    /// `estateupdateinfo` packets queued for the requester (2277). Zero on the
    /// cap path, which sends no packet at all.
    pub detail_packets: usize,
}

/// The nine bits of `parms1`, in the order and with the inversions the pin
/// writes them (2220-2266).
///
/// `parms2` is not read here or anywhere: the delegate takes it (2216's fourth
/// parameter) and the body never uses it. The circuit still converts it,
/// because the pin converts it inside the same `if` before it raises the event
/// and a word that will not convert throws, so it changes what the packet
/// does.
impl EstateFlagWrite {
    /// `HandleEstateChangeInfo`'s nine tests (2220-2266), each an `if` on one
    /// bit of `parms1` with a `true` and a `false` branch, so every bit sets
    /// its field one way or the other and no field keeps its previous value.
    /// Bit `0x00000020` stores `TaxFree = false` when set (2226-2227).
    pub fn from_parms(parms1: u32) -> Self {
        Self {
            public_access: bit(parms1, 0x0000_8000),
            tax_free: !bit(parms1, 0x0000_0020),
            allow_environment_override: bit(parms1, 0x0000_0200),
            allow_direct_teleport: bit(parms1, 0x0010_0000),
            deny_anonymous: bit(parms1, 0x0080_0000),
            deny_identified: Some(bit(parms1, 0x0100_0000)),
            deny_transacted: Some(bit(parms1, 0x0200_0000)),
            allow_voice: bit(parms1, 0x1000_0000),
            deny_minors: bit(parms1, 0x4000_0000),
        }
    }

    /// The assignments in the pin's UDP order (2220-2266), skipping a field
    /// this handler does not assign.
    ///
    /// The order is the UDP handler's for both handlers, as the module document
    /// records: no assignment reads another field, and the one read that does
    /// happen precedes both bodies.
    pub fn apply(self, estate: &mut EstateInfo) {
        estate.public_access = self.public_access;
        estate.tax_free = self.tax_free;
        estate.allow_environment_override = self.allow_environment_override;
        estate.allow_direct_teleport = self.allow_direct_teleport;
        estate.deny_anonymous = self.deny_anonymous;
        if let Some(deny_identified) = self.deny_identified {
            estate.deny_identified = deny_identified;
        }
        if let Some(deny_transacted) = self.deny_transacted {
            estate.deny_transacted = deny_transacted;
        }
        estate.allow_voice = self.allow_voice;
        estate.deny_minors = self.deny_minors;
    }
}

/// The seven settings `handleEstateChangeInfoCap` (`EstateManagementModule.cs`
/// 2280-2306) assigns, with the two its caller reads as defaults from the live
/// estate left `None`.
///
/// `EstateChangeInfo.cs` 176-184 reads both defaults **before** it calls the
/// handler, and the handler reads `lastallowEnvOvr` before it assigns anything
/// (2287), so all three reads precede all seven writes. Ferroan's live estate
/// sits on the frame thread and the cap on the HTTP thread, so the resolution
/// happens once, at the top of the frame's handler, and not as a second round
/// trip: [`EstateCapWrite::resolve`] is that read, and it runs before
/// [`EstateFlagWrite::apply`] touches the model.
///
/// `TaxFree` is the pin's double negation and is not simplified. 178 seeds
/// `overridePublicAccess` with `!EstateSettings.TaxFree`, 179-180 replaces it
/// with `!tmp.AsBoolean()` when the key is present, and 2296 assigns it
/// straight — so a body carrying the key writes its negation and a body
/// without it writes `!TaxFree`, which **flips** the stored bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EstateCapWrite {
    /// `is_externally_visible` → `PublicAccess` (2289).
    pub public_access: bool,
    /// `allow_direct_teleport` → `AllowDirectTeleport` (2290).
    pub allow_direct_teleport: bool,
    /// `deny_anonymous` → `DenyAnonymous` (2292).
    pub deny_anonymous: bool,
    /// `allow_voice_chat` → `AllowVoice` (2293).
    pub allow_voice: bool,
    /// The negated `override_public_access` (176-180), or `None` when the body
    /// carries no such key and 2296 stores `!TaxFree`.
    pub tax_free: Option<bool>,
    /// `deny_age_unverified` → `DenyMinors` (2297).
    pub deny_minors: bool,
    /// `override_environment` → `AllowEnvironmentOverride` (2298), or `None`
    /// when the body carries no such key and 182 keeps the live value, which
    /// also makes the clear guard at 2301 unable to fire.
    pub allow_environment_override: Option<bool>,
}

impl EstateCapWrite {
    /// The three reads the pin makes before it assigns (178, 182 and 2287),
    /// resolved against `estate` as it stands, into the nine-field write
    /// [`EstateFlagWrite::apply`] takes.
    ///
    /// `DenyIdentified` and `DenyTransacted` come back `None`: the cap's
    /// handler never assigns them (2280-2306), so the live values stand.
    pub fn resolve(self, estate: &EstateInfo) -> EstateFlagWrite {
        EstateFlagWrite {
            public_access: self.public_access,
            tax_free: self.tax_free.unwrap_or(!estate.tax_free),
            allow_environment_override: self
                .allow_environment_override
                .unwrap_or(estate.allow_environment_override),
            allow_direct_teleport: self.allow_direct_teleport,
            deny_anonymous: self.deny_anonymous,
            deny_identified: None,
            deny_transacted: None,
            allow_voice: self.allow_voice,
            deny_minors: self.deny_minors,
        }
    }
}

/// One estate flag write's inputs, from either handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstateFlagInput {
    /// `HandleEstateChangeInfo` (2216-2277): the nine flags of one `parms1`
    /// word, then the one `estateupdateinfo` packet to `agent` carrying
    /// `invoice` (2277). `parms2` is converted at the circuit and dropped: the
    /// delegate takes it (2216) and the body never reads it.
    Udp {
        /// The nine flags `parms1` names.
        write: EstateFlagWrite,
        /// The viewer the packet goes to — the one that sent it,
        /// `remoteClient` at 2277, and not a fan-out.
        agent: Uuid,
        /// The invoice the packet echoes back, `MethodData.Invoice` (2277).
        invoice: Uuid,
    },
    /// `handleEstateChangeInfoCap` (2280-2306): the seven settings and no
    /// packet, which is TASKS.md P5.13f's "The detailed packet stays on the
    /// UDP path".
    Cap(EstateCapWrite),
}

/// `(parms1 & mask) != 0` (2220 and the eight beside it).
fn bit(parms1: u32, mask: u32) -> bool {
    (parms1 & mask) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The nine fields in [`EstateFlagWrite`]'s declaration order.
    fn nine(
        write: &EstateFlagWrite,
    ) -> (
        bool,
        bool,
        bool,
        bool,
        bool,
        Option<bool>,
        Option<bool>,
        bool,
        bool,
    ) {
        (
            write.public_access,
            write.tax_free,
            write.allow_environment_override,
            write.allow_direct_teleport,
            write.deny_anonymous,
            write.deny_identified,
            write.deny_transacted,
            write.allow_voice,
            write.deny_minors,
        )
    }

    /// The field names in the same order, so a failure names the field that
    /// moved and not only its position.
    const NAMES: [&str; 9] = [
        "public_access",
        "tax_free",
        "allow_environment_override",
        "allow_direct_teleport",
        "deny_anonymous",
        "deny_identified",
        "deny_transacted",
        "allow_voice",
        "deny_minors",
    ];

    /// The pin's own nine bit literals — 2220, 2226, 2231, 2236, 2241, 2247,
    /// 2253, 2258 and 2263 — each with the position its field holds in
    /// [`NAMES`].
    const BITS: [(u32, usize); 9] = [
        (0x0000_8000, 0),
        (0x0000_0020, 1),
        (0x0000_0200, 2),
        (0x0010_0000, 3),
        (0x0080_0000, 4),
        (0x0100_0000, 5),
        (0x0200_0000, 6),
        (0x1000_0000, 7),
        (0x4000_0000, 8),
    ];

    /// Each of the nine bits on its own moves exactly its own field and no
    /// other, measured against the zero word.
    ///
    /// Per field and not as one struct compare: a whole-struct compare cannot
    /// say which field moved, and a decode that **dropped** one of the nine
    /// leaves that field equal in the zero word and in every single-bit word
    /// alike, which the loop reads as "did not move" and refuses.
    ///
    /// What the loop cannot see is a decode that inverts a field at **both**
    /// ends. 2226-2227 stores `TaxFree` as the negation of its bit, so reading
    /// the bit straight moves `tax_free` on every row the pin's read moves it
    /// on, and every comparison against the zero word still agrees — measured,
    /// not argued: the battery's `taxfree-negate` ran green against the loop
    /// alone. The two whole-word anchors below are the recorded rows that catch
    /// it, and they are 2226-2227's own two branches.
    #[test]
    fn each_bit_alone_moves_exactly_its_own_field() {
        // `estatechange zero` (p1=0) stores `taxfree=True`, the bit clear's
        // branch, and `estatechange max` (p1=4294967295) stores `taxfree=
        // False`, the bit set's. An inverted read answers the other one to
        // each, and no comparison inside the loop below can tell the two.
        assert!(
            EstateFlagWrite::from_parms(0).tax_free,
            "2226-2227's else branch stores TaxFree true on the zero word"
        );
        assert!(
            !EstateFlagWrite::from_parms(u32::MAX).tax_free,
            "2226-2227's then branch stores TaxFree false on the all-ones word"
        );
        let zero = EstateFlagWrite::from_parms(0);
        for (mask, index) in BITS {
            let got = EstateFlagWrite::from_parms(mask);
            let moved = [
                got.public_access != zero.public_access,
                got.tax_free != zero.tax_free,
                got.allow_environment_override != zero.allow_environment_override,
                got.allow_direct_teleport != zero.allow_direct_teleport,
                got.deny_anonymous != zero.deny_anonymous,
                got.deny_identified != zero.deny_identified,
                got.deny_transacted != zero.deny_transacted,
                got.allow_voice != zero.allow_voice,
                got.deny_minors != zero.deny_minors,
            ];
            for (position, field) in moved.iter().enumerate() {
                if position == index {
                    assert!(*field, "bit {mask:#010x} did not move {}", NAMES[position]);
                } else {
                    assert!(
                        !*field,
                        "bit {mask:#010x} moved {} when only {} moves",
                        NAMES[position], NAMES[index]
                    );
                }
            }
        }
    }

    /// The zero word: every bit clear, so `PublicAccess` false, `TaxFree`
    /// **true** (2226-2229's `else`) and the other seven false.
    #[test]
    fn the_zero_word_tax_free_is_true() {
        let write = EstateFlagWrite::from_parms(0);
        assert!(!write.public_access);
        assert!(
            write.tax_free,
            "2226-2229 stores TaxFree = true when bit 0x20 is clear"
        );
        assert!(!write.allow_environment_override);
        assert!(!write.allow_direct_teleport);
        assert!(!write.deny_anonymous);
        assert_eq!(write.deny_identified, Some(false));
        assert_eq!(write.deny_transacted, Some(false));
        assert!(!write.allow_voice);
        assert!(!write.deny_minors);
    }

    /// Every bit outside the nine moves nothing: the word with all nine clear
    /// and all twenty-three others set answers the zero word exactly, and the
    /// all-ones word answers the word with only the nine set.
    #[test]
    fn every_bit_outside_the_nine_moves_nothing() {
        let outside = !0x0000_8000u32
            & !0x0000_0020
            & !0x0000_0200
            & !0x0010_0000
            & !0x0080_0000
            & !0x0100_0000
            & !0x0200_0000
            & !0x1000_0000
            & !0x4000_0000;
        assert_ne!(
            outside,
            u32::MAX,
            "the nine masks must leave bits outside them"
        );
        assert_eq!(
            nine(&EstateFlagWrite::from_parms(outside)),
            nine(&EstateFlagWrite::from_parms(0)),
            "a bit the handler does not test moved a field"
        );
        let mut only_nine = 0u32;
        for (mask, _) in BITS {
            only_nine |= mask;
        }
        assert_eq!(
            nine(&EstateFlagWrite::from_parms(u32::MAX)),
            nine(&EstateFlagWrite::from_parms(only_nine)),
            "the twenty-three untested bits moved a field between the two extremes"
        );
    }

    /// `apply` writes the seven the cap's handler assigns and leaves the two
    /// it does not (2280-2306), on a model that starts somewhere else.
    #[test]
    fn apply_leaves_the_two_the_cap_does_not_assign() {
        // Every one of the nine starts where this write does not put it, so a
        // field the cap never assigns is told apart from one it does: the
        // seven it assigns all move, and `DenyIdentified` and `DenyTransacted`
        // hold the value they were seeded with.
        let mut estate = EstateInfo {
            public_access: true,
            tax_free: false,
            allow_environment_override: true,
            allow_direct_teleport: true,
            deny_anonymous: true,
            deny_identified: true,
            deny_transacted: true,
            allow_voice: true,
            deny_minors: true,
            ..Default::default()
        };
        let write = EstateFlagWrite {
            public_access: false,
            tax_free: true,
            allow_environment_override: false,
            allow_direct_teleport: false,
            deny_anonymous: false,
            deny_identified: None,
            deny_transacted: None,
            allow_voice: false,
            deny_minors: false,
        };
        write.apply(&mut estate);
        assert!(!estate.public_access);
        assert!(estate.tax_free);
        assert!(
            estate.deny_identified,
            "2280-2306 never assigns DenyIdentified"
        );
        assert!(
            estate.deny_transacted,
            "2280-2306 never assigns DenyTransacted"
        );
        assert!(!estate.allow_environment_override);
        assert!(!estate.allow_direct_teleport);
        assert!(!estate.deny_anonymous);
        assert!(!estate.allow_voice);
        assert!(!estate.deny_minors);
    }

    /// The UDP write assigns all nine, including the two the cap leaves: the
    /// word with all nine masks set moves all nine off a model that starts at
    /// the opposite of every one of them, `TaxFree` to false because 2226-2229
    /// stores the negation.
    #[test]
    fn apply_writes_all_nine_on_the_udp_path() {
        let mut estate = EstateInfo {
            public_access: false,
            tax_free: true,
            allow_environment_override: false,
            allow_direct_teleport: false,
            deny_anonymous: false,
            deny_identified: false,
            deny_transacted: false,
            allow_voice: false,
            deny_minors: false,
            ..Default::default()
        };
        let mut nine_bits = 0u32;
        for (mask, _) in BITS {
            nine_bits |= mask;
        }
        assert_eq!(
            nine_bits, 0x5390_8220,
            "the nine masks are not the word the recording's `nine-word` row answers"
        );
        EstateFlagWrite::from_parms(nine_bits).apply(&mut estate);
        assert!(estate.public_access);
        assert!(
            !estate.tax_free,
            "2226-2229 stores TaxFree = false when bit 0x20 is set"
        );
        assert!(estate.allow_environment_override);
        assert!(estate.allow_direct_teleport);
        assert!(estate.deny_anonymous);
        assert!(estate.deny_identified);
        assert!(estate.deny_transacted);
        assert!(estate.allow_voice);
        assert!(estate.deny_minors);
    }
}
