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
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (ClientParcelBuyPass 556-669)
//   Source/OpenSim.Region.OptionalModules/World/Currency/DTLNSLMoneyModule.cs
//     (the MoneyTransactionType mirror comment 122-160: LandPassSale = 5006,
//     150; the file's own TransactionType enum carries the same value, 101)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// AccessList.Access 1 follows OpenMetaverse at libopenmetaverse
// a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b (NuGet UtopiaSkye.OpenMetaverse
// 1.2.9), the same reading `parcels::access`'s header records, and the
// oracle's recorded `move_money` row pins the 5006 the pin's own enum
// answers. The string formats follow .NET's en-US custom numeric formats
// ("0.###", "0.##" and the plain integer), measured by
// `tools/access-list-oracle` at the pin.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `LandManagementModule.ClientParcelBuyPass` (556-669): the parcel pass
//! purchase behind the UDP `ParcelBuyPass` (Q712).
//!
//! The handler's trivial refusals run in the pin's order (563-588): a
//! missing parcel or LandData, `PassHours == 0` (571), the owner buying the
//! parcel's own pass (574), a `TaxFree` estate (577), and the parcel's
//! `UsePassList` flag unset (587) each return without a word. Only the
//! group-owned parcel speaks before the flag check (581-585), with the
//! spelling the pin carries. Past the gates the handler finds the target's
//! own `Access` row — flags equality, so a `Both` or `Ban` row of the target
//! is not a match (592-598) — and reads the expiry the parcel grants
//! (599-600): `expires` is `(int)(3600.0 * PassHours + 0.5)` seconds, and a
//! row whose expiry is the absolute 0 is the never-expiring grant the pin
//! refuses to replace (604-608). A row leaving more than a quarter of the
//! grant on the table (`currenttime > (int)(0.25 * expires + 0.5)`, 610-611)
//! answers the hours, minutes or seconds form of the already-have-a-pass
//! alert (613-621) and returns; the grant otherwise carries the row's
//! remainder into the new expiry when that remainder is positive (626-633).
//!
//! The money path (634-661) is the second half: a priced pass with a module
//! registered asks `AmountCovered`, then `MoveMoney` with the
//! `LandPassSale` type and the description whose unclosed quote is the pin's
//! own (648); a false answer speaks the insufficient-funds or the
//! payment-failed alert, both modal (644, 652), and stores nothing. The pin
//! runs that exchange on its `WorkManager` pool; the frame runs it inline —
//! D6 keeps the scene's stores on the frame thread, and the shipped
//! module's answers are pure. A price of 0, or no module, grants directly
//! (663-668): the priced grant with no module is the pin's behaviour, which
//! section 5's question 17 decided Ferroan keeps.
//!
//! The grant replaces the target's row and appends the new one (656-658,
//! 665-667), so the stored order moves the target's row to the end, and the
//! pin's `TriggerLandObjectUpdated` (659, 668) is the land-stored event the
//! frame's map replace stands in for. This module is the pure half; the
//! frame composes it with the parcel map, the estate's `TaxFree`, the money
//! module and the alert send in
//! `crate::frame::scene_buy_parcel_pass`.
//!
//! The bounds are the pin's, and this row adds none: the packet is the
//! protocol's fixed 46-byte shape, the local id is an `i32` map lookup, the
//! alert texts are formatted from bounded inputs, and the stored list grows
//! by one row per call exactly as the pin's does — a cap here would be a
//! refusal the pin lacks. The grant is the fourth writer that fills
//! `Parcel.access` beside the three Q651 bounded;
//! [D-Q712](../../../../docs/decisions/D-Q712-the-pass-grant-adds-no-bound.md)
//! records the exemption. The integer arithmetic wraps as the pin's
//! unchecked `int` does (599-633); the two casts truncate as C#'s `(int)`
//! does, except that a value past `i32` saturates here where the pin's
//! conversion is undefined, an input no shipped parcel carries.

use crate::parcels::LandAccess;
use uuid::Uuid;

/// `SendAgentAlertMessage`'s group-owned refusal (583), spelling and all:
/// the pin's `suported` is the text.
pub const GROUP_OWNED_ALERT: &str = "pass to group owned parcel not suported";

/// The never-expiring row's refusal (606).
pub const ALREADY_ALLOWED_ALERT: &str = "You already have access to parcel";

/// The failed `MoveMoney`'s alert (652).
pub const PAYMENT_FAILED_ALERT: &str =
    "Sorry pass payment processing failed, please try again later";

/// `MoneyTransactionType.LandPassSale` (5006), the type the handler passes
/// to `MoveMoney` (650).
pub const LAND_PASS_SALE: i32 = 5006;

/// Everything `ClientParcelBuyPass` reads off the parcel, the estate and the
/// clock. `name` and `region_name` are the two the money path's alert and
/// description interpolate (640, 644, 648).
#[derive(Clone, Copy)]
pub struct PassInput<'a> {
    /// `ldata.PassHours` (571, 590, 600, 648).
    pub pass_hours: f32,
    /// `ldata.PassPrice`, the `cost` of 590.
    pub pass_price: i32,
    /// `ldata.OwnerID` (574) and the `MoveMoney` receiver (650).
    pub owner: Uuid,
    /// `ldata.IsGroupOwned` (581).
    pub group_owned: bool,
    /// `ldata.Flags` (587).
    pub flags: u32,
    /// `m_scene.RegionInfo.EstateSettings.TaxFree` (577).
    pub tax_free: bool,
    /// `ldata.Name` (648).
    pub name: &'a str,
    /// `m_scene.RegionInfo.RegionName` (640).
    pub region_name: &'a str,
    /// `ldata.ParcelAccessList` (592, 604-611).
    pub access: &'a [LandAccess],
    /// `targetID`, the buyer (574, 595, 628).
    pub target: Uuid,
    /// `Util.UnixTimeSinceEpoch()` (599).
    pub now: i32,
}

/// What the handler does for one input: the silent return, one alert, the
/// entry a no-money grant stores, or the exchange the money path runs before
/// storing it.
#[derive(Debug, PartialEq)]
pub enum PassStep {
    /// A trivial refusal (564-588): no alert, no entry, no money call.
    Refuse,
    /// One `SendAgentAlertMessage` (583, 606, 614-621), then the return.
    /// The five non-money alerts are not modal.
    Alert { text: String, modal: bool },
    /// The entry the grant stores (626-633), with the index of the target's
    /// own row it replaces (656, 665) — `cost == 0` or no module (635).
    Grant {
        entry: LandAccess,
        remove: Option<usize>,
    },
    /// `cost != 0` with a module (634-635): ask `AmountCovered(target, cost)`,
    /// then `MoveMoney(target, owner, cost, LAND_PASS_SALE, description)`
    /// (642-650), and run [`money_step_outcome`] on the answers. The
    /// description is 648's, unclosed quote and all.
    Money {
        cost: i32,
        description: String,
        entry: LandAccess,
        remove: Option<usize>,
    },
}

/// What the money path's two answers decide (642-660).
#[derive(Debug, PartialEq)]
pub enum MoneyOutcome {
    /// `MoveMoney` answered true: store the step's entry (656-660). The
    /// shipped module moves nothing, so the buyer's balance stays where it
    /// was — 0 under it (SampleMoneyModule.cs 780-783, 868-871).
    Grant,
    /// The alert (644 or 652) and the return; nothing stores. Both are
    /// modal, as the pin's two calls pass `true`.
    Alert { text: String, modal: bool },
}

/// `ClientParcelBuyPass`'s decision (556-669) up to the money exchange.
/// `has_money_module` is the pin's `mm is not null` (634-635): the region's
/// registration of the module, which Ferroan's [`MoneyModule::enabled`]
/// carries (ferroan-scene's `money` field).
///
/// [`MoneyModule::enabled`]: crate::money::MoneyModule::enabled
pub fn buy_pass_step(input: &PassInput, has_money_module: bool) -> PassStep {
    // 571-572: no pass hours, no pass. The equality is the pin's; a NaN
    // PassHours passes it there and here alike.
    if input.pass_hours == 0.0 {
        return PassStep::Refuse;
    }
    // 574-575: the owner does not buy the parcel's own pass.
    if input.owner == input.target {
        return PassStep::Refuse;
    }
    // 577-578: the TaxFree estate sells nothing.
    if input.tax_free {
        return PassStep::Refuse;
    }
    // 581-585: group-owned parcels refuse in words, before the flag check.
    if input.group_owned {
        return PassStep::Alert {
            text: GROUP_OWNED_ALERT.to_owned(),
            modal: false,
        };
    }
    // 587-588: the parcel must ask for passes.
    if input.flags & crate::parcels::edit::flags::USE_PASS_LIST == 0 {
        return PassStep::Refuse;
    }
    // 590.
    let cost = input.pass_price;
    // 592-598: the target's own Access row — flags equality, so a Both or
    // Ban row of the target is not a match.
    let idx = input.access.iter().position(|entry| {
        entry.flags == crate::parcels::access::ACCESS && entry.agent == input.target
    });
    // 599-600: the handler's clock and the grant's length in seconds,
    // truncated as C#'s `(int)` truncates the double sum.
    let now = input.now;
    let expires = (3600.0_f64 * f64::from(input.pass_hours) + 0.5_f64) as i32;
    // 601.
    let mut currenttime = -1;
    if let Some(index) = idx {
        // 604-608: the absolute 0 is the never-expiring grant; the pin
        // refuses to replace it.
        if input.access[index].expires == 0 {
            return PassStep::Alert {
                text: ALREADY_ALLOWED_ALERT.to_owned(),
                modal: false,
            };
        }
        // 610: the row's remainder, wrapping as the pin's unchecked int
        // does.
        currenttime = input.access[index].expires.wrapping_sub(now);
        // 611: more than a quarter of the grant left on the table.
        let threshold = (0.25_f32 * expires as f32 + 0.5_f32) as i32;
        if currenttime > threshold {
            // 613-621: the hours, minutes or seconds form, each .NET custom
            // numeric format over the pin's own float division.
            let text = if currenttime > 3600 {
                format!(
                    "You already have a pass valid for {} hours",
                    dotnet_fixed(currenttime as f32 / 3600.0_f32, 3)
                )
            } else if currenttime > 60 {
                format!(
                    "You already have a pass valid for {} minutes",
                    dotnet_fixed(currenttime as f32 / 60.0_f32, 2)
                )
            } else {
                format!("You already have a pass valid for {currenttime} seconds")
            };
            return PassStep::Alert { text, modal: false };
        }
    }
    // 626-633: the entry, carrying the row's remainder when it is positive.
    let mut entry = LandAccess {
        agent: input.target,
        flags: crate::parcels::access::ACCESS,
        expires: now.wrapping_add(expires),
    };
    if currenttime > 0 {
        entry.expires = entry.expires.wrapping_add(currenttime);
    }
    // 634-635: the priced pass with a module takes the money path.
    if cost != 0 && has_money_module {
        // 648: the description's unclosed quote after the region is the
        // pin's own; `{2:0.###}` formats PassHours.
        let description = format!(
            "Parcel '{}' at region '{} {} hours access pass",
            input.name,
            input.region_name,
            dotnet_fixed(input.pass_hours, 3)
        );
        return PassStep::Money {
            cost,
            description,
            entry,
            remove: idx,
        };
    }
    // 663-668: the price is 0 or no module is registered; the grant is direct.
    PassStep::Grant { entry, remove: idx }
}

/// The money path's two answers (642-660): `covered` is `AmountCovered`'s,
/// `moved` is `MoveMoney`'s.
pub fn money_step_outcome(region_name: &str, covered: bool, moved: bool) -> MoneyOutcome {
    // 642-646.
    if !covered {
        return MoneyOutcome::Alert {
            text: format!("Insufficient funds in region '{region_name}' money system"),
            modal: true,
        };
    }
    // 650-654.
    if !moved {
        return MoneyOutcome::Alert {
            text: PAYMENT_FAILED_ALERT.to_owned(),
            modal: true,
        };
    }
    MoneyOutcome::Grant
}

/// .NET's custom numeric format for these three calls: round the value's
/// exact decimal expansion to `decimals` places **half away from zero**,
/// drop trailing zeros and the point, and keep at least one integer digit
/// ("0.###" and "0.##"; the seconds branch formats the plain integer and
/// never comes here).
///
/// The away-from-zero tie rule is the pin's own, measured: the oracle's
/// `description-tie` row records `0.0625f` — binary exact, so the fourth
/// decimal is exactly 5 — formatted as `0.063`, where Rust's precision
/// formatting answers `0.062` (half to even). The other two inputs cannot
/// tie: integer seconds over 3600 or 60 never land exactly on a
/// `(10n+5)/10000` or `(10n+5)/1000` boundary, whose denominators carry a
/// factor of 5 a binary rational cannot, but `PassHours` is any float the
/// parcel row carries, so the tie path is real and the measurement decides
/// it.
///
/// The scaling is exact: an `f32`'s mantissa is 24 bits and `10^decimals`
/// for these two precisions contributes 10 bits, so `value * scale` is an
/// `f64` product of at most 34 significant bits, and the fraction compares
/// against one half exactly.
fn dotnet_fixed(value: f32, decimals: usize) -> String {
    let scale = 10f64.powi(decimals as i32);
    let scaled = f64::from(value) * scale;
    let floor = scaled.floor();
    let fraction = scaled - floor;
    // Half away from zero: up for a positive tie, down (more negative) for
    // a negative one, which `floor` already is.
    let rounded = if fraction > 0.5 || (fraction == 0.5 && scaled >= 0.0) {
        floor + 1.0
    } else {
        floor
    };
    // The rounded value is an integer of at most a few digits; the i64 cast
    // is exact for every input the handler formats.
    let units = rounded as i64;
    let sign = if units < 0 { "-" } else { "" };
    let magnitude = units.unsigned_abs();
    let whole = magnitude / (scale as u64);
    let part = magnitude % (scale as u64);
    if part == 0 {
        format!("{sign}{whole}")
    } else {
        let digits = format!("{part:0decimals$}");
        let digits = digits.trim_end_matches('0');
        format!("{sign}{whole}.{digits}")
    }
}

/// The oracle fixture's shape, shared by the two replays of it: the pure one
/// in [`tests`] and the frame-level one in
/// `crate::frame::tests::buy_parcel_pass_replay`. The schema is what
/// `tools/access-list-oracle` writes under `buy_pass` in
/// `fixtures/access-list/observations.json`: the case's input as the oracle's
/// `PassCase` record serialises it (nulls where a nullable field went unset,
/// the aliases the case names in `actor` and the seeds), and the observed
/// half as `ObservePass` returns it — the keys are the anonymous property
/// names the tool writes, so `localId` is camelCase and `module_registered`
/// and its neighbours keep the underscores the serializer's policy leaves.
#[cfg(test)]
pub(crate) mod fixture {
    use serde::Deserialize;
    use std::collections::HashMap;
    use std::path::Path;
    use uuid::Uuid;

    /// `LandData`'s own default flags (LandData.cs 60-64), the value the
    /// oracle's cases start from when the input leaves `seedFlags` null.
    pub const BASE_FLAGS: u32 = 0x2800_204b;

    /// The pin the fixture records at: Pin10, the row's pin.
    pub const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    pub fn fixture_path() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/access-list/observations.json")
    }

    pub fn load() -> PassFixture {
        let text = std::fs::read_to_string(fixture_path()).expect("the fixture reads");
        serde_json::from_str(&text).expect("the fixture parses")
    }

    #[derive(Deserialize)]
    pub struct PassFixture {
        pub revision: String,
        pub users: HashMap<String, String>,
        pub buy_pass: Vec<PassRow>,
    }

    #[derive(Deserialize)]
    pub struct PassRow {
        pub input: PassCaseInput,
        pub observed: PassObserved,
    }

    /// The recorded input. The nullable case fields serialize as null, and
    /// the oracle's LandData default (0, 0) is what the replay reads for
    /// them, as `ObservePass` writes it.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct PassCaseInput {
        pub id: String,
        pub actor: String,
        pub pass_hours: Option<f32>,
        pub pass_price: Option<i32>,
        pub seed_flags: Option<u32>,
        pub group_owned: bool,
        pub owner_id: Option<String>,
        pub tax_free: bool,
        pub seed: Option<Vec<PassSeed>>,
        pub money: String,
        pub land_local_id: Option<i32>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct PassSeed {
        pub agent: String,
        pub expires_offset: Option<i32>,
        pub flags: u32,
    }

    /// The recorded outcome. The keys are the anonymous property names the
    /// oracle writes: the two it spells camelCase itself (`localId`), and
    /// the rest as written (`module_registered` and its neighbours) — the
    /// serializer's camelCase policy lowercases a first letter and leaves
    /// the underscores.
    #[derive(Deserialize)]
    pub struct PassObserved {
        pub id: String,
        #[serde(rename = "localId")]
        pub local_id: i32,
        pub alerts: Vec<PassAlert>,
        pub money: Option<Vec<PassMoneyCall>>,
        pub module_registered: bool,
        pub balance_after: Option<i32>,
        pub access: Vec<PassStored>,
        pub land_object_updated_events: i32,
    }

    #[derive(Clone, Debug, Deserialize, PartialEq)]
    pub struct PassAlert {
        pub text: String,
        pub modal: bool,
    }

    #[derive(Clone, Debug, Deserialize, PartialEq)]
    pub struct PassMoneyCall {
        pub method: String,
        pub agent: String,
        #[serde(default)]
        pub to: Option<String>,
        pub amount: i32,
        #[serde(rename = "type", default)]
        pub transaction_type: Option<i32>,
        #[serde(default)]
        pub text: Option<String>,
    }

    /// A stored row as the oracle records it: `expiresOffset` null for the
    /// never-expiring row. The camelCase key needs the rename; without it
    /// serde would silently read the missing field as None.
    #[derive(Clone, Debug, Deserialize, PartialEq)]
    #[serde(rename_all = "camelCase")]
    pub struct PassStored {
        pub agent: String,
        pub expires_offset: Option<i32>,
        pub flags: u32,
    }

    /// `ActorId` (the oracle's own resolver): the alias the case names
    /// resolves to the id the call carries. Names outside the alias table
    /// read from the users map, as `User` does for the seeds.
    pub fn actor_id(users: &HashMap<String, String>, actor: &str) -> Uuid {
        match actor {
            "owner" => uuid(users, "parcelOwner"),
            "estate-owner" => uuid(users, "estateOwner"),
            "manager" => uuid(users, "manager"),
            "stranger" | "admin" | "member" => uuid(users, "stranger"),
            other => uuid(users, other),
        }
    }

    pub fn uuid(users: &HashMap<String, String>, name: &str) -> Uuid {
        let text = users
            .get(name)
            .unwrap_or_else(|| panic!("the fixture's users carry {name}"));
        Uuid::parse_str(text).unwrap_or_else(|error| panic!("the fixture's {name} parses: {error}"))
    }

    /// The name a stored or called id carries in the fixture.
    pub fn name_of(users: &HashMap<String, String>, id: Uuid) -> String {
        users
            .iter()
            .find_map(|(name, text)| {
                (Uuid::parse_str(text).is_ok_and(|known| known == id)).then(|| name.clone())
            })
            .unwrap_or_else(|| panic!("the fixture's users carry {id}"))
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{
        BASE_FLAGS, PIN, PassAlert, PassMoneyCall, PassRow, PassStored, actor_id, load, name_of,
        uuid,
    };
    use super::*;
    use std::collections::HashMap;

    /// The fixed instant the replay seeds its offsets from, as
    /// `parcels::access`'s replay uses.
    const REF_SECS: i32 = 1_700_000_000;

    /// `ParcelFlags.UsePassList` over a parcel's base flags.
    const PASS_FLAGS: u32 = crate::parcels::edit::flags::USE_PASS_LIST;

    fn input<'a>(target: Uuid, access: &'a [LandAccess]) -> PassInput<'a> {
        PassInput {
            pass_hours: 1.0,
            pass_price: 0,
            owner: Uuid::from_u128(0xa1),
            group_owned: false,
            flags: PASS_FLAGS,
            tax_free: false,
            name: "Your Parcel",
            region_name: "Fixture",
            access,
            target,
            now: REF_SECS,
        }
    }

    #[test]
    fn the_trivial_refusals_stay_silent() {
        let target = Uuid::from_u128(1);
        let empty: Vec<LandAccess> = Vec::new();
        // PassHours 0 (571).
        let mut case = input(target, &empty);
        case.pass_hours = 0.0;
        assert_eq!(buy_pass_step(&case, true), PassStep::Refuse);
        // The owner (574).
        let case = input(case.owner, &empty);
        assert_eq!(buy_pass_step(&case, true), PassStep::Refuse);
        // TaxFree (577).
        let mut case = input(target, &empty);
        case.tax_free = true;
        assert_eq!(buy_pass_step(&case, true), PassStep::Refuse);
        // UsePassList unset (587).
        let mut case = input(target, &empty);
        case.flags = 0x2800_204b;
        assert_eq!(buy_pass_step(&case, true), PassStep::Refuse);
        // The order: the owner and TaxFree run before the group-owned alert
        // (574, 577 before 581), and the alert before the flag check (581
        // before 587).
        let mut case = input(target, &empty);
        case.owner = target;
        case.group_owned = true;
        assert_eq!(buy_pass_step(&case, true), PassStep::Refuse);
        let mut case = input(target, &empty);
        case.tax_free = true;
        case.group_owned = true;
        assert_eq!(buy_pass_step(&case, true), PassStep::Refuse);
        let mut case = input(target, &empty);
        case.group_owned = true;
        case.flags = 0;
        assert_eq!(
            buy_pass_step(&case, true),
            PassStep::Alert {
                text: "pass to group owned parcel not suported".to_owned(),
                modal: false
            }
        );
    }

    #[test]
    fn the_grant_carries_the_expiry_and_replaces_the_rows() {
        let target = Uuid::from_u128(1);
        let empty: Vec<LandAccess> = Vec::new();
        // The plain grant: one hour from now.
        assert_eq!(
            buy_pass_step(&input(target, &empty), false),
            PassStep::Grant {
                entry: LandAccess {
                    agent: target,
                    flags: 1,
                    expires: REF_SECS + 3600,
                },
                remove: None,
            }
        );
        // A fractional grant: (int)(3600.0*0.5+0.5) = 1800 (600).
        let mut case = input(target, &empty);
        case.pass_hours = 0.5;
        assert_eq!(
            buy_pass_step(&case, false),
            PassStep::Grant {
                entry: LandAccess {
                    agent: target,
                    flags: 1,
                    expires: REF_SECS + 1800,
                },
                remove: None,
            }
        );
        // The remainder joins and the row's index comes back (632-633, 656).
        let other = Uuid::from_u128(2);
        let access = vec![
            LandAccess {
                agent: target,
                flags: 1,
                expires: REF_SECS + 300,
            },
            LandAccess {
                agent: other,
                flags: 1,
                expires: REF_SECS + 86_400,
            },
        ];
        assert_eq!(
            buy_pass_step(&input(target, &access), false),
            PassStep::Grant {
                entry: LandAccess {
                    agent: target,
                    flags: 1,
                    expires: REF_SECS + 3900,
                },
                remove: Some(0),
            }
        );
        // A past remainder does not join (632), and the row still goes.
        let access = vec![LandAccess {
            agent: target,
            flags: 1,
            expires: REF_SECS - 600,
        }];
        assert_eq!(
            buy_pass_step(&input(target, &access), false),
            PassStep::Grant {
                entry: LandAccess {
                    agent: target,
                    flags: 1,
                    expires: REF_SECS + 3600,
                },
                remove: Some(0),
            }
        );
        // The FindIndex predicate is flags equality (595): a Both row (3)
        // and a Ban row (2) of the target are not matches, and the purchase
        // adds a second row for the target.
        for flags in [2u32, 3] {
            let access = vec![LandAccess {
                agent: target,
                flags,
                expires: REF_SECS + 3600,
            }];
            assert_eq!(
                buy_pass_step(&input(target, &access), false),
                PassStep::Grant {
                    entry: LandAccess {
                        agent: target,
                        flags: 1,
                        expires: REF_SECS + 3600,
                    },
                    remove: None,
                },
                "a row under flags {flags} is not an Access match"
            );
        }
    }

    #[test]
    fn the_never_expiring_row_and_the_quarter_rule() {
        let target = Uuid::from_u128(1);
        // The absolute 0 (604-608).
        let access = vec![LandAccess {
            agent: target,
            flags: 1,
            expires: 0,
        }];
        assert_eq!(
            buy_pass_step(&input(target, &access), false),
            PassStep::Alert {
                text: "You already have access to parcel".to_owned(),
                modal: false
            }
        );
        // The quarter rule's three forms and its boundary. The thresholds:
        // PassHours 3 -> expires 10800, threshold 2700; PassHours 2 ->
        // expires 7200, threshold 1800; PassHours 1 -> expires 3600,
        // threshold 900; PassHours 0.05 -> expires 180, threshold 45.
        let quarter = |hours: f32, remainder: i32| {
            let access = vec![LandAccess {
                agent: target,
                flags: 1,
                expires: REF_SECS + remainder,
            }];
            let mut case = input(target, &access);
            case.pass_hours = hours;
            buy_pass_step(&case, false)
        };
        assert_eq!(
            quarter(3.0, 9000),
            PassStep::Alert {
                text: "You already have a pass valid for 2.5 hours".to_owned(),
                modal: false
            }
        );
        assert_eq!(
            quarter(2.0, 4800),
            PassStep::Alert {
                text: "You already have a pass valid for 1.333 hours".to_owned(),
                modal: false
            }
        );
        assert_eq!(
            quarter(1.0, 1800),
            PassStep::Alert {
                text: "You already have a pass valid for 30 minutes".to_owned(),
                modal: false
            }
        );
        assert_eq!(
            quarter(1.0, 901),
            PassStep::Alert {
                text: "You already have a pass valid for 15.02 minutes".to_owned(),
                modal: false
            }
        );
        assert_eq!(
            quarter(0.05, 50),
            PassStep::Alert {
                text: "You already have a pass valid for 50 seconds".to_owned(),
                modal: false
            }
        );
        // currenttime == threshold is not ">": the pass buys (611, 632-633).
        assert_eq!(
            quarter(1.0, 900),
            PassStep::Grant {
                entry: LandAccess {
                    agent: target,
                    flags: 1,
                    expires: REF_SECS + 4500,
                },
                remove: Some(0),
            }
        );
        // One under the threshold buys as well.
        assert_eq!(
            quarter(1.0, 899),
            PassStep::Grant {
                entry: LandAccess {
                    agent: target,
                    flags: 1,
                    expires: REF_SECS + 4499,
                },
                remove: Some(0),
            }
        );
    }

    #[test]
    fn the_money_path_asks_and_the_answers_decide() {
        let target = Uuid::from_u128(1);
        let owner = Uuid::from_u128(0xa1);
        let empty: Vec<LandAccess> = Vec::new();
        let mut case = input(target, &empty);
        case.pass_price = 500;
        case.pass_hours = 1.5;
        // The step carries the cost, the description's spelling (648) and
        // the entry.
        assert_eq!(
            buy_pass_step(&case, true),
            PassStep::Money {
                cost: 500,
                description: "Parcel 'Your Parcel' at region 'Fixture 1.5 hours access pass"
                    .to_owned(),
                entry: LandAccess {
                    agent: target,
                    flags: 1,
                    expires: REF_SECS + 5400,
                },
                remove: None,
            }
        );
        // A price of 0 never asks the module (635).
        case.pass_price = 0;
        assert!(matches!(buy_pass_step(&case, true), PassStep::Grant { .. }));
        // Nor does a missing module.
        case.pass_price = 500;
        assert!(matches!(
            buy_pass_step(&case, false),
            PassStep::Grant { .. }
        ));
        // The answers decide (642-660).
        assert_eq!(
            money_step_outcome("Fixture", false, true),
            MoneyOutcome::Alert {
                text: "Insufficient funds in region 'Fixture' money system".to_owned(),
                modal: true
            }
        );
        assert_eq!(
            money_step_outcome("Fixture", true, false),
            MoneyOutcome::Alert {
                text: "Sorry pass payment processing failed, please try again later".to_owned(),
                modal: true
            }
        );
        assert_eq!(
            money_step_outcome("Fixture", true, true),
            MoneyOutcome::Grant
        );
        let _ = owner;
    }

    #[test]
    fn the_formats_match_the_pins_custom_numeric_strings() {
        // The hours form "0.###" (614).
        assert_eq!(dotnet_fixed(2.5, 3), "2.5");
        assert_eq!(dotnet_fixed(2.0, 3), "2");
        assert_eq!(dotnet_fixed(1.333_333_4, 3), "1.333");
        assert_eq!(dotnet_fixed(0.062_5, 3), "0.063");
        // The minutes form "0.##" (617).
        assert_eq!(dotnet_fixed(30.0, 2), "30");
        assert_eq!(dotnet_fixed(15.016_667, 2), "15.02");
        assert_eq!(dotnet_fixed(1.05, 2), "1.05");
        // The description's PassHours "0.###" (648).
        assert_eq!(dotnet_fixed(1.0, 3), "1");
        assert_eq!(dotnet_fixed(1.5, 3), "1.5");
        assert_eq!(dotnet_fixed(0.05, 3), "0.05");
    }

    // ---- the oracle replay ----
    //
    // `tools/access-list-oracle` drives the pin's real
    // `ClientParcelBuyPass` (556-669) over a real scene and records every
    // case's alerts, money calls, stored list, event count, registration and
    // balance under `buy_pass` in `fixtures/access-list/observations.json`.
    // The replay runs each recorded input through the same composition the
    // frame runs — `buy_pass_step`, the module's answers per mode,
    // `money_step_outcome`, the remove-then-append grant — and requires the
    // recorded outcome. Nothing here reimplements a decision: the fixture
    // carries the pin's answers, and a wrong order, filter, format or grant
    // lands a row the recording does not carry.

    /// Every fixture case: the composition the frame runs, over the recorded
    /// input, against the recorded outcome.
    #[test]
    fn every_pass_case_matches_the_pin() {
        let fixture = load();
        assert_eq!(fixture.revision, PIN, "the fixture records the row's pin");
        assert!(
            fixture.buy_pass.len() >= 30,
            "the fixture carries {} pass cases",
            fixture.buy_pass.len()
        );
        for row in &fixture.buy_pass {
            check_pass_case(&fixture.users, row);
        }
    }

    fn check_pass_case(users: &HashMap<String, String>, row: &PassRow) {
        let case = &row.input.id;
        assert_eq!(case, &row.observed.id, "the row's two halves agree");
        let actor = actor_id(users, &row.input.actor);
        let owner = match &row.input.owner_id {
            Some(text) => Uuid::parse_str(text)
                .unwrap_or_else(|error| panic!("{case}: the case's owner id parses: {error}")),
            None => uuid(users, "parcelOwner"),
        };
        // The seed offsets read from the instant the handler's own clock
        // reading takes; the replay fixes that instant, as the oracle's
        // same-second retry does.
        let access: Vec<LandAccess> = row
            .input
            .seed
            .iter()
            .flatten()
            .map(|seed| LandAccess {
                agent: uuid(users, &seed.agent),
                flags: seed.flags,
                expires: seed.expires_offset.map_or(0, |offset| REF_SECS + offset),
            })
            .collect();
        let input = PassInput {
            pass_hours: row.input.pass_hours.unwrap_or(0.0),
            pass_price: row.input.pass_price.unwrap_or(0),
            owner,
            group_owned: row.input.group_owned,
            flags: row.input.seed_flags.unwrap_or(BASE_FLAGS),
            tax_free: row.input.tax_free,
            name: "Your Parcel",
            region_name: "Fixture",
            access: &access,
            target: actor,
            now: REF_SECS,
        };
        // The registration the mode stands for: the shipped module behind
        // the recorder, the two failure recorders, and the disabled module
        // that registers nothing; `"none"` registers nothing too.
        let has_money_module = matches!(
            row.input.money.as_str(),
            "shipped" | "not-covered" | "move-failed"
        );

        // The lookup (561-565): a local id the scene's land does not carry
        // returns before any check runs, so the composition stays empty. The
        // oracle's parcel carries local id 1; a case that names another id
        // is the miss.
        let lookup_misses = row.input.land_local_id.is_some_and(|id| id != 1);

        // The frame's composition, in the frame's order.
        let mut alerts: Vec<PassAlert> = Vec::new();
        let mut calls: Vec<PassMoneyCall> = Vec::new();
        let mut stored: Vec<LandAccess> = access.clone();
        let mut granted = false;
        let step = if lookup_misses {
            None
        } else {
            Some(buy_pass_step(&input, has_money_module))
        };
        match step {
            None => {}
            Some(PassStep::Refuse) => {}
            Some(PassStep::Alert { text, modal }) => alerts.push(PassAlert { text, modal }),
            Some(PassStep::Grant { entry, remove }) => {
                apply_grant(&mut stored, entry, remove);
                granted = true;
            }
            Some(PassStep::Money {
                cost,
                description,
                entry,
                remove,
            }) => {
                calls.push(PassMoneyCall {
                    method: "amount_covered".to_owned(),
                    agent: name_of(users, actor),
                    to: None,
                    amount: cost,
                    transaction_type: None,
                    text: None,
                });
                // The mode's answers: the shipped module answers true to
                // both (SampleMoneyModule.cs 792-795, 868-871); the failure
                // recorders answer the false the pin's code must handle.
                let covered = matches!(row.input.money.as_str(), "shipped" | "move-failed");
                let moved = covered && row.input.money == "shipped";
                if covered {
                    calls.push(PassMoneyCall {
                        method: "move_money".to_owned(),
                        agent: name_of(users, actor),
                        to: Some(name_of(users, owner)),
                        amount: cost,
                        transaction_type: Some(LAND_PASS_SALE),
                        text: Some(description),
                    });
                }
                match money_step_outcome("Fixture", covered, moved) {
                    MoneyOutcome::Alert { text, modal } => alerts.push(PassAlert { text, modal }),
                    MoneyOutcome::Grant => {
                        apply_grant(&mut stored, entry, remove);
                        granted = true;
                    }
                }
            }
        }

        // The alerts, in order.
        let observed_alerts: Vec<PassAlert> = row
            .observed
            .alerts
            .iter()
            .map(|alert| PassAlert {
                text: alert.text.clone(),
                modal: alert.modal,
            })
            .collect();
        assert_eq!(
            alerts, observed_alerts,
            "{case}: the alerts the composition speaks"
        );

        // The money calls, in order, with every field the pin records.
        let observed_calls = row.observed.money.clone().unwrap_or_default();
        assert_eq!(calls, observed_calls, "{case}: the money calls");

        // The stored list: the grant's remove-then-append, in stored order.
        let observed_stored: Vec<PassStored> = row
            .observed
            .access
            .iter()
            .map(|entry| PassStored {
                agent: entry.agent.clone(),
                expires_offset: entry.expires_offset,
                flags: entry.flags,
            })
            .collect();
        let replayed_stored: Vec<PassStored> = stored
            .iter()
            .map(|entry| PassStored {
                agent: name_of(users, entry.agent),
                expires_offset: if entry.expires == 0 {
                    None
                } else {
                    Some(entry.expires - REF_SECS)
                },
                flags: entry.flags,
            })
            .collect();
        assert_eq!(
            replayed_stored, observed_stored,
            "{case}: the stored list after the grant"
        );

        // The pin's land-stored event fires once per grant (659, 668) and
        // never on a refusal.
        assert_eq!(
            row.observed.land_object_updated_events,
            i32::from(granted),
            "{case}: the updated events"
        );
        // The registration the handler's RequestModuleInterface (634) finds.
        assert_eq!(
            row.observed.module_registered, has_money_module,
            "{case}: the module registration"
        );
        // The shipped module's balance stays 0 (780-783); with no module
        // there is no balance to read.
        let expected_balance = has_money_module.then_some(0);
        assert_eq!(
            row.observed.balance_after, expected_balance,
            "{case}: the balance after the call"
        );
        // The local id the record carries is the parcel's own (the oracle's
        // `added.LandData.LocalID`), even on the miss case: the call's id
        // changes what the lookup finds, not what the parcel is.
        assert_eq!(row.observed.local_id, 1, "{case}: the parcel's local id");
    }

    /// The grant's store (656-658, 665-667): the target's row goes and the
    /// new one appends.
    fn apply_grant(stored: &mut Vec<LandAccess>, entry: LandAccess, remove: Option<usize>) {
        if let Some(index) = remove
            && index < stored.len()
        {
            stored.remove(index);
        }
        stored.push(entry);
    }
}
