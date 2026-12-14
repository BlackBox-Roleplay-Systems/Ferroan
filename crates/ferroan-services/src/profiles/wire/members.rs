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
//   Source/OpenSim.Framework/UserProfiles.cs (33-124, the six model classes)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The member names, order and types are those OSD.SerializeMembers and
// OSD.DeserializeMembers give them, recorded by tools/profiles-oracle members at
// that revision into fixtures/profiles/members.json (OpenMetaverse is a NuGet
// assembly with no source in the pin). Ferroan changes: Copyright (c) 2026
// Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `OSD.SerializeMembers` and `OSD.DeserializeMembers` for the six model
//! classes, over the [`Osd`] value the wire layer carries.
//!
//! Reflection is over the public fields, in declaration order, keyed by the C#
//! field name: a `UUID` field is an `Osd::Uuid`, an `int` or `byte` an
//! `Osd::Integer`, a `bool` an `Osd::Boolean` and a `string` an `Osd::String`.
//! `SerializeMembers` puts every field in the map; the writer
//! ([`crate::profiles::wire::value::serialize_json_string`]) is what drops the
//! members whose value is false, 0, the empty string, the zero UUID or undef, so
//! a default `UserClassifiedAdd` answers `{"GlobalPos":"<0,0,0>"}` alone.
//!
//! `DeserializeMembers` sets the fields the map carries and leaves the rest at
//! the fresh instance's values, which is what the round trip in the fixture
//! records. A UUID field reads an `Osd::Uuid`, or the text a parsed request body
//! carries it as through `UUID.TryParse`, which leaves the zero UUID where the
//! text is not a UUID — so a bad text field reads as the zero UUID rather than
//! failing. `fixtures/profiles/scalars.json` records what the pinned runtime
//! answers for each of the thirty-one spellings, the braced and `urn:uuid:`
//! ones the pin refuses among them.
//!
//! A field is read by the type it declares, not by the type the value carries,
//! so a map whose member is the wrong OSD type coerces rather than falling back
//! to a default: an `int` field reads `" 42"` as 42 and `1.5` as 2, a `byte`
//! field reads `-1` as 255, a `bool` field reads `"abc"` as true, and a `string`
//! field reads `true` as `"1"` and an infinity as `∞`. `members.json`'s
//! `coerce` array records every one of those cells and `coerce_numbers` the
//! JSON number texts, including the two that do not fit an `int`; the accessors
//! below are those answers and nothing else.

use super::value::Osd;
use crate::dotnet::parse_uuid;
use crate::profiles::model::{
    UserAppData, UserClassifiedAdd, UserPreferences, UserProfileNotes, UserProfilePick,
    UserProfileProperties,
};
use uuid::Uuid;

/// The member forms of one model class.
pub trait OsdMembers: Sized {
    /// The instance a fresh C# object carries: the field initializers of
    /// `UserProfiles.cs`, which `Activator.CreateInstance` gives.
    fn fresh() -> Self;

    /// `OSD.SerializeMembers`: every public field, in declaration order, keyed
    /// by the C# field name.
    fn to_osd(&self) -> Osd;

    /// `OSD.DeserializeMembers`: set the fields the map carries.
    fn apply_osd(&mut self, value: &Osd);
}

/// `OSD.DeserializeMembers` over a fresh instance of `T`.
pub fn deserialize_members<T: OsdMembers>(value: &Osd) -> T {
    let mut instance = T::fresh();
    instance.apply_osd(value);
    instance
}

fn get<'a>(value: &'a Osd, key: &str) -> Option<&'a Osd> {
    match value {
        Osd::Map(map) => map.get(key),
        _ => None,
    }
}

fn uuid_of(osd: &Osd) -> Uuid {
    match osd {
        Osd::Uuid(uuid) => *uuid,
        // A request body carries a UUID field as a JSON string, and the pin
        // reads that text through `UUID.TryParse`, leaving `UUID.Zero` where
        // the text is not a UUID. [`parse_uuid`] is that rule, measured against
        // the pinned `UtopiaSkye.OpenMetaverse.Types` 1.2.9, and
        // `fixtures/profiles/scalars.json` records what `DeserializeMembers`
        // answers for each of its thirty-one spellings. Rust's
        // `Uuid::parse_str` is not the same rule: it also takes the braced and
        // `urn:uuid:` texts the pin refuses, and refuses the space-padded ones
        // the pin accepts.
        Osd::String(text) => parse_uuid(text).unwrap_or(Uuid::nil()),
        _ => Uuid::nil(),
    }
}

/// `OSD.DeserializeMembers` reads a field by the type it declares, not by the
/// OSD's, so a value of another type is coerced into it rather than left out.
/// `fixtures/profiles/members.json`'s `coerce` array carries one row per
/// (declared kind, form a body can carry) — thirty-nine forms across the five
/// kinds and the one field whose C# default is null — and every arm below is
/// one of those cells, read rather than assumed.
fn int_of(osd: &Osd) -> i32 {
    match osd {
        // An `OSDInteger` is thirty-two bits wide, so a JSON number past it is
        // a Long, which the reader boxes as an i64 and this cast truncates —
        // what the pin's own cast does, and why `4294967301`, the
        // `expirationdate` the profiles store reads back, arrives as `5`.
        Osd::Integer(value) => *value as i32,
        Osd::Boolean(value) => i32::from(*value),
        Osd::Real(value) => real_to_i32(*value),
        Osd::String(text) => number_of(text).map_or(0, text_to_i32),
        _ => 0,
    }
}

/// A text read as the number it is, or `None` when it is not one. The spaces at
/// either end are the pin's reader's, measured: `" 42"` is 42 and `"42 "` is 42,
/// and Rust's own parse would refuse the first. The words are its too —
/// `"Infinity"`, `"+Infinity"`, `"-Infinity"`, `"INFINITY"`, `"infinity"`,
/// `"NaN"` and `"nan"` are all numbers here — but Rust's `inf` abbreviation is
/// not, in any casing and with or without a sign: the record answers
/// `"Infinity"` and `"+Infinity"` 2147483647, and `"inf"`, `"+inf"` and `"-inf"`
/// all 0. Excluding the bare word, as this did until the record grew the signed
/// forms, left the port answering an infinity for `"+inf"` where the pin answers
/// the field's default.
fn number_of(text: &str) -> Option<f64> {
    let text = text.trim();
    // A sign in front of the abbreviation does not make it a word, so the sign
    // comes off before the test and the word keeps its own.
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if unsigned.eq_ignore_ascii_case("inf") {
        return None;
    }
    text.parse::<f64>().ok()
}

/// Half to even, then saturated: a Real's rule. The record answers `2` for both
/// `1.5` and `2.5`, `-2` for both `-1.5` and `-2.5`, `0` for `NaN`, the two ends
/// of the range for the infinities, and `2147483647` for `1e30`.
fn real_to_i32(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    let rounded = value.round_ties_even();
    if rounded >= f64::from(i32::MAX) {
        i32::MAX
    } else if rounded <= f64::from(i32::MIN) {
        i32::MIN
    } else {
        rounded as i32
    }
}

/// Truncated, then saturated: a text's rule, which is not the Real's. The record
/// answers `42` for both `"42.5"` and `"42.6"`, where rounding would answer `43`
/// for the second; `"Infinity"` still saturates and `"NaN"` is still `0`.
fn text_to_i32(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    if value >= f64::from(i32::MAX) {
        i32::MAX
    } else if value <= f64::from(i32::MIN) {
        i32::MIN
    } else {
        value as i32
    }
}

fn byte_of(osd: &Osd) -> u8 {
    // The same rule and then the cast, which is what the record shows: `255`
    // for `-1`, `44` for `300`, `255` for `int.MaxValue` and `0` for
    // `int.MinValue`.
    int_of(osd) as u8
}

fn bool_of(osd: &Osd) -> bool {
    match osd {
        Osd::Boolean(value) => *value,
        Osd::Integer(value) => *value != 0,
        // `NaN` answers false, and `NaN != 0.0` is true, so the test is a
        // comparison and not an inequality.
        Osd::Real(value) => *value != 0.0 && !value.is_nan(),
        // A text is not read as a number here: `"abc"` and `"42.5"` are true,
        // while the empty string, `"0"` and `"false"` in either case are false.
        Osd::String(text) => !text.is_empty() && text != "0" && !text.eq_ignore_ascii_case("false"),
        // A container is true when it holds something, and a UUID when it is not
        // the zero one. Two recorded cells decide each: `[false]` answers true,
        // which is what tells "not empty" apart from "holds something truthy",
        // and `UUID.Zero` answers false, which is what tells a UUID apart from a
        // container. An undef is the one form left to the catch-all, and the
        // record answers a JSON null false.
        Osd::Map(map) => !map.is_empty(),
        Osd::Array(items) => !items.is_empty(),
        Osd::Uuid(value) => !value.is_nil(),
        _ => false,
    }
}

/// A `string` field is read through the same call the reply's `id` goes out
/// through, so there is one model of `OSD.AsString` in the crate and not two:
/// [`Osd::as_string`]. This module carried its own match until the record showed
/// the two disagreeing — a boolean is `"1"` and `"0"` to the pin in both places,
/// and a null, a map or an array is the empty string in both — and a second model
/// of one call is how one of them came to be wrong.
fn text_of(osd: &Osd) -> String {
    osd.as_string()
}

impl OsdMembers for UserClassifiedAdd {
    fn fresh() -> Self {
        UserClassifiedAdd::new()
    }

    fn to_osd(&self) -> Osd {
        let mut map = Osd::map();
        map.insert("ClassifiedId", Osd::Uuid(self.classified_id));
        map.insert("CreatorId", Osd::Uuid(self.creator_id));
        map.insert("CreationDate", Osd::Integer(i64::from(self.creation_date)));
        map.insert(
            "ExpirationDate",
            Osd::Integer(i64::from(self.expiration_date)),
        );
        map.insert("Category", Osd::Integer(i64::from(self.category)));
        map.insert("Name", Osd::String(self.name.clone()));
        map.insert("Description", Osd::String(self.description.clone()));
        map.insert("ParcelId", Osd::Uuid(self.parcel_id));
        map.insert("ParentEstate", Osd::Integer(i64::from(self.parent_estate)));
        map.insert("SnapshotId", Osd::Uuid(self.snapshot_id));
        map.insert("SimName", Osd::String(self.sim_name.clone()));
        map.insert("GlobalPos", Osd::String(self.global_pos.clone()));
        map.insert("ParcelName", Osd::String(self.parcel_name.clone()));
        map.insert("Flags", Osd::Integer(i64::from(self.flags)));
        map.insert("Price", Osd::Integer(i64::from(self.price)));
        map
    }

    fn apply_osd(&mut self, value: &Osd) {
        if let Some(osd) = get(value, "ClassifiedId") {
            self.classified_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "CreatorId") {
            self.creator_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "CreationDate") {
            self.creation_date = int_of(osd);
        }
        if let Some(osd) = get(value, "ExpirationDate") {
            self.expiration_date = int_of(osd);
        }
        if let Some(osd) = get(value, "Category") {
            self.category = int_of(osd);
        }
        if let Some(osd) = get(value, "Name") {
            self.name = text_of(osd);
        }
        if let Some(osd) = get(value, "Description") {
            self.description = text_of(osd);
        }
        if let Some(osd) = get(value, "ParcelId") {
            self.parcel_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "ParentEstate") {
            self.parent_estate = int_of(osd);
        }
        if let Some(osd) = get(value, "SnapshotId") {
            self.snapshot_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "SimName") {
            self.sim_name = text_of(osd);
        }
        if let Some(osd) = get(value, "GlobalPos") {
            self.global_pos = text_of(osd);
        }
        if let Some(osd) = get(value, "ParcelName") {
            self.parcel_name = text_of(osd);
        }
        if let Some(osd) = get(value, "Flags") {
            self.flags = byte_of(osd);
        }
        if let Some(osd) = get(value, "Price") {
            self.price = int_of(osd);
        }
    }
}

impl OsdMembers for UserProfilePick {
    fn fresh() -> Self {
        UserProfilePick::new()
    }

    fn to_osd(&self) -> Osd {
        let mut map = Osd::map();
        map.insert("PickId", Osd::Uuid(self.pick_id));
        map.insert("CreatorId", Osd::Uuid(self.creator_id));
        map.insert("TopPick", Osd::Boolean(self.top_pick));
        map.insert("Name", Osd::String(self.name.clone()));
        map.insert("OriginalName", Osd::String(self.original_name.clone()));
        map.insert("Desc", Osd::String(self.desc.clone()));
        map.insert("ParcelId", Osd::Uuid(self.parcel_id));
        map.insert("SnapshotId", Osd::Uuid(self.snapshot_id));
        map.insert("ParcelName", Osd::String(self.parcel_name.clone()));
        map.insert("SimName", Osd::String(self.sim_name.clone()));
        map.insert("GlobalPos", Osd::String(self.global_pos.clone()));
        map.insert("Gatekeeper", Osd::String(self.gatekeeper.clone()));
        map.insert("SortOrder", Osd::Integer(i64::from(self.sort_order)));
        map.insert("Enabled", Osd::Boolean(self.enabled));
        map
    }

    fn apply_osd(&mut self, value: &Osd) {
        if let Some(osd) = get(value, "PickId") {
            self.pick_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "CreatorId") {
            self.creator_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "TopPick") {
            self.top_pick = bool_of(osd);
        }
        if let Some(osd) = get(value, "Name") {
            self.name = text_of(osd);
        }
        if let Some(osd) = get(value, "OriginalName") {
            self.original_name = text_of(osd);
        }
        if let Some(osd) = get(value, "Desc") {
            self.desc = text_of(osd);
        }
        if let Some(osd) = get(value, "ParcelId") {
            self.parcel_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "SnapshotId") {
            self.snapshot_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "ParcelName") {
            self.parcel_name = text_of(osd);
        }
        if let Some(osd) = get(value, "SimName") {
            self.sim_name = text_of(osd);
        }
        if let Some(osd) = get(value, "GlobalPos") {
            self.global_pos = text_of(osd);
        }
        if let Some(osd) = get(value, "Gatekeeper") {
            self.gatekeeper = text_of(osd);
        }
        if let Some(osd) = get(value, "SortOrder") {
            self.sort_order = int_of(osd);
        }
        if let Some(osd) = get(value, "Enabled") {
            self.enabled = bool_of(osd);
        }
    }
}

impl OsdMembers for UserProfileNotes {
    fn fresh() -> Self {
        UserProfileNotes::default()
    }

    fn to_osd(&self) -> Osd {
        let mut map = Osd::map();
        map.insert("UserId", Osd::Uuid(self.user_id));
        map.insert("TargetId", Osd::Uuid(self.target_id));
        // `Notes` is C#'s null until something writes it; an undef is what the
        // writer drops, which is how a fresh note answers `{}`.
        map.insert(
            "Notes",
            match &self.notes {
                Some(text) => Osd::String(text.clone()),
                None => Osd::Undef,
            },
        );
        map
    }

    fn apply_osd(&mut self, value: &Osd) {
        if let Some(osd) = get(value, "UserId") {
            self.user_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "TargetId") {
            self.target_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "Notes") {
            // `Notes` is the one field whose C# default is null, and the record
            // answers it the same text as a string field that defaults to empty
            // — an empty string for a null member — so it reads by the same
            // rule and is never left at None once a body carries it.
            self.notes = Some(text_of(osd));
        }
    }
}

impl OsdMembers for UserProfileProperties {
    fn fresh() -> Self {
        UserProfileProperties::new()
    }

    fn to_osd(&self) -> Osd {
        let mut map = Osd::map();
        map.insert("UserId", Osd::Uuid(self.user_id));
        map.insert("PartnerId", Osd::Uuid(self.partner_id));
        map.insert("PublishProfile", Osd::Boolean(self.publish_profile));
        map.insert("PublishMature", Osd::Boolean(self.publish_mature));
        map.insert("WebUrl", Osd::String(self.web_url.clone()));
        map.insert("WantToMask", Osd::Integer(i64::from(self.want_to_mask)));
        map.insert("WantToText", Osd::String(self.want_to_text.clone()));
        map.insert("SkillsMask", Osd::Integer(i64::from(self.skills_mask)));
        map.insert("SkillsText", Osd::String(self.skills_text.clone()));
        map.insert("Language", Osd::String(self.language.clone()));
        map.insert("ImageId", Osd::Uuid(self.image_id));
        map.insert("AboutText", Osd::String(self.about_text.clone()));
        map.insert("FirstLifeImageId", Osd::Uuid(self.first_life_image_id));
        map.insert("FirstLifeText", Osd::String(self.first_life_text.clone()));
        map
    }

    fn apply_osd(&mut self, value: &Osd) {
        if let Some(osd) = get(value, "UserId") {
            self.user_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "PartnerId") {
            self.partner_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "PublishProfile") {
            self.publish_profile = bool_of(osd);
        }
        if let Some(osd) = get(value, "PublishMature") {
            self.publish_mature = bool_of(osd);
        }
        if let Some(osd) = get(value, "WebUrl") {
            self.web_url = text_of(osd);
        }
        if let Some(osd) = get(value, "WantToMask") {
            self.want_to_mask = int_of(osd);
        }
        if let Some(osd) = get(value, "WantToText") {
            self.want_to_text = text_of(osd);
        }
        if let Some(osd) = get(value, "SkillsMask") {
            self.skills_mask = int_of(osd);
        }
        if let Some(osd) = get(value, "SkillsText") {
            self.skills_text = text_of(osd);
        }
        if let Some(osd) = get(value, "Language") {
            self.language = text_of(osd);
        }
        if let Some(osd) = get(value, "ImageId") {
            self.image_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "AboutText") {
            self.about_text = text_of(osd);
        }
        if let Some(osd) = get(value, "FirstLifeImageId") {
            self.first_life_image_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "FirstLifeText") {
            self.first_life_text = text_of(osd);
        }
    }
}

impl OsdMembers for UserPreferences {
    fn fresh() -> Self {
        UserPreferences::new()
    }

    fn to_osd(&self) -> Osd {
        let mut map = Osd::map();
        map.insert("UserId", Osd::Uuid(self.user_id));
        map.insert("IMViaEmail", Osd::Boolean(self.im_via_email));
        map.insert("Visible", Osd::Boolean(self.visible));
        map.insert("EMail", Osd::String(self.email.clone()));
        map
    }

    fn apply_osd(&mut self, value: &Osd) {
        if let Some(osd) = get(value, "UserId") {
            self.user_id = uuid_of(osd);
        }
        if let Some(osd) = get(value, "IMViaEmail") {
            self.im_via_email = bool_of(osd);
        }
        if let Some(osd) = get(value, "Visible") {
            self.visible = bool_of(osd);
        }
        if let Some(osd) = get(value, "EMail") {
            self.email = text_of(osd);
        }
    }
}

impl OsdMembers for UserAppData {
    fn fresh() -> Self {
        UserAppData::new()
    }

    fn to_osd(&self) -> Osd {
        let mut map = Osd::map();
        map.insert("TagId", Osd::String(self.tag_id.clone()));
        map.insert("DataKey", Osd::String(self.data_key.clone()));
        map.insert("UserId", Osd::String(self.user_id.clone()));
        map.insert("DataVal", Osd::String(self.data_val.clone()));
        map
    }

    fn apply_osd(&mut self, value: &Osd) {
        if let Some(osd) = get(value, "TagId") {
            self.tag_id = text_of(osd);
        }
        if let Some(osd) = get(value, "DataKey") {
            self.data_key = text_of(osd);
        }
        if let Some(osd) = get(value, "UserId") {
            self.user_id = text_of(osd);
        }
        if let Some(osd) = get(value, "DataVal") {
            self.data_val = text_of(osd);
        }
    }
}
