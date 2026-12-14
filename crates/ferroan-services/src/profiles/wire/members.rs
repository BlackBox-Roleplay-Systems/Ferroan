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
//! answers for each of the twenty-eight spellings, the braced and `urn:uuid:`
//! ones the pin refuses among them.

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
        // answers for each of its twenty-eight spellings. Rust's
        // `Uuid::parse_str` is not the same rule: it also takes the braced and
        // `urn:uuid:` texts the pin refuses, and refuses the space-padded ones
        // the pin accepts.
        Osd::String(text) => parse_uuid(text).unwrap_or(Uuid::nil()),
        _ => Uuid::nil(),
    }
}

fn int_of(osd: &Osd) -> i32 {
    match osd {
        Osd::Integer(value) => *value as i32,
        _ => 0,
    }
}

fn byte_of(osd: &Osd) -> u8 {
    match osd {
        Osd::Integer(value) => *value as u8,
        _ => 0,
    }
}

fn bool_of(osd: &Osd) -> bool {
    matches!(osd, Osd::Boolean(true))
}

fn text_of(osd: &Osd) -> String {
    match osd {
        Osd::String(text) => text.clone(),
        _ => String::new(),
    }
}

fn option_text_of(osd: &Osd) -> Option<String> {
    match osd {
        Osd::String(text) => Some(text.clone()),
        _ => None,
    }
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
            self.notes = option_text_of(osd);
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
