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
//   Source/OpenSim.Services.LLLoginService/LLLoginResponse.cs (ToHashtable 492-610,
//     ToOSDMap 612-732, ArrayListToOSDArray 734-747, WrapOSDMap 749-754,
//     AddToUIConfig 762-765, AddClassifiedCategory 767-774)
//   Source/OpenSim.Framework/Util.cs (Md5Hash 1181-1193)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The reply's two key sets and both serializers (P1.13f, Q36f).
//!
//! `LLLoginResponse` answers the same reply twice over. [`to_hashtable`] is
//! `ToHashtable` (492–610), what `BaseHttpServer` writes for
//! `login_to_simulator` over XML-RPC; [`to_osd_map`] is `ToOSDMap` (612–732),
//! what `HandleLLSDLogin`'s caller writes for the LLSD form. The two key sets
//! differ, and every difference below is the pin's and not a choice:
//!
//! - `http_port` (518) is XML-RPC only, and always `0`, because `SimHttpPort`
//!   (909–913) is a `uint` property no part of the constructor or of
//!   `LLLoginService` ever assigns.
//! - `event_notifications` (531) is XML-RPC only: the LLSD line is commented
//!   out at 658, with the pin's own `// todo` beside it.
//! - `destination_guide_url` (573), `avatar_picker_url` (576) and `currency`
//!   (591) are XML-RPC only; this form has no line for any of the three.
//! - `login-flags`, `global-textures` and `ui-config` are bare arrays in the
//!   XML-RPC reply because the pin's fields are `ArrayList`s (498–514), and
//!   [`wrap_osd_map`] puts each in a one-element array in the LLSD one (640,
//!   651, 665) because an `OSDMap` is not an `ArrayList`.
//! - The four identities are `ToString()` texts in the XML-RPC reply (520–523)
//!   and `OSD.FromUUID` values in the LLSD one (626–629).
//! - `inventory-skeleton` and `inventory-root` sit behind
//!   `if (agentInventory != null)` in the XML-RPC reply (535–538) and behind no
//!   test in the LLSD one (671, 674). That test never fails on the path
//!   `LLLoginService` runs — the parameterless constructor gives
//!   `agentInventory` an empty list (230) and nothing assigns null — so both
//!   keys are always written. `inventory-lib-root` is the opposite: its field
//!   has no initializer (141), so it is null until `FillOutInventoryData`
//!   finds a library root folder (347–352), and the XML-RPC reply writes the
//!   null as a nil member (541).
//! - `sim_ip` is a nil member for that null at 517 and an empty String at 624,
//!   because `OSD.FromString(null)` answers an empty String and not a nil.
//!
//! Three behaviours the pin has and Ferroan keeps:
//!
//! - `seed_capability` is assigned twice, at 528 and again at 546 (655 and 685
//!   in the LLSD form), with the same field. Both serializers write both
//!   assignments in the pin's order and the map keeps one member, which is
//!   what the wire carries.
//! - [`to_osd_map`] answers `LLFailedLoginResponse.InternalError` for a reply
//!   with no library root. 675 walks `inventoryLibRoot` through
//!   [`array_list_to_osd_array`], whose `foreach` (737) throws on a null list,
//!   and the catch at 726–731 logs and answers the static. The arm here logs
//!   the pin's warning through `tracing::warn!` with the cause named in place
//!   of the exception's runtime-local message, and answers the same static.
//!   The XML-RPC form has no such path, because 541 writes the field's nil
//!   rather than walking it. TB350 records it, and
//!   `fixtures/login/reply-keys-*.llsd` shows both halves.
//! - [`to_hashtable`] has a catch too (604–609), and no reply
//!   [`super::response::build`] assembled can reach it: every statement in the
//!   method writes a field, casts a number or formats a text, and the two lists
//!   it adds are the instance's own. The branch is therefore not ported as
//!   dead code; `FailedLoginResponse::internal_error` (P1.13a) is the reply it
//!   would answer, and `fixtures/login/failed-internal-error.*` records it.
//!
//! The member order is folded on both sides, and neither form's
//! insertion order reaches the wire. `ToHashtable`'s `Hashtable`
//! enumerates in a per-process order and `XmlRpcResponseSerializer`
//! writes members in ordinal key order. `ToOSDMap`'s top-level
//! `OSDMap` keeps the code's insertion order in memory, but
//! `SerializeLLSDXmlBytes` sorts every map before it writes one — all
//! twenty recorded LLSD files are alphabetical at the top level and
//! inside every nested map — and the hashes inside its arrays come
//! from [`array_list_to_osd_array`], which walks a real `Hashtable`
//! (740), so those orders are not fixed either. [`ReplyHash::members`]
//! answers the order the pin's code adds the members, which is what a
//! faithful port keeps, and the comparison folds it.
//!
//! [`array_list_to_osd_array`] puts every value through `OSDString.FromObject`.
//! The reply's ten hashes hold only `string` and `Int32` values — the two
//! `(Int32)` casts at 810–811 and 836–837, the `Int32` category id at 771 and
//! the two `int` rights at 1203–1204 are the only non-strings — so
//! [`HashValue`] carries those two and the method answers `Llsd::String` and
//! `Llsd::Integer` for them. The whole coercion table was measured on the
//! assembly the pin ships (`UtopiaSkye.OpenMetaverse.StructuredData` 1.2.9,
//! which the pin's `Directory.Build.props` line 32 names) and it is not the
//! source copy's: a `string` is a String, `short`, `ushort`, `byte` and `int`
//! an Integer, `float` and `double` a Real, `bool` a Boolean, `long` a Long, a
//! `UUID` a UUID, a `DateTime` a Date, `byte[]` a Binary, and `null`, an
//! `ArrayList` and a `Hashtable` each an Unknown. None of the other nine types
//! can reach a reply hash, so none is ported here.

use ferroan_http::XmlValue;
use ferroan_llsd::Llsd;

use super::failed::FailedLoginResponse;
use super::response::{
    FolderHash, GestureHash, InitialOutfit, LibraryOwnerHash, Reply, ReplySections, RootHash,
};

/// One member of a reply hash: the two CLR types the pin's `Hashtable`s hold
/// across the reply's ten hashes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HashValue {
    /// `System.String`.
    Text(String),
    /// `System.Int32`, from an `(Int32)` cast or an `int` field.
    Int(i32),
}

impl From<&str> for HashValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for HashValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<i32> for HashValue {
    fn from(value: i32) -> Self {
        Self::Int(value)
    }
}

/// One of the reply's hashes, as the pin's `ArrayList` of `Hashtable`s carries
/// it. One variant per shape the class builds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplyHash {
    /// `loginFlagsHash` (498–502) and `loginFlagsLLSD` (635–639).
    LoginFlags {
        daylight_savings: String,
        stipend_since_login: String,
        gendered: String,
        ever_logged_in: String,
    },
    /// `globalTexturesHash`, which the static constructor (206–214) fills and
    /// 510 adds, and `globalTexturesLLSD` (647–649).
    GlobalTextures {
        sun_texture_id: String,
        cloud_texture_id: String,
        moon_texture_id: String,
    },
    /// `uiConfigHash`, which `AddToUIConfig` (762–765) fills and 514 adds, and
    /// `uiConfigLLSD` (663–664).
    UiConfig { allow_first_life: String },
    /// One classified category, from `AddClassifiedCategory` (767–774), which
    /// adds the name before the id.
    ClassifiedCategory {
        category_name: String,
        category_id: i32,
    },
    /// One inventory or library folder, from `GetInventorySkeleton` (808–812)
    /// and `GetInventoryLibrary` (833–837), which add the same five members in
    /// the same order.
    Folder {
        name: String,
        parent_id: String,
        version: i32,
        type_default: i32,
        folder_id: String,
    },
    /// The one-key root hash (339–340 and 349–350).
    Root { folder_id: String },
    /// One gesture, from `FillOutActiveGestures` (367–368).
    Gesture { item_id: String, asset_id: String },
    /// `GetLibraryOwner`'s one hash (852–853).
    LibraryOwner { agent_id: String },
    /// `SetDefaultValues`' initial outfit hash (477–478).
    InitialOutfit { folder_name: String, gender: String },
    /// One buddy, from `BuddyInfo.ToHashTable` (1200–1207).
    Buddy {
        buddy_rights_have: i32,
        buddy_rights_given: i32,
        buddy_id: String,
    },
}

impl ReplyHash {
    /// The members in the order the pin's code adds them.
    pub fn members(&self) -> Vec<(&'static str, HashValue)> {
        match self {
            Self::LoginFlags {
                daylight_savings,
                stipend_since_login,
                gendered,
                ever_logged_in,
            } => vec![
                ("daylight_savings", daylight_savings.clone().into()),
                ("stipend_since_login", stipend_since_login.clone().into()),
                ("gendered", gendered.clone().into()),
                ("ever_logged_in", ever_logged_in.clone().into()),
            ],
            Self::GlobalTextures {
                sun_texture_id,
                cloud_texture_id,
                moon_texture_id,
            } => vec![
                ("sun_texture_id", sun_texture_id.clone().into()),
                ("cloud_texture_id", cloud_texture_id.clone().into()),
                ("moon_texture_id", moon_texture_id.clone().into()),
            ],
            Self::UiConfig { allow_first_life } => {
                vec![("allow_first_life", allow_first_life.clone().into())]
            }
            Self::ClassifiedCategory {
                category_name,
                category_id,
            } => vec![
                ("category_name", category_name.clone().into()),
                ("category_id", (*category_id).into()),
            ],
            Self::Folder {
                name,
                parent_id,
                version,
                type_default,
                folder_id,
            } => vec![
                ("name", name.clone().into()),
                ("parent_id", parent_id.clone().into()),
                ("version", (*version).into()),
                ("type_default", (*type_default).into()),
                ("folder_id", folder_id.clone().into()),
            ],
            Self::Root { folder_id } => vec![("folder_id", folder_id.clone().into())],
            Self::Gesture { item_id, asset_id } => vec![
                ("item_id", item_id.clone().into()),
                ("asset_id", asset_id.clone().into()),
            ],
            Self::LibraryOwner { agent_id } => vec![("agent_id", agent_id.clone().into())],
            Self::InitialOutfit {
                folder_name,
                gender,
            } => vec![
                ("folder_name", folder_name.clone().into()),
                ("gender", gender.clone().into()),
            ],
            Self::Buddy {
                buddy_rights_have,
                buddy_rights_given,
                buddy_id,
            } => vec![
                ("buddy_rights_has", (*buddy_rights_have).into()),
                ("buddy_rights_given", (*buddy_rights_given).into()),
                ("buddy_id", buddy_id.clone().into()),
            ],
        }
    }

    /// The member as the XML-RPC reply carries it.
    fn to_xml(&self) -> XmlValue {
        XmlValue::struct_of(
            self.members()
                .into_iter()
                .map(|(key, value)| {
                    let value = match value {
                        HashValue::Text(text) => XmlValue::Text(text),
                        HashValue::Int(number) => XmlValue::Int(number),
                    };
                    (key.to_owned(), value)
                })
                .collect(),
        )
    }

    /// The member as [`array_list_to_osd_array`] carries it, every value
    /// through `OSDString.FromObject` (742).
    fn to_osd(&self) -> Llsd {
        let mut map = Llsd::new_map();
        for (key, value) in self.members() {
            let value = match value {
                HashValue::Text(text) => Llsd::String(text),
                HashValue::Int(number) => Llsd::Integer(number),
            };
            map.insert(key, value);
        }
        map
    }
}

/// `ArrayListToOSDArray` (734–747): one `OSDMap` per hash, every value through
/// `OSDString.FromObject`, which for the two types a reply hash holds is
/// [`Llsd::String`] and [`Llsd::Integer`].
///
/// The pin's `foreach` at 737 walks a real `Hashtable`, so the member order it
/// answers is a per-process one and the comparison folds it. It throws on a
/// null list, which is what reaches `ToOSDMap`'s catch at 726.
pub fn array_list_to_osd_array(hashes: &[ReplyHash]) -> Llsd {
    Llsd::Array(hashes.iter().map(ReplyHash::to_osd).collect())
}

/// The same list as the XML-RPC reply carries it: the thirteen members
/// `ToHashtable` writes from an `ArrayList` (526–527, 530, 532–533, 537–538,
/// 540–544 and 588).
/// The pin puts the `ArrayList` in the `Hashtable` and lets the serializer
/// write it; Ferroan writes the members itself, in the CLR type each holds.
pub fn array_list_to_xml_array(hashes: &[ReplyHash]) -> XmlValue {
    XmlValue::Array(hashes.iter().map(ReplyHash::to_xml).collect())
}

/// `WrapOSDMap` (749–754): the map inside a one-element array.
pub fn wrap_osd_map(wrap_me: Llsd) -> Llsd {
    Llsd::Array(vec![wrap_me])
}

/// `Util.Md5Hash` (Util.cs 1181–1193): the lowercase hex of MD5 over the
/// text's `Encoding.Default` bytes, which on the pin's Linux runtime are its
/// UTF-8 bytes. `openid_token` (583) is the one call the reply makes, and
/// `crates/ferroan-services/src/auth/hash.rs` holds the same port for the
/// password hashes.
fn md5_hash(text: &str) -> String {
    crate::auth::hash::md5_text(text)
}

/// `openid_token` (583 and 705): the agent id, a colon and the MD5 of the
/// secure session's text.
fn openid_token(sections: &ReplySections) -> String {
    format!(
        "{}:{}",
        sections.agent_id,
        md5_hash(&sections.secure_session_id.to_string())
    )
}

/// `ToHashtable` (492–610): the full key set, as an XML-RPC struct.
///
/// The member order is the pin's code order; the serializer writes members in
/// ordinal key order either way. `seconds_since_epoch` (525) reads the wall
/// clock inside the method, and [`Reply`] carries the value
/// [`super::response::build`] read at the same instant as the DST switch.
pub fn to_hashtable(reply: &Reply) -> XmlValue {
    let sections = &reply.sections;
    let mut members: Vec<(String, XmlValue)> = Vec::new();
    // A macro and not a closure: the conditional members below are pushed by
    // this same function, and two closures over one `&mut Vec` cannot both be
    // alive. The order is the pin's code order; the serializer writes members
    // in ordinal key order either way.
    macro_rules! put {
        ($key:literal, $value:expr $(,)?) => {
            members.push(($key.to_owned(), $value));
        };
    }

    put!("first_name", XmlValue::Text(sections.first_name.clone()));
    put!("last_name", XmlValue::Text(sections.last_name.clone()));
    put!(
        "agent_access",
        XmlValue::Text(sections.agent_access.to_owned()),
    );
    put!(
        "agent_access_max",
        XmlValue::Text(sections.agent_access_max.to_owned()),
    );

    let login_flags = ReplyHash::LoginFlags {
        daylight_savings: sections.dst.value().to_owned(),
        stipend_since_login: sections.stipend_since_login.to_owned(),
        gendered: sections.gendered.to_owned(),
        ever_logged_in: sections.ever_logged_in.to_owned(),
    };
    let global_textures = ReplyHash::GlobalTextures {
        sun_texture_id: sections.global_textures.sun_texture_id.to_owned(),
        cloud_texture_id: sections.global_textures.cloud_texture_id.to_owned(),
        moon_texture_id: sections.global_textures.moon_texture_id.to_owned(),
    };
    let ui_config = ReplyHash::UiConfig {
        allow_first_life: sections.allow_first_life.to_owned(),
    };

    // `(Int32)SimPort` (516) and `SimAddress` (517), which a null destination
    // leaves null (400). The cast is unchecked at the pin and keeps the bits,
    // which matters only for a port past `i32::MAX` that no endpoint carries.
    put!("sim_port", XmlValue::Int(sections.sim_port as i32));
    put!(
        "sim_ip",
        match &sections.sim_address {
            None => XmlValue::Nil,
            Some(address) => XmlValue::Text(address.clone()),
        },
    );
    // `(Int32)SimHttpPort` (518). The field is never assigned, so every reply
    // the service answers carries 0; Q36a's `reply-success.xml` sets it through
    // the property and is the recording that shows a non-zero one.
    put!("http_port", XmlValue::Int(0));

    put!("agent_id", XmlValue::Text(sections.agent_id.to_string()),);
    put!("real_id", XmlValue::Text(sections.real_id.to_string()));
    put!(
        "session_id",
        XmlValue::Text(sections.session_id.to_string()),
    );
    put!(
        "secure_session_id",
        XmlValue::Text(sections.secure_session_id.to_string()),
    );
    put!("circuit_code", XmlValue::Int(sections.circuit_code));
    put!(
        "seconds_since_epoch",
        XmlValue::Int(reply.seconds_since_epoch),
    );
    put!("login-flags", array_list_to_xml_array(&[login_flags]));
    put!(
        "global-textures",
        array_list_to_xml_array(&[global_textures]),
    );
    // 528, the first of the two `seed_capability` assignments; 546 repeats it.
    put!(
        "seed_capability",
        XmlValue::Text(sections.seed_capability.clone()),
    );

    // `eventCategories` is the empty list the parameterless constructor made
    // (222) and `SetEventCategories` (756–760) is a TODO, so nothing adds to
    // it. `event_notifications` is a fresh empty list at 531.
    put!("event_categories", XmlValue::Array(Vec::new()));
    put!("event_notifications", XmlValue::Array(Vec::new()));
    put!(
        "classified_categories",
        array_list_to_xml_array(&classified_hashes(sections)),
    );
    put!("ui-config", array_list_to_xml_array(&[ui_config]));

    // `if (agentInventory != null)` (535). The field is never null on the path
    // the service runs (230), so both keys are always written; the test is
    // here because the pin has it.
    put!(
        "inventory-skeleton",
        array_list_to_xml_array(&folder_hashes(&sections.inventory_skeleton)),
    );
    put!(
        "inventory-root",
        array_list_to_xml_array(&root_hashes(&sections.inventory_root)),
    );
    put!(
        "inventory-skel-lib",
        array_list_to_xml_array(&folder_hashes(&sections.inventory_library)),
    );
    put!(
        "inventory-lib-root",
        match &sections.inventory_lib_root {
            None => XmlValue::Nil,
            Some(roots) => array_list_to_xml_array(&root_hashes(roots)),
        },
    );
    put!(
        "gestures",
        array_list_to_xml_array(&gesture_hashes(&sections.active_gestures)),
    );
    put!(
        "inventory-lib-owner",
        array_list_to_xml_array(&owner_hashes(&sections.inventory_lib_owner)),
    );
    put!(
        "initial-outfit",
        array_list_to_xml_array(&outfit_hashes(&sections.initial_outfit)),
    );
    put!(
        "start_location",
        XmlValue::Text(sections.start_location.clone()),
    );
    // 546, the second assignment of the same field.
    put!(
        "seed_capability",
        XmlValue::Text(sections.seed_capability.clone()),
    );
    put!("home", XmlValue::Text(sections.home.clone()));
    put!("look_at", XmlValue::Text(sections.look_at.clone()));
    put!("max-agent-groups", XmlValue::Int(sections.max_agent_groups),);
    put!("message", XmlValue::Text(sections.welcome_message.clone()),);
    // `(Int32)(RegionX)` (551–552): a `uint` to an `int`, which keeps the bits
    // of a negative region coordinate.
    put!("region_x", XmlValue::Int(sections.region_x as i32));
    put!("region_y", XmlValue::Int(sections.region_y as i32));
    put!("region_size_x", XmlValue::Int(sections.region_size_x),);
    put!("region_size_y", XmlValue::Int(sections.region_size_y),);

    // The nine `!= String.Empty` tests (557, 564, 567, 570, 573, 576, 580, 591
    // and 597) and the `m_buddyList != null` test (586). Each is its own `if`,
    // in the pin's order, so a key the wrong condition writes is a difference
    // in the key set and not only in a value.
    if !sections.search_url.is_empty() {
        put!("search", XmlValue::Text(sections.search_url.clone()));
    }
    if !sections.agent_appearance_service_url.is_empty() {
        put!(
            "agent_appearance_service",
            XmlValue::Text(sections.agent_appearance_service_url.clone()),
        );
    }
    if !sections.map_tile_url.is_empty() {
        put!(
            "map-server-url",
            XmlValue::Text(sections.map_tile_url.clone()),
        );
    }
    if !sections.profile_url.is_empty() {
        put!(
            "profile-server-url",
            XmlValue::Text(sections.profile_url.clone()),
        );
    }
    if !sections.destinations_url.is_empty() {
        put!(
            "destination_guide_url",
            XmlValue::Text(sections.destinations_url.clone()),
        );
    }
    if !sections.avatars_url.is_empty() {
        put!(
            "avatar_picker_url",
            XmlValue::Text(sections.avatars_url.clone()),
        );
    }
    if !sections.open_id_url.is_empty() {
        put!("openid_url", XmlValue::Text(sections.open_id_url.clone()),);
        put!("openid_token", XmlValue::Text(openid_token(sections)));
    }

    if let Some(buddy_list) = &reply.buddy_list {
        put!(
            "buddy-list",
            array_list_to_xml_array(&buddy_list.to_array()),
        );
    }

    if !sections.currency.is_empty() {
        put!("currency", XmlValue::Text(sections.currency.clone()));
    }
    if !sections.classified_fee.is_empty() {
        put!(
            "classified_fee",
            XmlValue::Text(sections.classified_fee.clone()),
        );
    }

    // 600: the literal, not the `login` field `SetDefaultValues` left at 427.
    put!("login", XmlValue::Text("true".to_owned()));

    XmlValue::struct_of(members)
}

/// `ToOSDMap` (612–732) with its catch (726–731): the LLSD reply, or
/// `LLFailedLoginResponse.InternalError` when building it throws.
///
/// The throw is 675's `ArrayListToOSDArray(inventoryLibRoot)` over the null
/// the field holds until `FillOutInventoryData` finds a library root folder
/// (141, 347–352), so a grid with no `[LoginService] LibraryService` answers
/// the LLSD login form with `Internal Error` and the XML-RPC form with the
/// reply. TB350 records it.
pub fn to_osd_map(reply: &Reply) -> Llsd {
    let Some(library_root) = reply.sections.inventory_lib_root.as_deref() else {
        // The pin's catch logs before it answers the static:
        // `m_log.LogWarning("[CLIENT]: LoginResponse: Error creating LLSD
        // Response: " + e.Message)` (726–731). The message is the caught
        // exception's own text — a `NullReferenceException` whose spelling is
        // host- and runtime-local — so the warning names the cause it was
        // meant to carry, as the null-skeleton arm of `assemble` does for
        // TB347, and `docs/found/Q36f.md` records the deviation. Without the
        // line a grid with no library service answers every LLSD login with
        // an `Internal Error` and leaves nothing in the server log to
        // explain it.
        tracing::warn!(
            "[CLIENT]: LoginResponse: Error creating LLSD Response: the library root is null"
        );
        return FailedLoginResponse::internal_error().to_osd_map();
    };
    osd_map(reply, library_root)
}

/// `ToOSDMap`'s try body (614–725), reached only with the library root 675 walks.
fn osd_map(reply: &Reply, library_root: &[RootHash]) -> Llsd {
    let sections = &reply.sections;
    let mut map = Llsd::new_map();

    map.insert("first_name", Llsd::String(sections.first_name.clone()));
    map.insert("last_name", Llsd::String(sections.last_name.clone()));
    map.insert(
        "agent_access",
        Llsd::String(sections.agent_access.to_owned()),
    );
    map.insert(
        "agent_access_max",
        Llsd::String(sections.agent_access_max.to_owned()),
    );

    // `OSD.FromInteger(SimPort)` (623) over a `uint` field, which answers the
    // same bits as the `(Int32)` cast at 516.
    map.insert("sim_port", Llsd::Integer(sections.sim_port as i32));
    // `OSD.FromString(SimAddress)` (624) over the field a null destination
    // leaves null: `FromString(null)` answers an empty String, not a nil.
    map.insert(
        "sim_ip",
        Llsd::String(sections.sim_address.clone().unwrap_or_default()),
    );

    map.insert("agent_id", Llsd::Uuid(sections.agent_id));
    map.insert("real_id", Llsd::Uuid(sections.real_id));
    map.insert("session_id", Llsd::Uuid(sections.session_id));
    map.insert("secure_session_id", Llsd::Uuid(sections.secure_session_id));
    map.insert("circuit_code", Llsd::Integer(sections.circuit_code));
    map.insert(
        "seconds_since_epoch",
        Llsd::Integer(reply.seconds_since_epoch),
    );

    let mut login_flags = Llsd::new_map();
    login_flags.insert(
        "daylight_savings",
        Llsd::String(sections.dst.value().to_owned()),
    );
    login_flags.insert(
        "stipend_since_login",
        Llsd::String(sections.stipend_since_login.to_owned()),
    );
    login_flags.insert("gendered", Llsd::String(sections.gendered.to_owned()));
    login_flags.insert(
        "ever_logged_in",
        Llsd::String(sections.ever_logged_in.to_owned()),
    );
    map.insert("login-flags", wrap_osd_map(login_flags));

    let mut global_textures = Llsd::new_map();
    global_textures.insert(
        "sun_texture_id",
        Llsd::String(sections.global_textures.sun_texture_id.to_owned()),
    );
    global_textures.insert(
        "cloud_texture_id",
        Llsd::String(sections.global_textures.cloud_texture_id.to_owned()),
    );
    global_textures.insert(
        "moon_texture_id",
        Llsd::String(sections.global_textures.moon_texture_id.to_owned()),
    );
    map.insert("global-textures", wrap_osd_map(global_textures));

    map.insert(
        "seed_capability",
        Llsd::String(sections.seed_capability.clone()),
    );

    map.insert("event_categories", Llsd::Array(Vec::new()));
    // 658 is commented out at the pin, so the key is absent from this form.
    map.insert(
        "classified_categories",
        array_list_to_osd_array(&classified_hashes(sections)),
    );

    let mut ui_config = Llsd::new_map();
    ui_config.insert(
        "allow_first_life",
        Llsd::String(sections.allow_first_life.to_owned()),
    );
    map.insert("ui-config", wrap_osd_map(ui_config));

    map.insert(
        "inventory-skeleton",
        array_list_to_osd_array(&folder_hashes(&sections.inventory_skeleton)),
    );
    map.insert(
        "inventory-skel-lib",
        array_list_to_osd_array(&folder_hashes(&sections.inventory_library)),
    );
    map.insert(
        "inventory-root",
        array_list_to_osd_array(&root_hashes(&sections.inventory_root)),
    );
    // 675, with no null test: [`to_osd_map`] has already answered the catch for
    // the null case, so the list this walks is the field's own.
    map.insert(
        "inventory-lib-root",
        array_list_to_osd_array(&root_hashes(library_root)),
    );
    map.insert(
        "inventory-lib-owner",
        array_list_to_osd_array(&owner_hashes(&sections.inventory_lib_owner)),
    );
    map.insert(
        "gestures",
        array_list_to_osd_array(&gesture_hashes(&sections.active_gestures)),
    );
    map.insert(
        "initial-outfit",
        array_list_to_osd_array(&outfit_hashes(&sections.initial_outfit)),
    );
    map.insert(
        "start_location",
        Llsd::String(sections.start_location.clone()),
    );
    // 685, the second assignment of the same member.
    map.insert(
        "seed_capability",
        Llsd::String(sections.seed_capability.clone()),
    );
    map.insert("home", Llsd::String(sections.home.clone()));
    map.insert("look_at", Llsd::String(sections.look_at.clone()));
    map.insert("max-agent-groups", Llsd::Integer(sections.max_agent_groups));
    map.insert("message", Llsd::String(sections.welcome_message.clone()));
    map.insert("region_x", Llsd::Integer(sections.region_x as i32));
    map.insert("region_y", Llsd::Integer(sections.region_y as i32));
    map.insert("region_size_x", Llsd::Integer(sections.region_size_x));
    map.insert("region_size_y", Llsd::Integer(sections.region_size_y));

    put_osd(
        &mut map,
        "map-server-url",
        !sections.map_tile_url.is_empty(),
        sections.map_tile_url.clone(),
    );
    put_osd(
        &mut map,
        "profile-server-url",
        !sections.profile_url.is_empty(),
        sections.profile_url.clone(),
    );
    if !sections.open_id_url.is_empty() {
        map.insert("openid_url", Llsd::String(sections.open_id_url.clone()));
        map.insert("openid_token", Llsd::String(openid_token(sections)));
    }
    put_osd(
        &mut map,
        "search",
        !sections.search_url.is_empty(),
        sections.search_url.clone(),
    );
    put_osd(
        &mut map,
        "agent_appearance_service",
        !sections.agent_appearance_service_url.is_empty(),
        sections.agent_appearance_service_url.clone(),
    );
    put_osd(
        &mut map,
        "classified_fee",
        !sections.classified_fee.is_empty(),
        sections.classified_fee.clone(),
    );
    // `destination_guide_url`, `avatar_picker_url` and `currency` have no line
    // in this method, which is the difference from 573, 576 and 591.

    if let Some(buddy_list) = &reply.buddy_list {
        map.insert(
            "buddy-list",
            array_list_to_osd_array(&buddy_list.to_array()),
        );
    }

    map.insert("login", Llsd::String("true".to_owned()));

    map
}

fn put_osd(map: &mut Llsd, key: &str, present: bool, value: String) {
    if present {
        map.insert(key, Llsd::String(value));
    }
}

fn classified_hashes(sections: &ReplySections) -> Vec<ReplyHash> {
    sections
        .classified_categories
        .iter()
        .map(|category| ReplyHash::ClassifiedCategory {
            category_name: category.category_name.to_owned(),
            category_id: category.category_id,
        })
        .collect()
}

fn folder_hashes(hashes: &[FolderHash]) -> Vec<ReplyHash> {
    hashes
        .iter()
        .map(|hash| ReplyHash::Folder {
            name: hash.name.clone(),
            parent_id: hash.parent_id.clone(),
            version: hash.version,
            type_default: hash.type_default,
            folder_id: hash.folder_id.clone(),
        })
        .collect()
}

fn root_hashes(hashes: &[RootHash]) -> Vec<ReplyHash> {
    hashes
        .iter()
        .map(|hash| ReplyHash::Root {
            folder_id: hash.folder_id.clone(),
        })
        .collect()
}

fn gesture_hashes(hashes: &[GestureHash]) -> Vec<ReplyHash> {
    hashes
        .iter()
        .map(|hash| ReplyHash::Gesture {
            item_id: hash.item_id.clone(),
            asset_id: hash.asset_id.clone(),
        })
        .collect()
}

fn owner_hashes(hashes: &[LibraryOwnerHash]) -> Vec<ReplyHash> {
    hashes
        .iter()
        .map(|hash| ReplyHash::LibraryOwner {
            agent_id: hash.agent_id.clone(),
        })
        .collect()
}

fn outfit_hashes(hashes: &[InitialOutfit]) -> Vec<ReplyHash> {
    hashes
        .iter()
        .map(|hash| ReplyHash::InitialOutfit {
            folder_name: hash.folder_name.to_owned(),
            gender: hash.gender.to_owned(),
        })
        .collect()
}
