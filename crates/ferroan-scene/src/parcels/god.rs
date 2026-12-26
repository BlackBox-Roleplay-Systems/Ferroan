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
//     (ClientOnParcelGodForceOwner 1729-1747, ClientOnParcelGodMark 2392-2488,
//      the [LandManagement] keys Initialise reads 135-149)
//   Source/OpenSim.Framework/LandData.cs (the field defaults 60-94)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// ParcelFlags, ParcelCategory, LandingType and ParcelStatus follow OpenMetaverse
// at libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b (NuGet
// UtopiaSkye.OpenMetaverse 1.2.9), read out of the assembly by
// tools/god-land-oracle, not from a viewer.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The two god parcel handlers: force owner and god mark.
//!
//! [`force_owner`] is `ClientOnParcelGodForceOwner` (1729-1747) minus its gate
//! and its sends: the parcel the packet's owner takes, the group and the group
//! ownership cleared, and the four sale and directory bits off. [`god_mark`] is
//! `ClientOnParcelGodMark` (2392-2488) from the parcel onwards: the configured
//! owner or group test (2417-2430) and the reset (2432-2482).
//!
//! Neither function sends and neither reads the presence. The gates that do —
//! `Permissions.IsGod` at 1731 and the presence and `sp.IsGod` tests at
//! 2394-2402 — are the caller's, and the frame's god-mark arm records what
//! `sp.IsGod` is: the `GodController`'s flag, which is not the administrator
//! rule 1731 reads.
//!
//! The observations behind each write are in
//! [fixtures/god-land](../../../../fixtures/god-land/README.md), recorded by
//! `tools/god-land-oracle` from the pinned methods.

use std::time::{SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use super::Parcel;
use super::edit::flags;

/// The `SendAlertMessage` at `LandManagementModule.cs` 2400. The misspelling is
/// the pin's.
pub const NOT_PRIVILEGED: &str = "Request denied. You're not priviliged.";

/// The `SendAlertMessage` at `LandManagementModule.cs` 2428, whose `\n` is the
/// pin's own.
pub const CHECK_INI_FILES: &str = "Please check ini files.\n[LandManagement] config section.";

/// `[LandManagement] DefaultAdministratorParcelName`'s default (141).
pub const GOD_PARCEL_NAME_DEFAULT: &str = "Admin Parcel";

/// `LandingType.Direct` (2445). OpenMetaverse 1.2.9 through the oracle.
pub const LANDING_TYPE_DIRECT: u8 = 2;

/// `ParcelCategory.None` (2436). The enum's backing type is `sbyte`.
pub const PARCEL_CATEGORY_NONE: i32 = 0;

/// `ParcelStatus.Leased` (2464), the value `LandData`'s own field starts at
/// (LandData.cs 68). The number is the package's, read out of the assembly by
/// `tools/god-land-oracle` (`fixtures/god-land`): an earlier draft read 2 off
/// the initializer's name and the oracle answered 0, which is also what a
/// freshly built `LandData` records.
pub const PARCEL_STATUS_LEASED: i32 = 0;

/// The four bits 1744 clears, as one mask.
pub const SALE_AND_DIRECTORY: u32 =
    flags::FOR_SALE | flags::FOR_SALE_OBJECTS | flags::SELL_PARCEL_OBJECTS | flags::SHOW_DIRECTORY;

/// The seven bits 2440-2444 write as the whole flag set. `LandData`'s field
/// initialisers (LandData.cs 60-64) are the same seven, which is why a parcel
/// that started clean records the same number twice.
pub const GOD_MARK_FLAGS: u32 = flags::ALLOW_FLY
    | flags::ALLOW_LANDMARK
    | flags::ALLOW_A_PRIMITIVE_ENTRY
    | flags::ALLOW_DEED_TO_GROUP
    | flags::CREATE_OBJECTS
    | flags::ALLOW_OTHER_SCRIPTS
    | flags::ALLOW_VOICE_CHAT;

/// The three `[LandManagement]` keys the god mark reads (140-142). Of the
/// section's other keys, the layer update distance and view distance
/// (138-139) still belong to rows that have not landed, the parcel overlay's;
/// the three ban keys (143-148) are read into `ferroan_scene::BanLines`
/// (Q704, P5.12d), beside this one on the config side.
///
/// The region parses the section once and installs the result on the frame, so
/// the two halves of the mark read one copy. A malformed UUID refuses the
/// region's configuration load, as every other configuration UUID does; the
/// pin's `new UUID(text)` (140, 142) answers a mangled id instead, and that is
/// recorded in [docs/found/Q706.md](../../../../docs/found/Q706.md).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandManagementConfig {
    /// `DefaultAdministratorOwnerUUID`, `UUID.Zero` when the key is absent.
    pub god_parcel_owner: Uuid,
    /// `DefaultAdministratorGroupUUID`, `UUID.Zero` when the key is absent.
    pub god_parcel_group: Uuid,
    /// `DefaultAdministratorParcelName`, `"Admin Parcel"` when the key is
    /// absent. The pin reads it only inside a section that exists (136-149), so
    /// a region with no `[LandManagement]` section leaves the field null and
    /// the mark never reaches the write at 2482: the zero owner and group ids
    /// refuse it at 2426 first.
    pub god_parcel_name: String,
}

impl Default for LandManagementConfig {
    fn default() -> Self {
        Self {
            god_parcel_owner: Uuid::nil(),
            god_parcel_group: Uuid::nil(),
            god_parcel_name: GOD_PARCEL_NAME_DEFAULT.to_owned(),
        }
    }
}

impl LandManagementConfig {
    /// 2417: `DefaultGodParcelOwner.IsNotZero() && GetUserAccount(scope, id)
    /// is not null`. `exists` is that second half, which only the region can
    /// answer: the account service is an HTTP call and the frame thread does
    /// not block on one.
    pub fn owner_valid(&self, exists: bool) -> bool {
        !self.god_parcel_owner.is_nil() && exists
    }

    /// 2420-2424: `m_groupManager is not null &&
    /// DefaultGodParcelGroup.IsNotZero() && GetGroupRecord(id) is not null`.
    /// A region with no groups connector answers `false` for `exists`, which
    /// is the null-manager half of the same test.
    pub fn group_valid(&self, exists: bool) -> bool {
        !self.god_parcel_group.is_nil() && exists
    }
}

/// `ClientOnParcelGodForceOwner` 1741-1744: the parcel the packet's owner
/// takes.
///
/// The handler has no nil test on `ownerID`, so a zero id stores as the packet
/// sent it. `UpdateLandObject` (252-275) then replaces the land object's data
/// with a copy of this parcel and keeps its local id, which is what the caller
/// does with [`crate::parcels::ParcelMap::replaced`].
pub fn force_owner(parcel: &Parcel, owner: Uuid) -> Parcel {
    let mut next = parcel.clone();
    next.owner = owner;
    next.group = Uuid::nil();
    next.group_owned = false;
    next.flags &= !SALE_AND_DIRECTORY;
    next
}

/// What `ClientOnParcelGodMark` decided about the parcel (2417-2482).
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// 2426-2430: neither the configured owner nor the configured group
    /// exists, so the region alerts and stores nothing.
    IniAlert,
    /// 2432-2482: the reset parcel, which the caller stores and sends.
    ///
    /// Boxed: `Parcel` is hundreds of bytes and [`Mark::IniAlert`] is the arm a
    /// stock region takes, so carrying the parcel by value would size every
    /// caller for the reset. A reset allocates once, and a region holds at most
    /// eight of them in flight (`parcel.god-marks`).
    Reset(Box<Parcel>),
}

/// `ClientOnParcelGodMark` 2417-2482: the two configured-id tests, the alert
/// for neither, then the reset and the ownership.
///
/// Every write in the pin's order. `LastDwellTimeMS` (2446) has no field here:
/// Ferroan stores no dwell clock, and the only reader in the pin is
/// `LandObject.cs` 2094's dwell accrual, which is P5.12b. `Dwell` (2439) is
/// stored and its timestamp side effect is not.
///
/// The owner and the group branch are 2466-2480: a valid configured owner wins
/// the ownership, and a valid configured group is the group id either way.
pub fn god_mark(
    parcel: &Parcel,
    config: &LandManagementConfig,
    owner_exists: bool,
    group_exists: bool,
) -> Mark {
    let owner_valid = config.owner_valid(owner_exists);
    let group_valid = config.group_valid(group_exists);
    if !owner_valid && !group_valid {
        return Mark::IniAlert;
    }

    let mut next = parcel.clone();
    next.any_av_sounds = true;
    next.see_avs = true;
    next.group_av_sounds = true;
    next.auth_buyer = Uuid::nil();
    next.category = PARCEL_CATEGORY_NONE;
    next.claim_date = wall_clock();
    next.description = String::new();
    next.dwell = 0.0;
    next.flags = GOD_MARK_FLAGS;
    next.landing_type = LANDING_TYPE_DIRECT;
    next.media_auto_scale = 0;
    next.media_description = String::new();
    next.media_id = Uuid::nil();
    next.media_loop = false;
    next.media_type = "none/none".to_owned();
    next.media_url = String::new();
    // The pin sets MediaHeight at 2449 and MediaWidth at 2454, with MediaID,
    // MediaLoop, MediaType and MediaURL between them; `media_size` is
    // `[width, height]`. Both are zero, so the pair carries no order.
    next.media_size = [0, 0];
    next.music_url = "".into();
    next.obscure_media = false;
    next.obscure_music = false;
    next.other_clean_time = 0;
    next.access = Vec::new();
    next.pass_hours = 0.0;
    next.pass_price = 0;
    next.sale_price = 0;
    next.snapshot = Uuid::nil();
    next.status = PARCEL_STATUS_LEASED;

    if owner_valid {
        next.owner = config.god_parcel_owner;
        next.group_owned = false;
    } else {
        next.owner = config.god_parcel_group;
        next.group_owned = true;
    }

    next.group = if group_valid {
        config.god_parcel_group
    } else {
        Uuid::nil()
    };

    next.name = config.god_parcel_name.clone();
    Mark::Reset(Box::new(next))
}

/// `Util.UnixTimeSinceEpoch()` (Util.cs 1143-1147), the claim date 2437 stamps.
/// A clock before the epoch answers 0, as the region's other wall-clock readers
/// do.
fn wall_clock() -> i32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i32)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A parcel with every field the two handlers write set to something other
    /// than what they write, so each write is observable and a dropped one is
    /// not. The estate default is the base; the rest is the seeded row.
    fn parcel() -> Parcel {
        let mut parcel = Parcel::estate_land(Uuid::from_u128(0xa1), 1_700_000_000);
        // `estate_land` draws a random global id, which neither handler writes,
        // so the seed fixes one and the tests below can say it survived.
        parcel.id = Uuid::from_u128(0xc1);
        parcel.local_id = 1;
        parcel.group = Uuid::from_u128(0xf0);
        parcel.group_owned = true;
        parcel.name = "A resident's parcel".into();
        parcel.description = "a stored description".into();
        parcel.flags = 0xffff_ffff;
        parcel.sale_price = 900;
        parcel.auth_buyer = Uuid::from_u128(0xb1);
        parcel.pass_price = 12;
        parcel.pass_hours = 6.0;
        parcel.dwell = 4.0;
        parcel.see_avs = false;
        parcel.other_clean_time = 30;
        parcel.obscure_media = true;
        parcel.obscure_music = true;
        parcel.media_type = "video/test".into();
        parcel.media_description = "Screen".into();
        parcel.media_size = [640, 320];
        parcel.media_url = "https://example.test/stored".into();
        parcel.music_url = "https://example.test/stored-music".into();
        parcel.media_id = Uuid::from_u128(0xc2);
        parcel.media_loop = true;
        parcel.snapshot = Uuid::from_u128(0xc3);
        // Not 0, which is `PARCEL_STATUS_LEASED`: 2464 replaces the field, and a
        // seed that already holds what the write stores lets a port that dropped
        // the write pass here and in the fixture, whose own `before.status` is 0
        // for every case. `landing_type` and `category` are seeded away from
        // their written values for the same reason.
        parcel.status = 1;
        parcel.landing_type = 1;
        parcel.category = 2;
        parcel.access = vec![super::super::LandAccess {
            agent: Uuid::from_u128(0xb1),
            flags: 2,
            expires: 0,
        }];
        parcel
    }

    #[test]
    fn force_owner_clears_the_group_and_the_four_bits_and_nothing_else() {
        let before = parcel();
        let after = force_owner(&before, Uuid::from_u128(0xa2));
        assert_eq!(after.owner, Uuid::from_u128(0xa2));
        assert_eq!(after.group, Uuid::nil());
        assert!(!after.group_owned);
        // The number, not the constant: `0xffff_ffff & !SALE_AND_DIRECTORY` is
        // the expression `force_owner` evaluates, so it would stay green with a
        // wrong mask. 69764 is what the oracle read out of the package for
        // `saleAndDirectory` — ForSale 4, ForSaleObjects 128, SellParcelObjects
        // 65536, ShowDirectory 4096 — and the seed is all ones, so the assertion
        // says the four bits are the only ones cleared.
        assert_eq!(
            after.flags, !69_764,
            "the mask clears the four bits and keeps every other bit, including \
             the ones the pin's comment records as never settable"
        );
        // Nothing else moves: the mark's fields are untouched here, so a port
        // that reused the mark's reset would change the name and the sale.
        assert_eq!(after.name, before.name);
        assert_eq!(after.sale_price, before.sale_price);
        assert_eq!(after.dwell, before.dwell);
        assert_eq!(after.access.len(), before.access.len());
        assert_eq!(after.status, before.status, "1741-1744 names no status");
        assert_eq!(after.local_id, before.local_id);
        assert_eq!(after.id, before.id);
    }

    #[test]
    fn force_owner_stores_a_zero_owner_as_sent() {
        // 1741 has no nil test, so the zero id the packet carried is stored.
        let after = force_owner(&parcel(), Uuid::nil());
        assert_eq!(after.owner, Uuid::nil());
    }

    #[test]
    fn a_mark_with_neither_owner_nor_group_is_the_ini_alert() {
        let config = LandManagementConfig::default();
        assert_eq!(god_mark(&parcel(), &config, true, true), Mark::IniAlert);
        // A configured id whose service answer is false is not valid either
        // (2417, 2422), and a zero id is not valid however the service answers.
        let configured = LandManagementConfig {
            god_parcel_owner: Uuid::from_u128(0xc0),
            god_parcel_group: Uuid::from_u128(0xf0),
            god_parcel_name: GOD_PARCEL_NAME_DEFAULT.into(),
        };
        assert_eq!(
            god_mark(&parcel(), &configured, false, false),
            Mark::IniAlert
        );
        // Either half on its own passes the gate (2426), so the two cases
        // below reset and a port that required both stays red here.
        assert!(matches!(
            god_mark(&parcel(), &configured, true, false),
            Mark::Reset(_)
        ));
        assert!(matches!(
            god_mark(&parcel(), &configured, false, true),
            Mark::Reset(_)
        ));
    }

    #[test]
    fn the_owner_branch_owns_the_parcel_and_keeps_the_group_id() {
        let config = LandManagementConfig {
            god_parcel_owner: Uuid::from_u128(0xc0),
            god_parcel_group: Uuid::from_u128(0xf0),
            god_parcel_name: "Admin Parcel".into(),
        };
        let Mark::Reset(after) = god_mark(&parcel(), &config, true, true) else {
            panic!("a valid configured owner must reset the parcel");
        };
        assert_eq!(after.owner, Uuid::from_u128(0xc0));
        assert!(!after.group_owned, "2469");
        assert_eq!(after.group, Uuid::from_u128(0xf0), "2477-2478");
        assert_eq!(after.name, "Admin Parcel", "2482");
    }

    #[test]
    fn the_group_branch_owns_the_parcel_when_there_is_no_owner() {
        let config = LandManagementConfig {
            god_parcel_owner: Uuid::nil(),
            god_parcel_group: Uuid::from_u128(0xf0),
            god_parcel_name: "Governor Land".into(),
        };
        let Mark::Reset(after) = god_mark(&parcel(), &config, false, true) else {
            panic!("a valid configured group must reset the parcel");
        };
        assert_eq!(after.owner, Uuid::from_u128(0xf0), "2473");
        assert!(after.group_owned, "2474");
        assert_eq!(after.group, Uuid::from_u128(0xf0), "2478");
        assert_eq!(after.name, "Governor Land");
    }

    #[test]
    fn the_reset_writes_every_field_the_pin_names() {
        let config = LandManagementConfig {
            god_parcel_owner: Uuid::from_u128(0xc0),
            god_parcel_group: Uuid::nil(),
            god_parcel_name: "Admin Parcel".into(),
        };
        let Mark::Reset(after) = god_mark(&parcel(), &config, true, false) else {
            panic!("a valid configured owner must reset the parcel");
        };
        assert!(after.any_av_sounds && after.see_avs && after.group_av_sounds);
        assert_eq!(after.auth_buyer, Uuid::nil());
        assert_eq!(after.category, PARCEL_CATEGORY_NONE);
        assert!(after.claim_date > 1_700_000_000, "2437 stamps the clock");
        assert!(after.description.is_empty());
        assert_eq!(after.dwell, 0.0);
        assert_eq!(after.flags, GOD_MARK_FLAGS);
        assert_eq!(after.landing_type, LANDING_TYPE_DIRECT);
        assert_eq!(after.media_auto_scale, 0);
        assert!(after.media_description.is_empty());
        assert_eq!(after.media_id, Uuid::nil());
        assert!(!after.media_loop);
        assert_eq!(after.media_type, "none/none");
        assert!(after.media_url.is_empty());
        assert_eq!(after.media_size, [0, 0]);
        assert!(after.music_url.is_empty());
        assert!(!after.obscure_media && !after.obscure_music);
        assert_eq!(after.other_clean_time, 0);
        assert!(after.access.is_empty(), "2459 replaces the list");
        assert_eq!(after.pass_hours, 0.0);
        assert_eq!(after.pass_price, 0);
        assert_eq!(after.sale_price, 0);
        assert_eq!(after.snapshot, Uuid::nil());
        assert_eq!(after.status, PARCEL_STATUS_LEASED);
        // The fields the pin does not write keep what the parcel held.
        assert_eq!(after.id, Uuid::from_u128(0xc1));
        assert_eq!(after.local_id, 1);
        assert_eq!(after.area, 0);
        assert_eq!(after.auction, 0);
    }

    /// The five numbers the two handlers write, as the oracle read them off the
    /// package the pin binds. `the_fixture_records_the_pin_s_numbers` below
    /// checks these same five against the file, bit by bit; this one keeps the
    /// reading visible when the fixture is not read.
    #[test]
    fn the_two_masks_are_the_pin_s_numbers() {
        assert_eq!(SALE_AND_DIRECTORY, 4 | 128 | 65_536 | 4_096);
        assert_eq!(GOD_MARK_FLAGS, 0x2800_204b);
        assert_eq!(LANDING_TYPE_DIRECT, 2);
        assert_eq!(PARCEL_CATEGORY_NONE, 0);
        assert_eq!(PARCEL_STATUS_LEASED, 0);
    }
}

/// The replay of [fixtures/god-land](../../../../fixtures/god-land/README.md),
/// recorded by `tools/god-land-oracle` from the two pinned handlers. Every case
/// in the file runs here, so a regenerated fixture moves these cases with it:
/// the port's two functions, its two alert strings and its five numbers are
/// each compared with what the pin answered.
#[cfg(test)]
mod fixture {
    use super::*;
    use serde::Deserialize;
    use std::collections::BTreeMap;
    use std::path::Path;

    fn fixture() -> Fixture {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/god-land/observations.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{} reads: {error}", path.display()));
        serde_json::from_str(&text).expect("the fixture parses")
    }

    #[derive(Deserialize)]
    struct Fixture {
        numbers: Numbers,
        console: Console,
        cases: Vec<Row>,
    }

    /// The numbers the oracle read off the package the pin binds, each mask
    /// also bit by bit under its own name.
    #[derive(Deserialize)]
    struct Numbers {
        #[serde(rename = "saleAndDirectory")]
        sale_and_directory: Vec<Bit>,
        #[serde(rename = "saleAndDirectoryMask")]
        sale_and_directory_mask: u32,
        #[serde(rename = "godMark")]
        god_mark: Vec<Bit>,
        #[serde(rename = "godMarkMask")]
        god_mark_mask: u32,
        #[serde(rename = "landDataDefaultFlags")]
        land_data_default_flags: u32,
        #[serde(rename = "landingTypeDirect")]
        landing_type_direct: u8,
        #[serde(rename = "parcelCategoryNone")]
        parcel_category_none: i32,
        #[serde(rename = "parcelStatusLeased")]
        parcel_status_leased: i32,
    }

    #[derive(Deserialize)]
    struct Bit {
        name: String,
        value: u32,
    }

    #[derive(Deserialize)]
    struct Console {
        commands: Vec<String>,
    }

    #[derive(Deserialize)]
    struct Row {
        input: Input,
        observed: Observed,
    }

    /// The case fields the two ported functions read. The seed parcel comes
    /// from `observed.before`, not from these, so the `start*` fields the
    /// oracle records are evidence for the record and not inputs here.
    #[derive(Deserialize)]
    struct Input {
        id: String,
        mark: bool,
        #[serde(rename = "newOwnerId")]
        new_owner_id: Option<String>,
        #[serde(rename = "noPresence")]
        no_presence: bool,
        #[serde(rename = "childAgent")]
        child_agent: bool,
        npc: bool,
        #[serde(rename = "presenceGod")]
        presence_god: bool,
        #[serde(rename = "godOwner")]
        god_owner: Option<String>,
        #[serde(rename = "godGroup")]
        god_group: Option<String>,
        #[serde(rename = "godName")]
        god_name: Option<String>,
        #[serde(rename = "accountExists")]
        account_exists: bool,
        #[serde(rename = "groupExists")]
        group_exists: bool,
        #[serde(rename = "noGroupsModule")]
        no_groups_module: bool,
        #[serde(rename = "unknownParcel")]
        unknown_parcel: bool,
    }

    #[derive(Deserialize)]
    struct Observed {
        id: String,
        #[serde(rename = "localId")]
        local_id: i32,
        #[serde(rename = "parcelExists")]
        parcel_exists: bool,
        written: bool,
        #[serde(rename = "storedLocalId")]
        stored_local_id: i32,
        #[serde(rename = "claimDateMoved")]
        claim_date_moved: bool,
        alerts: Vec<String>,
        sends: Vec<Entry>,
        before: LandRecord,
        after: Option<LandRecord>,
    }

    /// One send a recording client captured. The fields a kind carries are the
    /// rest of the entry and serde ignores what the kind does not use.
    #[derive(Deserialize)]
    struct Entry {
        client: String,
        kind: String,
        sequence: Option<String>,
        length: Option<String>,
        snap: Option<String>,
        result: Option<String>,
        parcel: Option<String>,
    }

    /// One `LandData` as the oracle's `Record` wrote it, in both directions:
    /// [`seed`] builds the port's parcel from it and [`record`] builds it back,
    /// so the comparison covers every field the record carries.
    #[derive(Deserialize, PartialEq, Debug, Clone)]
    #[serde(rename_all = "camelCase")]
    struct LandRecord {
        local_id: i32,
        global_id: String,
        name: String,
        description: String,
        owner_id: String,
        group_id: String,
        is_group_owned: bool,
        flags: u32,
        category: i32,
        status: i32,
        sale_price: i32,
        claim_price: i32,
        auth_buyer_id: String,
        landing_type: u8,
        user_location: [f32; 3],
        user_look_at: [f32; 3],
        music_url: String,
        media_url: String,
        media_id: String,
        media_type: String,
        media_description: String,
        media_auto_scale: u8,
        media_width: i32,
        media_height: i32,
        media_loop: bool,
        obscure_media: bool,
        obscure_music: bool,
        pass_price: i32,
        pass_hours: f32,
        dwell: f32,
        snapshot_id: String,
        auction_id: i32,
        other_clean_time: i32,
        see_avs: bool,
        any_av_sounds: bool,
        group_av_sounds: bool,
        area: i32,
        simwide_area: i32,
        access: Vec<AccessRecord>,
    }

    #[derive(Deserialize, PartialEq, Debug, Clone)]
    #[serde(rename_all = "camelCase")]
    struct AccessRecord {
        agent_id: String,
        flags: u32,
        expires: i32,
    }

    /// The parcel the pin stored before the handler ran. The claim date is not
    /// in the record — it carries the run's clock — and neither are the two the
    /// port's encoder reads off the land load, so those three keep the values a
    /// loaded parcel holds; nothing compares them.
    fn seed(record: &LandRecord) -> Parcel {
        Parcel {
            id: uuid(&record.global_id),
            local_id: record.local_id,
            owner: uuid(&record.owner_id),
            group: uuid(&record.group_id),
            group_owned: record.is_group_owned,
            name: record.name.clone(),
            description: record.description.clone(),
            area: record.area,
            simwide_area: record.simwide_area,
            auction: record.auction_id as u32,
            category: record.category,
            claim_date: 1_700_000_000,
            claim_price: record.claim_price,
            sale_price: record.sale_price,
            status: record.status,
            flags: record.flags,
            landing_type: record.landing_type,
            media_auto_scale: record.media_auto_scale,
            media_id: uuid(&record.media_id),
            media_url: record.media_url.clone(),
            music_url: record.music_url.clone().into(),
            pass_hours: record.pass_hours,
            pass_price: record.pass_price,
            snapshot: uuid(&record.snapshot_id),
            dwell: record.dwell,
            media_type: record.media_type.clone(),
            media_description: record.media_description.clone(),
            media_size: [record.media_width, record.media_height],
            media_loop: record.media_loop,
            obscure_media: record.obscure_media,
            obscure_music: record.obscure_music,
            see_avs: record.see_avs,
            any_av_sounds: record.any_av_sounds,
            group_av_sounds: record.group_av_sounds,
            location: record.user_location,
            look_at: record.user_look_at,
            aabb_min: [0.0; 3],
            aabb_max: [0.0; 3],
            auth_buyer: uuid(&record.auth_buyer_id),
            other_clean_time: record.other_clean_time,
            environment: None,
            environment_version: -1,
            access: record
                .access
                .iter()
                .map(|entry| crate::parcels::LandAccess {
                    agent: uuid(&entry.agent_id),
                    flags: entry.flags,
                    expires: entry.expires,
                })
                .collect(),
            stored_bitmap: None,
        }
    }

    /// The same record back from the port's parcel.
    fn record(parcel: &Parcel) -> LandRecord {
        LandRecord {
            local_id: parcel.local_id,
            global_id: parcel.id.to_string(),
            name: parcel.name.clone(),
            description: parcel.description.clone(),
            owner_id: parcel.owner.to_string(),
            group_id: parcel.group.to_string(),
            is_group_owned: parcel.group_owned,
            flags: parcel.flags,
            category: parcel.category,
            status: parcel.status,
            sale_price: parcel.sale_price,
            claim_price: parcel.claim_price,
            auth_buyer_id: parcel.auth_buyer.to_string(),
            landing_type: parcel.landing_type,
            user_location: parcel.location,
            user_look_at: parcel.look_at,
            music_url: parcel.music_url.to_string(),
            media_url: parcel.media_url.clone(),
            media_id: parcel.media_id.to_string(),
            media_type: parcel.media_type.clone(),
            media_description: parcel.media_description.clone(),
            media_auto_scale: parcel.media_auto_scale,
            media_width: parcel.media_size[0],
            media_height: parcel.media_size[1],
            media_loop: parcel.media_loop,
            obscure_media: parcel.obscure_media,
            obscure_music: parcel.obscure_music,
            pass_price: parcel.pass_price,
            pass_hours: parcel.pass_hours,
            dwell: parcel.dwell,
            snapshot_id: parcel.snapshot.to_string(),
            auction_id: parcel.auction as i32,
            other_clean_time: parcel.other_clean_time,
            see_avs: parcel.see_avs,
            any_av_sounds: parcel.any_av_sounds,
            group_av_sounds: parcel.group_av_sounds,
            area: parcel.area,
            simwide_area: parcel.simwide_area,
            access: parcel
                .access
                .iter()
                .map(|entry| AccessRecord {
                    agent_id: entry.agent.to_string(),
                    flags: entry.flags,
                    expires: entry.expires,
                })
                .collect(),
        }
    }

    /// The `[LandManagement]` section the case installed (135-149): an absent
    /// key leaves the field at its zero, and the name at its default. The
    /// oracle writes no key when the case carries no section, which is what
    /// `Initialise` does when the section is absent (136-149), so a case with
    /// no section reaches this with all three fields at their zero.
    fn config_of(input: &Input) -> LandManagementConfig {
        LandManagementConfig {
            god_parcel_owner: input
                .god_owner
                .as_deref()
                .map(uuid)
                .unwrap_or_else(Uuid::nil),
            god_parcel_group: input
                .god_group
                .as_deref()
                .map(uuid)
                .unwrap_or_else(Uuid::nil),
            god_parcel_name: input
                .god_name
                .clone()
                .unwrap_or_else(|| GOD_PARCEL_NAME_DEFAULT.to_owned()),
        }
    }

    fn uuid(text: &str) -> Uuid {
        text.parse()
            .unwrap_or_else(|error| panic!("the fixture's {text} parses: {error}"))
    }

    /// What the pin sent after a write (1746-1747, 2486-2487): the overlay to
    /// every client that is not an NPC, which 1431-1432 refuses, four
    /// 1024-byte chunks at sequences 0 to 3 over a 256 m region, and the
    /// properties to the acting client alone at sequence 0 with the handler's
    /// hardcoded snap flag. The region holds three recording clients and two of
    /// them are users, so eight overlay chunks and one properties packet.
    fn assert_delivery(observed: &Observed, acting: &str) {
        let mut chunks: BTreeMap<&str, Vec<i32>> = BTreeMap::new();
        let mut properties = 0;
        for entry in &observed.sends {
            match entry.kind.as_str() {
                "overlay" => {
                    assert_ne!(entry.client, "npc", "{}: 1431-1432", observed.id);
                    assert_eq!(entry.length.as_deref(), Some("1024"), "{}", observed.id);
                    let sequence: i32 = entry
                        .sequence
                        .as_deref()
                        .and_then(|text| text.parse().ok())
                        .unwrap_or_else(|| {
                            panic!("{}: the overlay carries a sequence", observed.id)
                        });
                    chunks
                        .entry(entry.client.as_str())
                        .or_default()
                        .push(sequence);
                }
                "properties" => {
                    properties += 1;
                    assert_eq!(entry.client, acting, "{}: 1747, 2487", observed.id);
                    assert_eq!(entry.sequence.as_deref(), Some("0"), "{}", observed.id);
                    assert_eq!(entry.snap.as_deref(), Some("true"), "{}", observed.id);
                    assert_eq!(entry.result.as_deref(), Some("0"), "{}", observed.id);
                    assert_eq!(
                        entry.parcel.as_deref(),
                        Some(observed.before.global_id.as_str()),
                        "{}: the edited parcel",
                        observed.id
                    );
                }
                other => panic!("{}: the pin sent {other}", observed.id),
            }
        }
        assert_eq!(properties, 1, "{}: the god alone hears", observed.id);
        let clients: Vec<&str> = chunks.keys().copied().collect();
        assert_eq!(
            clients,
            ["god", "other"],
            "{}: the NPC is refused",
            observed.id
        );
        for sequences in chunks.values() {
            assert_eq!(sequences.as_slice(), [0, 1, 2, 3], "{}", observed.id);
        }
    }

    /// The five numbers and the two alert strings, each read off the package
    /// the pin binds. A transposed or renamed constant shows up under its own
    /// name here and not only as a wrong sum.
    #[test]
    fn the_fixture_records_the_pin_s_numbers() {
        let fixture = fixture();
        let numbers = &fixture.numbers;
        assert_eq!(numbers.sale_and_directory_mask, SALE_AND_DIRECTORY);
        assert_eq!(numbers.god_mark_mask, GOD_MARK_FLAGS);
        // LandData.cs 60-64 initialises the field to the same seven bits the
        // mark writes (2440-2444), so a parcel that started clean records the
        // same number twice.
        assert_eq!(numbers.land_data_default_flags, GOD_MARK_FLAGS);
        assert_eq!(
            numbers.landing_type_direct as i32, LANDING_TYPE_DIRECT as i32,
            "2445"
        );
        assert_eq!(numbers.parcel_category_none, PARCEL_CATEGORY_NONE, "2436");
        assert_eq!(numbers.parcel_status_leased, PARCEL_STATUS_LEASED, "2464");

        assert_eq!(
            numbers
                .sale_and_directory
                .iter()
                .map(|bit| bit.name.as_str())
                .collect::<Vec<_>>(),
            [
                "ForSale",
                "ForSaleObjects",
                "SellParcelObjects",
                "ShowDirectory"
            ],
            "the four bits 1744 clears"
        );
        for bit in &numbers.sale_and_directory {
            let port = match bit.name.as_str() {
                "ForSale" => flags::FOR_SALE,
                "ForSaleObjects" => flags::FOR_SALE_OBJECTS,
                "SellParcelObjects" => flags::SELL_PARCEL_OBJECTS,
                "ShowDirectory" => flags::SHOW_DIRECTORY,
                other => panic!("the oracle named a bit the port has no constant for: {other}"),
            };
            assert_eq!(bit.value, port, "{}", bit.name);
        }
        assert_eq!(
            numbers
                .sale_and_directory
                .iter()
                .map(|bit| bit.value)
                .fold(0_u32, |held, bit| held | bit),
            numbers.sale_and_directory_mask,
            "the mask is the union of the four named bits"
        );

        assert_eq!(
            numbers
                .god_mark
                .iter()
                .map(|bit| bit.name.as_str())
                .collect::<Vec<_>>(),
            [
                "AllowFly",
                "AllowLandmark",
                "AllowAPrimitiveEntry",
                "AllowDeedToGroup",
                "CreateObjects",
                "AllowOtherScripts",
                "AllowVoiceChat"
            ],
            "the seven bits 2440-2444 write"
        );
        for bit in &numbers.god_mark {
            let port = match bit.name.as_str() {
                "AllowFly" => flags::ALLOW_FLY,
                "AllowLandmark" => flags::ALLOW_LANDMARK,
                "AllowAPrimitiveEntry" => flags::ALLOW_A_PRIMITIVE_ENTRY,
                "AllowDeedToGroup" => flags::ALLOW_DEED_TO_GROUP,
                "CreateObjects" => flags::CREATE_OBJECTS,
                "AllowOtherScripts" => flags::ALLOW_OTHER_SCRIPTS,
                "AllowVoiceChat" => flags::ALLOW_VOICE_CHAT,
                other => panic!("the oracle named a bit the port has no constant for: {other}"),
            };
            assert_eq!(bit.value, port, "{}", bit.name);
        }
        assert_eq!(
            numbers
                .god_mark
                .iter()
                .map(|bit| bit.value)
                .fold(0_u32, |held, bit| held | bit),
            numbers.god_mark_mask,
            "the mask is the union of the seven named bits"
        );

        // The commands the real AddRegion path registered (181 into
        // 2698-2716), with the permissions module's three beside them: proof
        // the fixture came from a run that reached RegisterCommands rather than
        // faulting on the null MainConsole.Instance (2700).
        assert!(
            fixture
                .console
                .commands
                .iter()
                .any(|command| command == "Land land clear")
        );
        assert!(
            fixture
                .console
                .commands
                .iter()
                .any(|command| command == "Land land show")
        );
    }

    /// `ClientOnParcelGodForceOwner` (1729-1747) for every force-owner case the
    /// file records: the six the handler admitted store what the pin stored
    /// and send what the pin sent, the three it refused store nothing and send
    /// nothing.
    #[test]
    fn the_force_owner_stores_what_the_pin_stores() {
        let fixture = fixture();
        let mut stored = 0;
        let mut refused = 0;
        for row in &fixture.cases {
            let (input, observed) = (&row.input, &row.observed);
            if input.mark {
                continue;
            }
            assert_eq!(observed.id, input.id, "the row's two halves are one case");
            assert_eq!(
                observed.stored_local_id,
                if observed.parcel_exists {
                    observed.local_id
                } else {
                    -1
                },
                "{}: the id the pin found is the id it was asked for",
                observed.id
            );
            let parcel = seed(&observed.before);
            if !observed.written {
                // The gate at 1731 or the lookup at 1737-1738 refused it. Both
                // belong to the frame and `crate::frame`'s tests cover them;
                // what is checked here is that the pin left the parcel alone.
                refused += 1;
                assert!(
                    observed.alerts.is_empty(),
                    "{}: 1732 is silent and 1738 sends nothing",
                    observed.id
                );
                assert!(observed.sends.is_empty(), "{}", observed.id);
                if observed.parcel_exists {
                    assert_eq!(
                        observed.after,
                        Some(observed.before.clone()),
                        "{}: nothing moved",
                        observed.id
                    );
                }
                continue;
            }
            stored += 1;
            let owner = input
                .new_owner_id
                .as_deref()
                .map(uuid)
                .unwrap_or_else(Uuid::nil);
            let after = force_owner(&parcel, owner);
            assert_eq!(
                record(&after),
                observed.after.clone().expect("the pin stored a parcel"),
                "{}",
                observed.id
            );
            assert_delivery(observed, "god");
        }
        assert_eq!(
            (stored, refused),
            (6, 3),
            "the file's force-owner cases: six admitted, three refused"
        );
    }

    /// `ClientOnParcelGodMark` (2392-2488) for every mark case the file
    /// records. The presence gates (2394-2397), the god gate (2398-2402) and
    /// the parcel lookup (2405-2415) belong to the frame; each is checked here
    /// for the alert the pin recorded and then skipped, so the decision
    /// [`god_mark`] makes is compared with the pin only for the cases that
    /// reach it.
    #[test]
    fn the_god_mark_stores_what_the_pin_stores() {
        let fixture = fixture();
        let mut silent = 0;
        let mut denied = 0;
        let mut ini = 0;
        let mut reset = 0;
        for row in &fixture.cases {
            let (input, observed) = (&row.input, &row.observed);
            if !input.mark {
                continue;
            }
            assert_eq!(observed.id, input.id, "the row's two halves are one case");
            assert_eq!(
                observed.stored_local_id,
                if observed.parcel_exists {
                    observed.local_id
                } else {
                    -1
                },
                "{}: the id the pin found is the id it was asked for",
                observed.id
            );
            let parcel = seed(&observed.before);
            if input.no_presence || input.child_agent || input.npc {
                silent += 1;
                assert!(
                    observed.alerts.is_empty(),
                    "{}: 2394-2397 are silent",
                    observed.id
                );
                assert!(!observed.written, "{}", observed.id);
                continue;
            }
            if !input.presence_god {
                denied += 1;
                assert_eq!(
                    observed.alerts,
                    [NOT_PRIVILEGED],
                    "{}: 2400, and the misspelling is the pin's",
                    observed.id
                );
                assert!(!observed.written, "{}", observed.id);
                continue;
            }
            if input.unknown_parcel {
                // 2414-2415 returns before the config gate, so a god with
                // neither id configured gets no ini alert here.
                silent += 1;
                assert!(
                    !observed.parcel_exists,
                    "{}: the id is not the region's",
                    observed.id
                );
                assert!(observed.alerts.is_empty(), "{}", observed.id);
                continue;
            }
            let config = config_of(input);
            let owner_exists = input.account_exists;
            let group_exists = input.group_exists && !input.no_groups_module;
            match god_mark(&parcel, &config, owner_exists, group_exists) {
                Mark::IniAlert => {
                    ini += 1;
                    assert_eq!(observed.alerts, [CHECK_INI_FILES], "{}: 2428", observed.id);
                    assert!(
                        !observed.written,
                        "{}: the alert stores nothing",
                        observed.id
                    );
                    assert_eq!(
                        observed.after,
                        Some(observed.before.clone()),
                        "{}: nothing moved",
                        observed.id
                    );
                }
                Mark::Reset(next) => {
                    reset += 1;
                    assert!(
                        observed.alerts.is_empty(),
                        "{}: a passing mark is quiet",
                        observed.id
                    );
                    assert!(observed.written, "{}: 2483 stores", observed.id);
                    assert_eq!(
                        record(&next),
                        observed.after.clone().expect("the pin stored a parcel"),
                        "{}",
                        observed.id
                    );
                    assert!(
                        observed.claim_date_moved,
                        "{}: 2437 stamps the clock",
                        observed.id
                    );
                    assert_delivery(observed, "god");
                }
            }
        }
        assert_eq!(
            (silent, denied, ini, reset),
            (4, 2, 6, 3),
            "the file's mark cases: four silent, two denied, six ini, three reset"
        );
    }
}
