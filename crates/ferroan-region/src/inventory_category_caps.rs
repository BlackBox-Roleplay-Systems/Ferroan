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
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//     (`RegisterInventoryServiceHandlers` 241-300, whose
//      `CreateInventoryCategory` registration sits at 293-294 outside the
//      `ItemUpdatedCall is not null` gate at 249, and `CreateInventoryCategory`
//      1190-1278)
//   Source/OpenSim.Framework/InventoryFolderBase.cs (`Type` 61-65, `Version`
//     67-71, the four-argument constructor 87-91 and the six-argument one
//     93-99)
//   Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs
//     (`AddFolder` 344-358 and `GetFolder` 630-648)
//   Source/OpenSim.Framework/LLSDxmlEncode.cs (`Start` 53-61, `EndToNBBytes`
//     74-78, `AddMap` 81-84, `AddEndMap` 86-89 and the named `AddElem` family
//     at 497, 656 and 672)
//   Source/OpenSim.Framework/Util.cs (`UTF8NBGetbytes` 263-266)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the presence read at 1203 is the frame's
// (`ferroan-scene`'s `TerrainFrame::presence`, the frame running on its own
// thread, D6), the two service reads are `crate::inventory::InventoryClient`'s
// and `crate::inventory_ops_drive::read_folder`, and the reply is
// `ferroan_llsd::to_xml_builder` — the counterpart of the `LLSDxmlEncode2`
// family, which the pin's Source tree does not define and whose zero-integer,
// empty-string and nil-uuid spellings [`ferroan_llsd`]'s `Form::Builder`
// records as measured at the library. `EndToNBBytes` is the pin's own close and
// is UTF-8 with no byte-order mark (`Util.cs` 263-266), which is what the
// builder writes. `Retry-After: 60` (1207) has no counterpart: `CapAnswer`
// carries no header field, the seam `environment_caps.rs` 68 records for the
// same shape and [docs/found/Q911.md](../../../docs/found/Q911.md) carries for
// this one.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q911's second part (P5.117): the `CreateInventoryCategory` capability, the
//! one HTTP door a viewer has for making an inventory folder.
//!
//! The pin registers it in
//! `BunchOfCaps.RegisterInventoryServiceHandlers` (293-294) with a
//! `SimpleStreamHandler` over the module's new-cap path, and that registration
//! is the third one in the method to sit **outside** the `ItemUpdatedCall is not
//! null` gate at 249 — alongside `NewFileAgentInventory` (244-246) and
//! `CopyInventoryFromNotecard` (290-291) — so the grant is unconditional and
//! [`grant`] makes it as such. The handler checks the verb itself (1192-1196)
//! rather than the registration, which is why Ferroan dispatches on the name and
//! the handler answers a non-`POST` with a 404 of its own.
//!
//! The handler is one straight line of six refusals and one success. Every
//! refusal lands on the same `LogDebug` and the same 400 (1276-1277), including
//! the one the pin's empty `catch { }` at 1274 swallows: `AddFolder` (344-358)
//! catches nothing, so a request that never reached the service throws there and
//! the throw is that 400, not a 500. [`create_category`] keeps the two apart in
//! its own log lines and gives both the same answer.
//!
//! Two reads of scene and service state happen on two threads. The presence at
//! 1203 belongs to the frame, which is asked through one request that does not
//! take an inbound slot; the add and the double-check read at 1253 and 1257
//! belong to the inventory service, which the region's cap layer holds. Nothing
//! here waits on the frame thread to do I/O (D39).
//!
//! The body owes no new bound. It stays on `region.cap-body-bytes`, 8 MiB,
//! charged under the cap-name route by `ferroan_client`'s caps listener before
//! this module sees it, and its parse on `llsd.parsed-bytes`; the one size the
//! handler takes from the viewer is the folder name, which 1245-1246 cuts to 63
//! UTF-16 code units — the length `InventoryFolderBase.Name` keeps — and
//! [`crate::fetch_caps::truncate_utf16`] is the cut, so an astral character
//! counts as the two units it is and not as one. That cut reports under
//! [`REGION_INVENTORY_CATEGORY_FOLDER_NAME`], which is the one thing the pin's own
//! handler does not do here: it cuts and logs nothing, its debug line at
//! 1276-1277 belonging to the six body refusals and the two read failures
//! (Q911 finding 8).

use std::sync::Arc;

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapExchange, CapGrantSet, CapTarget};
use ferroan_diag::{Action, Hit, Kind, REGION_INVENTORY_CATEGORY_FOLDER_NAME, hit};
use ferroan_llsd::{Llsd, from_xml, to_xml_builder};
use ferroan_scene::TerrainFrame;

use crate::fetch_caps::truncate_utf16;
use crate::inventory::InventoryClient;
use crate::inventory_ops_drive::read_folder;

/// The name the pin registers this cap under (293), and the one
/// [`crate::caps_policy`] grants.
pub const CAP: &str = "CreateInventoryCategory";

const DEFAULT_MIME: &str = "text/html;charset=UTF-8";

/// 1245: the length the pin cuts a folder name to, in UTF-16 code units.
const MAX_FOLDER_NAME_UNITS: usize = 63;

/// Cut the viewer's folder name to [`MAX_FOLDER_NAME_UNITS`] as 1245-1246 does,
/// and report the cut under [`REGION_INVENTORY_CATEGORY_FOLDER_NAME`].
///
/// The report is of a cut and not of a length, so 1245's false branch — a name of
/// exactly 63 units — is silent and the first length that fires is 64. That is the
/// whole of what finding 8 asked for: the pin cuts here and logs nothing, its one
/// debug line at 1276-1277 belonging to the six body refusals and the two read
/// failures, so an operator could not see that a folder had been saved under a
/// different name than the viewer typed. Nothing else changes. The folder is
/// still added under the shortened name and the answer still carries the row the
/// service read back at 1261-1270, so this bound refuses nothing and moves no
/// behaviour; what it adds is the readout, and the two figures in it are the
/// pin's own measure — UTF-16 code units, because `.Length` at 1245 counts those
/// — with the observed value the count the name carried rather than the bound,
/// because that is the number the request put here.
///
/// The cut itself is [`crate::fetch_caps::truncate_utf16`]'s and is not taken
/// here: the helper is shared with the upload and save caps' name and
/// description, and moving it would move those two caps' behaviour. The boundary
/// it and .NET part company at is a standing divergence `docs/found/Q911.md`
/// records, and `the_name_cut_counts_utf16_units_and_not_characters` names both
/// figures.
fn cut_folder_name(name: &str, exchange: &CapExchange) -> String {
    let cut = truncate_utf16(name, MAX_FOLDER_NAME_UNITS);
    if cut.len() == name.len() {
        // Nothing was cut, which is 1245's `>` answering false. The byte lengths
        // are the witness and not a re-count of units: `truncate_utf16` returns
        // `text[..end]`, so an untouched name is the only name whose length it
        // keeps.
        return cut;
    }
    let asked = name.encode_utf16().count();
    let agent = exchange.agent_id.to_string();
    hit(&Hit {
        id: REGION_INVENTORY_CATEGORY_FOLDER_NAME,
        kind: Kind::Hard,
        configured: MAX_FOLDER_NAME_UNITS as u64,
        observed: u64::try_from(asked).unwrap_or(u64::MAX),
        action: Action::Truncate,
        route: &exchange.name,
        agent_id: Some(&agent),
    });
    cut
}

/// Grant the cap unconditionally, as 293-294 does.
///
/// The registration is outside the `ItemUpdatedCall is not null` gate at 249 and
/// behind no `[ClientStack.LindenCaps]` key, so there is no configuration that
/// leaves a running region without it.
pub fn grant(grants: &mut CapGrantSet) {
    grants.grant(CAP, CapTarget::Local);
}

/// 1190-1278: one `CreateInventoryCategory` request from the agent whose cap
/// path this is.
///
/// `frame` and `inventory` are the region's two halves of `m_Scene` and
/// `m_Scene.InventoryService`. Either absent is the pin's state at a different
/// moment — a region whose scene is not up, and a region with no inventory
/// connector — and each takes the 501 the pin's own null test gives at
/// 1197-1201, the frame's because the pin's `m_Scene` is never null where a cap
/// is served and `environment_caps.rs` 271-278 records the same gap taking the
/// same answer.
pub(crate) async fn create_category(
    exchange: &CapExchange,
    frame: Option<&Arc<TerrainFrame>>,
    inventory: Option<&InventoryClient>,
) -> CapAnswer {
    // 1192-1196: the verb the registration does not restrict.
    if exchange.method != "POST" {
        return status(StatusCode::NOT_FOUND, Vec::new());
    }
    // 1197-1201: `m_Scene.InventoryService == null`.
    let Some(inventory) = inventory else {
        return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
    };
    let Some(frame) = frame else {
        return status(StatusCode::NOT_IMPLEMENTED, Vec::new());
    };
    // 1203-1208: `GetScenePresence(m_AgentID)` answering null or a presence the
    // scene has deleted. Ferroan's map holds no departed presence, so the two
    // disjuncts are one `None` here, as `frame.rs` 21904-21906 records for the
    // same shape.
    let present = match frame.presence(exchange.agent_id) {
        Ok(pending) => match pending.wait().await {
            Ok(presence) => presence.is_some(),
            Err(error) => return internal(error, "the presence read the category create makes"),
        },
        Err(error) => return internal(error, "the presence read the category create makes"),
    };
    if !present {
        // 1206-1207, less the `Retry-After` the answer type cannot carry.
        return status(StatusCode::SERVICE_UNAVAILABLE, Vec::new());
    }
    // 1211-1221: the body, and 1215's cast to a map, whose failure the same
    // `catch` answers with the same 400. A document that parses and is not a map
    // would read every key below as absent and land on the same line, so the
    // test is here to keep the cast the pin makes.
    let Ok(request) = from_xml(&exchange.body) else {
        return bad_request();
    };
    if !request.is_map() {
        return bad_request();
    }
    // 1225-1250: the six tests, each of which `break`s to the one refusal.
    // `TryGetValue` answering false and the value being another OSD class are
    // the same `break` at the pin, and `Llsd::get` answers `Undef` for a key the
    // map does not hold, so one pattern test carries both.
    let Llsd::Uuid(folder_id) = request.get("folder_id") else {
        return bad_request();
    };
    // 1231-1232: the zero id is refused before the service is asked.
    if folder_id.is_nil() {
        return bad_request();
    }
    let Llsd::Uuid(parent_id) = request.get("parent_id") else {
        return bad_request();
    };
    let Llsd::String(name) = request.get("name") else {
        return bad_request();
    };
    // 1242-1246: empty, then cut. The cut is of the copy the row carries; the
    // pin reassigns `folderName` and passes the cut on, which is the same thing.
    // The cut reports under `region.inventory-category-folder-name`, which the
    // pin does not do and which changes nothing else (Q911 finding 8).
    if name.is_empty() {
        return bad_request();
    }
    let name = cut_folder_name(name, exchange);
    let Llsd::Integer(folder_type) = request.get("type") else {
        return bad_request();
    };
    // 1252: the row, over the circuit's agent and not any id the body named —
    // the handler takes no owner from the request — with the pin's `(short)`
    // narrowing of the viewer's integer and its literal version 1 (the
    // six-argument constructor at 93-99 writes `Type` and `Version` and nothing
    // else).
    let folder = crate::inventory::InvFolder {
        id: *folder_id,
        parent_id: *parent_id,
        name: name.clone(),
        type_code: short_of(*folder_type),
        version: 1,
        owner: exchange.agent_id,
    };
    // 1253-1254: the add. A refusal `break`s and a throw is the `catch` at
    // 1274, and both reach 1276; the two are kept apart in the log alone.
    match inventory.add_folder(&folder).await {
        Ok(true) => {}
        Ok(false) => return bad_request(),
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the folder the category create asked for ({}) was not added for {}: {error}; the pin's connector rethrows here and 1274 swallows it",
                folder.id,
                exchange.agent_id
            );
            return bad_request();
        }
    }
    // 1256-1259: the costly double check. `GetFolder` (630-648) catches
    // everything and answers null, so an outage reads here as the null the pin
    // `break`s on, and the warning is the pin's own error line at 644.
    let Some(found) = read_folder(inventory, exchange.agent_id, *folder_id).await else {
        return bad_request();
    };
    // 1261-1270: the four elements in the pin's order, over the row the service
    // read back and not over the one the request built — a service that moved,
    // renamed or retyped the folder answers what it now holds. `to_xml_builder`
    // writes the map, the uuid and string elements and the integer element the
    // `LLSDxmlEncode2` family does, zero and empty included.
    let mut reply = Llsd::new_map();
    reply.insert("folder_id", found.id);
    reply.insert("name", found.name.clone());
    reply.insert("parent_id", found.parent_id);
    reply.insert("type", found.type_code);
    status(StatusCode::OK, to_xml_builder(&reply))
}

/// 1276-1277: the one line every refusal reaches, and the 400 after it.
fn bad_request() -> CapAnswer {
    tracing::debug!("[CAPS]: CreateInventoryCategory failed to process request");
    status(StatusCode::BAD_REQUEST, Vec::new())
}

/// 1252's `(short)folderType`: the low sixteen bits, re-read as signed, which is
/// what C#'s narrowing cast of an `int` to a `short` does and what
/// `InventoryFolderBase.Type` (61-65) then holds. The cast wraps at 32768 and not
/// at 256, so a viewer sending 65480 gets -56 on the wire and in the reply while
/// one sending 200 gets 200; [`the_type_is_narrowed_the_way_the_pins_short_cast_narrows_it`]
/// holds the whole range and
/// `a_type_over_the_short_range_is_narrowed_before_the_service_is_asked` the wire.
fn short_of(value: i32) -> i32 {
    (value as u16 as i16) as i32
}

/// A fault the pin answers by throwing, with the line the pin's own handler
/// would log it on. The same shape `environment_caps.rs` 942-945 takes.
fn internal(error: impl std::fmt::Display, what: &'static str) -> CapAnswer {
    tracing::warn!(error = %error, "{what}");
    status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
}

fn status(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: DEFAULT_MIME.to_owned(),
        body,
        content_range: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1252's narrowing, over the values a viewer's `type` can carry.
    #[test]
    fn the_type_is_narrowed_the_way_the_pins_short_cast_narrows_it() {
        assert_eq!(short_of(0), 0, "the root folder's own type");
        assert_eq!(short_of(1), 1, "Objects");
        assert_eq!(short_of(63), 63, "the last value the cast leaves alone");
        assert_eq!(short_of(64), 64);
        assert_eq!(short_of(32_767), 32_767, "i16::MAX");
        assert_eq!(short_of(32_768), -32_768, "the first value that wraps");
        assert_eq!(short_of(65_535), -1, "the cast of -1 as an int");
        assert_eq!(short_of(-1), -1, "and a negative one survives");
        assert_eq!(short_of(i32::MIN), 0, "the low sixteen bits of it");
        assert_eq!(short_of(i32::MAX), -1, "as those of the largest are");
    }

    /// The reply's four elements, in the pin's order and over the row the
    /// service read back rather than over the one the request built.
    #[test]
    fn the_reply_names_the_four_fields_in_the_pins_order() {
        let found = crate::inventory::InvFolder {
            id: uuid::uuid!("11111111-1111-1111-1111-111111111111"),
            parent_id: uuid::uuid!("22222222-2222-2222-2222-222222222222"),
            name: "New Folder".to_owned(),
            type_code: 5,
            version: 1,
            owner: uuid::uuid!("33333333-3333-3333-3333-333333333333"),
        };
        let mut reply = Llsd::new_map();
        reply.insert("folder_id", found.id);
        reply.insert("name", found.name.clone());
        reply.insert("parent_id", found.parent_id);
        reply.insert("type", found.type_code);
        let text = String::from_utf8(to_xml_builder(&reply)).expect("the builder writes UTF-8");
        assert_eq!(
            text,
            "<llsd><map><key>folder_id</key><uuid>11111111-1111-1111-1111-111111111111</uuid>"
                .to_owned()
                + "<key>name</key><string>New Folder</string>"
                + "<key>parent_id</key><uuid>22222222-2222-2222-2222-222222222222</uuid>"
                + "<key>type</key><integer>5</integer></map></llsd>"
        );
    }

    /// The two spellings the builder family's zero rule turns on, both of which
    /// a real folder carries: a root-type folder answers `<integer />` and a
    /// service that read an empty name back answers `<string />`.
    #[test]
    fn the_zero_type_and_the_empty_name_take_the_self_closing_spellings() {
        let mut reply = Llsd::new_map();
        reply.insert("type", 0);
        reply.insert("name", String::new());
        let text = String::from_utf8(to_xml_builder(&reply)).expect("the builder writes UTF-8");
        assert!(text.contains("<key>type</key><integer />"), "{text}");
        assert!(text.contains("<key>name</key><string />"), "{text}");
    }

    /// 1245-1246's cut, taken over the helper the upload cap uses: an astral
    /// character is the two UTF-16 code units it is, so 63 units of them cut at
    /// 31 characters and not at 63. The pin and Ferroan part company at the
    /// boundary and nowhere inside it, and the test names both figures rather
    /// than leaving Ferroan's to stand for the pin's. `Substring(0, 63)` counts
    /// the 63rd unit whatever it holds, so it splits the 32nd character's pair
    /// and keeps its high surrogate alone; `Util.UTF8NBGetbytes` (`Util.cs`
    /// 263-266) then writes that lone surrogate as U+FFFD, the encoder's
    /// fallback. The two steps modelled below are the pin's own two, and what
    /// they leave is the divergence `docs/found/Q911.md` records: 32 characters,
    /// 63 units and 127 bytes against Ferroan's 31, 62 and 124.
    #[test]
    fn the_name_cut_counts_utf16_units_and_not_characters() {
        let ascii = "a".repeat(80);
        assert_eq!(
            truncate_utf16(&ascii, MAX_FOLDER_NAME_UNITS)
                .chars()
                .count(),
            MAX_FOLDER_NAME_UNITS
        );
        let astral = "\u{1F600}".repeat(80);
        let cut = truncate_utf16(&astral, MAX_FOLDER_NAME_UNITS);
        assert_eq!(cut.chars().count(), 31, "63 units, 31 characters");
        assert_eq!(cut.encode_utf16().count(), 62, "and no partial character");
        assert_eq!(cut.len(), 124, "31 characters of four bytes each");
        // The pin's two steps over the same name.
        let units: Vec<u16> = astral.encode_utf16().take(MAX_FOLDER_NAME_UNITS).collect();
        let pin = String::from_utf16_lossy(&units);
        assert_eq!(units.len(), 63, "the pin counts the 63rd unit");
        assert_eq!(pin.chars().count(), 32, "31 characters and a replacement");
        assert_eq!(
            pin.encode_utf16().count(),
            63,
            "the replacement is one unit"
        );
        assert_eq!(pin.len(), 127, "124 bytes of name and three of U+FFFD");
        assert!(pin.ends_with('\u{FFFD}'), "{pin:?}");
        assert_ne!(pin, cut, "the divergence docs/found/Q911.md records");
        let short = "Folder".to_owned();
        assert_eq!(
            truncate_utf16(&short, MAX_FOLDER_NAME_UNITS),
            short,
            "a name under the cut is left alone"
        );
    }

    /// A body that is not LLSD XML, and one that is LLSD but not a map, both
    /// take 1219's 400 — the first through the `catch` at 1217 and the second
    /// through the cast at 1215.
    #[test]
    fn a_body_that_is_not_a_map_is_the_parse_failure() {
        assert!(from_xml(b"<llsd><array><integer>1</integer></array></llsd>").is_ok());
        let array = from_xml(b"<llsd><array><integer>1</integer></array></llsd>")
            .expect("an array is LLSD");
        assert!(
            !array.is_map(),
            "and is not a map, which 1215's cast refuses"
        );
        assert!(from_xml(b"not llsd at all").is_err());
    }

    /// The grant is the name the pin registers, and it is local.
    #[test]
    fn the_grant_is_the_names_the_pin_registers() {
        assert_eq!(CAP, "CreateInventoryCategory");
        let mut grants = CapGrantSet::default();
        grant(&mut grants);
        assert!(
            grants.contains(CAP),
            "the cap is granted after the grant runs"
        );
    }

    /// The two halves above of this cap's road, held over the production route
    /// rather than over the two helpers each test calls by hand: the grant comes
    /// out of `caps_policy::cap_grants` through `RegionConfig::from_configs`
    /// (`config.rs` 1261), and the request is dispatched by `FetchCaps::handle`
    /// (`fetch_caps.rs` 479), whose arm at 504-511 is the only caller of
    /// [`create_category`] a running region has.
    ///
    /// Neither half is witnessed elsewhere. [`the_grant_is_the_names_the_pin_registers`]
    /// calls [`grant`] itself, so dropping
    /// `crate::inventory_category_caps::grant(&mut grants);` from `caps_policy.rs`
    /// (97) leaves it green, and every test below calls `create_category`
    /// directly, so dropping the `fetch_caps.rs` match arm leaves them all green
    /// too — the exchange would fall to `_ => CapAnswer::miss()` and the viewer
    /// would get no answer at all for a cap its cap set was told to call.
    ///
    /// The inventory client is the one thing here that cannot be hand-built:
    /// `FetchCaps::new` reads `config.inventory_server_uri` (380-386), so the
    /// mock's address has to travel through `[InventoryService]`
    /// `InventoryServerURI` and come back out of the config. The two bodies
    /// asserted at the end are the proof it did.
    #[tokio::test]
    async fn the_grant_and_the_dispatch_are_the_production_caps_route_and_not_the_helpers() {
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        *mock.found.lock().unwrap() =
            Some(found_row(FOLDER, PARENT, "Renamed By The Route", 4, VIEWER));
        let (_client, base) = category_service_and_uri(mock.clone()).await;

        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\nWorldMapModule=None\n\
             [InventoryService]\nInventoryServerURI={base}\n"
        ))
        .expect("the config the route below is built from parses");
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .expect("the region config parses");
        let config =
            crate::config::RegionConfig::from_configs(&server, &regions).expect("from_configs");

        // 293-294's registration, through the route that makes it: `from_configs`
        // builds the set the region serves at `config.rs` 1261, and the viewer's
        // cap list is that set.
        assert!(
            config.cap_grants.contains(CAP),
            "the region's own cap set carries the name 293 registers"
        );

        let fetch = Arc::new(crate::fetch_caps::FetchCaps::new(&config));
        fetch.bind_frame(frame);
        let answer = fetch.service()(post(
            VIEWER,
            "POST",
            body(FOLDER, PARENT, "Q911Category", 3),
        ))
        .await;
        assert!(
            answer.handled,
            "the dispatch arm answered rather than missed"
        );
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.content_type, DEFAULT_MIME);
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            format!(
                "<llsd><map><key>folder_id</key><uuid>{FOLDER}</uuid><key>name</key>\
                 <string>Renamed By The Route</string><key>parent_id</key><uuid>{PARENT}</uuid>\
                 <key>type</key><integer>4</integer></map></llsd>"
            ),
            "1261-1270's four elements over the row the service read back"
        );
        let bodies = mock.bodies();
        assert_eq!(
            bodies.len(),
            2,
            "1253's add and 1257's double check reached the service the config named: {bodies:?}"
        );
        assert_eq!(field(&bodies[0], "METHOD"), "ADDFOLDER");
        assert_eq!(
            field(&bodies[0], "Owner"),
            VIEWER.to_string(),
            "1252's owner, off the exchange's agent and not off the body"
        );
        assert_eq!(field(&bodies[1], "METHOD"), "GETFOLDER");
    }

    // -----------------------------------------------------------------------
    // The handler over a real frame and a real client
    // -----------------------------------------------------------------------

    use std::sync::Mutex;

    use axum::response::IntoResponse;
    use ferroan_http::url_decode;
    use ferroan_scene::{AvatarLook, DeleteRights, Presence, ViewerLink, terse::ViewerFeed};
    use uuid::Uuid;

    /// The name bound's counter is process-global and two tests in this binary
    /// fire the bound: the report test below and
    /// `a_name_over_the_cut_is_cut_before_the_service_is_asked`. Both take this
    /// one lock in turn, so the counter delta the report test reads across its
    /// three names cannot be moved by the sibling's cut landing inside the
    /// window. A static inside either test would be a lock nobody else holds —
    /// two function-local statics are two locks.
    ///
    /// The shape is `descendents.rs`'s `TEXT_METRICS` and `frame.rs`'s
    /// `INVENTORY_OP_JOBS_METRICS` in `ferroan-scene`; the type is not theirs.
    /// Those sit in synchronous `#[test]` fns — all seven of `frame.rs`'s takes
    /// are — where a `std` guard costs nothing and reads through the poison so
    /// that a test panicking under the lock does not poison its sibling. These
    /// two are `#[tokio::test]`, and `clippy::await_holding_lock` is in this
    /// workspace's lint set through `-D warnings` and denies a `std` guard held
    /// across an await point. So the type is the one this crate already carries
    /// for the same job, `give_drive.rs`'s `WALK_METRICS`. A `tokio` mutex does
    /// not poison: the guard drops on unwind and releases, which is the
    /// guarantee the poison read bought, and bought without the read.
    ///
    /// The lock is for the counter and not for the ring. The ring holds the
    /// first report for an id inside the 60-second window, so which test owns
    /// the slot is whichever ran first, and no lock can say which that is. What
    /// makes the slot exact is that both tests fire the bound at the same
    /// observed figure — one unit past the bound — so the ring carries 64 from
    /// either. See
    /// `a_cut_folder_name_reports_the_name_and_an_exact_one_reports_nothing`.
    static NAME_METRICS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// The agent the rig seats. The handler reads it off the exchange and not off
    /// the body — 1203 asks for this presence and 1252 writes it as the row's
    /// owner — so every test below asserts the owner on the wire.
    const VIEWER: Uuid = Uuid::from_u128(0x911c_0000_0000_4000_8000_0000_0000_0001);
    /// A viewer the frame holds no presence for: 1203-1208's null.
    const STRANGER: Uuid = Uuid::from_u128(0x911c_0000_0000_4000_8000_0000_0000_0002);
    /// The folder the body names, and not the zero id 1231-1232 refuses.
    const FOLDER: Uuid = Uuid::from_u128(0x911c_0000_0000_0000_0000_0000_0000_9001);
    /// The parent the body names.
    const PARENT: Uuid = Uuid::from_u128(0x911c_0000_0000_0000_0000_0000_0000_9002);

    /// A frame with [`VIEWER`] seated in it, the way the login flow leaves it: an
    /// attached feed with an open circuit and a presence at the region's middle.
    /// The feed's hold is returned because the circuit closes with it.
    async fn frame_with_viewer() -> (Arc<TerrainFrame>, Arc<ViewerFeed>) {
        frame_seated(VIEWER).await
    }

    /// [`frame_with_viewer`] over any agent. The seat, the look and the arrival are
    /// the same for every agent 1203 asks for, and the category replay needs a frame
    /// holding a presence for the agent the recording named and not for [`VIEWER`]:
    /// 1252 writes the circuit's agent as the row's owner and the recording records
    /// that owner, while 1203's two cases need a frame that holds **no** presence for
    /// it, which is what [`frame_with_viewer`] gives and what
    /// `every_recorded_category_case_replays` asks for by name.
    async fn frame_seated(agent: Uuid) -> (Arc<TerrainFrame>, Arc<ViewerFeed>) {
        let frame = Arc::new(
            TerrainFrame::start_without_map()
                .expect("a region with no heightmap still starts a frame"),
        );
        let feed = frame.new_feed();
        frame
            .attach(
                agent,
                ViewerLink {
                    rights: DeleteRights::default(),
                    god: ferroan_scene::GodController::default(),
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
                    look: Arc::new(AvatarLook {
                        outfit: Default::default(),
                        first_name: "Q911".to_string(),
                        last_name: "Category".to_string(),
                        title: String::new(),
                        visual_params: Vec::new(),
                        texture: Vec::new(),
                        height: 1.9,
                        hover: 0.0,
                    }),
                    teleport_flags: Arc::new(std::sync::atomic::AtomicU32::new(1 << 7)),
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .arrive(
                agent,
                Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0; 3],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                [1.0, 0.0, 0.0],
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        (frame, feed)
    }

    /// The mock inventory service this handler reads and writes: `ADDFOLDER`,
    /// whose answer the knob holds, and `GETFOLDER`, whose row the reply is built
    /// over. Every body is recorded in order, so a test reads the owner, the name
    /// and the version off the wire and not off the struct the handler built.
    #[derive(Clone)]
    struct MockCategory {
        /// What `ADDFOLDER` answers: 1254's `if (!added) break` on false.
        answer: Arc<Mutex<bool>>,
        /// `ADDFOLDER`'s HTTP status, for the road 1253's throw takes instead. A
        /// service answering a status that is not a 2xx makes `InventoryClient::post`
        /// answer `Err` (`inventory.rs` 713-715), the way the pin's
        /// `EnsureSuccessStatusCode` at 836 does, and 1274's `catch` takes it from
        /// there; a `false` is 1254's `break` and a different arm of the same match.
        /// `None` is the 200 every case answers today.
        add_status: Arc<Mutex<Option<u16>>>,
        /// The row `GETFOLDER` answers, or `None` for the null 1257 breaks on. An
        /// outage and a folder that is not there read alike, as `GetFolder`
        /// (630-648) catches everything.
        found: Arc<Mutex<Option<String>>>,
        /// `GETFOLDER`'s HTTP status, for 1257's throw. [`read_folder`] folds the
        /// `Err` into the `None` 1258 breaks on, which is what the pin's connector
        /// does at 630-648, so the two roads reach the same 400 by different arms.
        read_status: Arc<Mutex<Option<u16>>>,
        recorded: Arc<Mutex<Vec<String>>>,
    }

    impl MockCategory {
        fn new() -> Self {
            Self {
                answer: Arc::new(Mutex::new(true)),
                add_status: Arc::new(Mutex::new(None)),
                found: Arc::new(Mutex::new(None)),
                read_status: Arc::new(Mutex::new(None)),
                recorded: Arc::new(Mutex::new(Vec::new())),
            }
        }
        /// The request bodies, in order.
        fn bodies(&self) -> Vec<String> {
            self.recorded.lock().unwrap().clone()
        }
        /// Forget what has been recorded, for a walk that serves several recorded
        /// cases over this one mock.
        fn clear(&self) {
            self.recorded.lock().unwrap().clear();
        }
    }

    async fn category_service(mock: MockCategory) -> InventoryClient {
        let (client, _base) = category_service_and_uri(mock).await;
        client
    }

    /// [`category_service`] over the base uri as well, for the one test that
    /// hands the address to a [`crate::fetch_caps::FetchCaps`] and lets the
    /// production constructor build the client from it.
    async fn category_service_and_uri(mock: MockCategory) -> (InventoryClient, String) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let route = mock.clone();
            let app = axum::Router::new().route(
                "/xinventory",
                axum::routing::post(move |request: axum::extract::Request| {
                    let mock = route.clone();
                    async move {
                        let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                            .await
                            .unwrap();
                        let body = String::from_utf8_lossy(&bytes).into_owned();
                        mock.recorded.lock().unwrap().push(body.clone());
                        let method = field(&body, "METHOD");
                        // The status the two knobs name, which is how a throw reaches
                        // the handler: a non-2xx is an `Err` out of `post` and the
                        // handler's `catch` at 1274 takes it, where a 200 answering
                        // `False` is 1254's `break`.
                        let status = match method.as_str() {
                            "ADDFOLDER" => *mock.add_status.lock().unwrap(),
                            "GETFOLDER" => *mock.read_status.lock().unwrap(),
                            _ => None,
                        };
                        let answer = match method.as_str() {
                            "ADDFOLDER" => *mock.answer.lock().unwrap(),
                            "GETFOLDER" => true,
                            _ => false,
                        };
                        let reply = match method.as_str() {
                            "GETFOLDER" => mock.found.lock().unwrap().clone(),
                            _ => None,
                        };
                        let reply = reply.unwrap_or_else(|| {
                            format!(
                                "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
                                if answer { "True" } else { "False" }
                            )
                        });
                        let status = status
                            .and_then(|code| axum::http::StatusCode::from_u16(code).ok())
                            .unwrap_or(axum::http::StatusCode::OK);
                        (status, reply).into_response()
                    }
                }),
            );
            axum::serve(listener, app).await.unwrap();
        });
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let client = InventoryClient::new(&base, http).expect("the mock service has a uri");
        (client, base)
    }

    /// The LLSD XML body a viewer's `CreateInventoryCategory` POST carries, over
    /// the four keys 1225-1250 reads.
    fn body_str(folder: Uuid, parent: Uuid, name: &str, type_code: i32) -> String {
        format!(
            "<llsd><map><key>folder_id</key><uuid>{folder}</uuid><key>parent_id</key>\
             <uuid>{parent}</uuid><key>name</key><string>{name}</string><key>type</key>\
             <integer>{type_code}</integer></map></llsd>"
        )
    }

    /// [`body_str`] as the bytes the exchange carries.
    fn body(folder: Uuid, parent: Uuid, name: &str, type_code: i32) -> Vec<u8> {
        body_str(folder, parent, name, type_code).into_bytes()
    }

    fn post(agent: Uuid, method: &str, body: Vec<u8>) -> CapExchange {
        CapExchange {
            name: CAP.to_owned(),
            path: format!("/CAPS/{CAP}/0000/"),
            method: method.to_owned(),
            query: String::new(),
            range: None,
            body,
            agent_id: agent,
            peer: None,
        }
    }

    /// One `Key=VALUE` term of a recorded body, empty when the body carries none.
    /// The prefix is taken at the start of a term, so `ID=` does not match the
    /// tail of `ParentID=`.
    fn field(body: &str, key: &str) -> String {
        body.split('&')
            .find_map(|pair| pair.strip_prefix(&format!("{key}=")))
            .unwrap_or_default()
            .to_owned()
    }

    /// The row `GETFOLDER` answers, over the six fields the connector reads back
    /// (`XInventoryServicesConnector.cs` 630-648).
    fn found_row(id: Uuid, parent: Uuid, name: &str, type_code: i32, owner: Uuid) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>True</RESULT><folder type=\"List\">\
             <ParentID>{parent}</ParentID><Type>{type_code}</Type><Version>7</Version>\
             <Name>{name}</Name><Owner>{owner}</Owner><ID>{id}</ID></folder></ServerResponse>"
        )
    }

    /// The success road, held over a frame, a client and a seated viewer: 1252's
    /// row goes out over the circuit's agent, and the reply carries the row the
    /// service read back and not the one the request built. The name, the type and
    /// the version seeded below differ from the request's on purpose, so a reply
    /// built over the request instead of the read-back fails here.
    #[tokio::test]
    async fn a_post_over_a_seated_viewer_adds_the_folder_and_answers_the_row_read_back() {
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        *mock.found.lock().unwrap() = Some(found_row(
            FOLDER,
            PARENT,
            "Renamed By The Service",
            9,
            VIEWER,
        ));
        let client = category_service(mock.clone()).await;
        let answer = create_category(
            &post(VIEWER, "POST", body(FOLDER, PARENT, "Q911Category", 3)),
            Some(&frame),
            Some(&client),
        )
        .await;
        assert!(answer.handled, "the cap handled the request");
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.content_type, DEFAULT_MIME);
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            format!(
                "<llsd><map><key>folder_id</key><uuid>{FOLDER}</uuid><key>name</key>\
                 <string>Renamed By The Service</string><key>parent_id</key><uuid>{PARENT}</uuid>\
                 <key>type</key><integer>9</integer></map></llsd>"
            ),
            "1261-1270's four elements, in the pin's order, over the read-back row"
        );
        let bodies = mock.bodies();
        assert_eq!(
            bodies.len(),
            2,
            "1253's add and 1257's double check, and nothing else: {bodies:?}"
        );
        let added = &bodies[0];
        assert_eq!(field(added, "METHOD"), "ADDFOLDER");
        assert_eq!(field(added, "ID"), FOLDER.to_string(), "1225's folder_id");
        assert_eq!(
            field(added, "ParentID"),
            PARENT.to_string(),
            "1228's parent_id"
        );
        assert_eq!(field(added, "Name"), "Q911Category", "1230's name");
        assert_eq!(field(added, "Type"), "3", "1249's type, un-narrowed at 3");
        assert_eq!(
            field(added, "Version"),
            "1",
            "the six-argument constructor's literal, and not a field of the packet"
        );
        assert_eq!(
            field(added, "Owner"),
            VIEWER.to_string(),
            "1252's `remoteClient.AgentId`: no field of the body names an owner"
        );
        assert_eq!(field(&bodies[1], "METHOD"), "GETFOLDER");
        assert_eq!(
            field(&bodies[1], "PRINCIPAL"),
            VIEWER.to_string(),
            "1257 reads back as the circuit's agent"
        );
    }

    /// How many cuts the name bound has reported, read off the counter and not
    /// off the ring: the counter is exact and the ring holds the first hit of the
    /// minute, so a test that needs a figure per call takes it from here.
    fn name_cuts() -> u64 {
        let needle = format!(
            "ferroan_limit_hits_total{{limit=\"{}\",action=\"truncate\"}} ",
            ferroan_diag::REGION_INVENTORY_CATEGORY_FOLDER_NAME
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
            .unwrap_or(0)
    }

    /// 1245's cut reports and 1245's false branch does not (Q911 finding 8).
    ///
    /// The review's finding was that the cut left no readout at all: the handler
    /// took the viewer's name, shortened it and wrote the short one with nothing
    /// recorded, so an operator could not see that a folder had been saved under
    /// a different name than the viewer typed. The pin is no better — its one
    /// debug line at 1276-1277 belongs to the six body refusals at 1225-1250 and
    /// the two read failures at 1211-1221, and a name it cut is none of those —
    /// so what this bound adds is the report and nothing else: the folder is
    /// still added under the shortened name and the answer is still the row the
    /// service read back.
    ///
    /// Each of the three names is driven through `create_category` over a real
    /// frame, a real client and a seated viewer and not through `cut_folder_name`
    /// by hand, because the finding is about the production road. The witness is
    /// the `Name` term on the wire with the counter beside it, so reverting the
    /// call site to `truncate_utf16` reddens this test and a test over the helper
    /// alone would stay green.
    ///
    /// The order the counter needs. The 63-unit name goes first and is the one
    /// that must be silent, so a report where none belongs is measured before
    /// anything can fire; the 64-unit name then moves the counter by one and the
    /// 80-unit name by one more. `NAME_METRICS` is what makes those deltas
    /// exact: the sibling cut test fires the same bound and libtest runs the two
    /// in parallel threads of one binary, so an unlocked delta read across a call
    /// can be moved by the other test's cut. The 80 stays a second length on
    /// purpose, and the assertion after it is the only thing that witnesses
    /// why: the ring holds the first hit of the minute and not the last, so a
    /// second cut adds no line, and were the ring to hold the last instead that
    /// assertion would carry an `observed=80` the first does not. The
    /// `observed=64` line above is measured *before* the 80 cut and so cannot
    /// see it either way.
    #[tokio::test]
    async fn a_cut_folder_name_reports_the_name_and_an_exact_one_reports_nothing() {
        let _guard = NAME_METRICS.lock().await;
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        *mock.found.lock().unwrap() = Some(found_row(
            FOLDER,
            PARENT,
            "Renamed By The Service",
            3,
            VIEWER,
        ));
        let client = category_service(mock.clone()).await;

        /// One request over the three names, answering the handler and returning
        /// the `ADDFOLDER` body it sent.
        async fn ask(
            frame: &Arc<TerrainFrame>,
            client: &InventoryClient,
            mock: &MockCategory,
            name: &str,
        ) -> (CapAnswer, String) {
            let seen = mock.bodies().len();
            let answer = create_category(
                &post(VIEWER, "POST", body(FOLDER, PARENT, name, 3)),
                Some(frame),
                Some(client),
            )
            .await;
            let bodies = mock.bodies();
            assert_eq!(
                bodies.len(),
                seen + 2,
                "1253's add and 1257's double check, and nothing else: {bodies:?}"
            );
            assert_eq!(field(&bodies[seen], "METHOD"), "ADDFOLDER");
            (answer, field(&bodies[seen], "Name"))
        }

        // 1245's false branch: 63 units, cut to nothing, reported to nobody.
        let exact = "e".repeat(MAX_FOLDER_NAME_UNITS);
        let before = name_cuts();
        let (answer, sent) = ask(&frame, &client, &mock, &exact).await;
        assert!(answer.handled, "the cap handled the request");
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            name_cuts(),
            before,
            "a name of exactly {} units takes 1245's `>` as false and reports \
             nothing, which is what the review asked to be verified",
            MAX_FOLDER_NAME_UNITS
        );
        assert_eq!(sent, exact, "and the whole name reaches the service");

        // 64 units: the first length the bound fires.
        let over = "o".repeat(MAX_FOLDER_NAME_UNITS + 1);
        let (answer, sent) = ask(&frame, &client, &mock, &over).await;
        assert!(answer.handled, "a cut name is still answered");
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            name_cuts(),
            before + 1,
            "the cut of one unit past the bound reported once"
        );
        assert_eq!(
            sent.encode_utf16().count(),
            MAX_FOLDER_NAME_UNITS,
            "and what the service was sent is the cut name, 63 units of it"
        );
        let report = ferroan_diag::render();
        // One figure and not a pair. The lock orders the two tests that fire
        // this bound and does not say which runs first, so which test owns the
        // ring's slot is the order the lock happens to give; what is exact is
        // that both fire at one unit past the bound, so the slot carries
        // `observed=64` from whichever ran first and the sibling's 64 and this
        // test's 64 are the same 64. This line is measured before the third ask
        // below and says nothing about it; that ask's witness is the comparison
        // after it.
        assert!(
            report.contains(&format!(
                "limit {} hard truncate configured={} observed={} route={CAP}",
                ferroan_diag::REGION_INVENTORY_CATEGORY_FOLDER_NAME,
                MAX_FOLDER_NAME_UNITS,
                MAX_FOLDER_NAME_UNITS + 1,
            )),
            "the readout is the bound's own id, the pin's own measure, the cap's \
             own route and the one unit past the bound this call cut: {report}"
        );

        // This bound's own ring lines, taken here so the comparison after the
        // cut has something to compare against. Two filters and not one:
        // `render` is process-global and carries this id twice, once as a ring
        // line and once as the `# limits` counter row whose `hits` figure the
        // 80 cut is about to move, so matching the id alone would compare a
        // counter against itself. The ring line is the one `hit` formats, and it
        // is the only line here that begins `limit `.
        let this_bound = |text: &str| -> Vec<String> {
            text.lines()
                .filter(|line| {
                    line.starts_with("limit ")
                        && line.contains(ferroan_diag::REGION_INVENTORY_CATEGORY_FOLDER_NAME)
                })
                .map(str::to_owned)
                .collect()
        };
        let before_the_80 = this_bound(&report);
        assert!(
            !before_the_80.is_empty(),
            "the assertion above matched a line, so this bound is in the render \
             and the comparison below is not vacuous: {report}"
        );

        // 80 units, a second length on purpose: the counter moves and the ring
        // does not, the ring holding the first hit of the minute and not the
        // last.
        let long = "a".repeat(80);
        let (answer, sent) = ask(&frame, &client, &mock, &long).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            name_cuts(),
            before + 2,
            "a second cut reports a second time, the suppression being in the \
             log line and not in the counter"
        );
        assert_eq!(
            sent.encode_utf16().count(),
            MAX_FOLDER_NAME_UNITS,
            "and the name on the wire is 63 units of the 80"
        );

        // The witness the doc above claims: a second cut at a second length adds
        // no ring line and replaces none. The counter moved by one, so the cut
        // was reported and counted; what the ring kept is the first hit of the
        // minute, because `take_log` suppresses a second hit inside
        // `RATE_INTERVAL` and pushes nothing. Were the ring to hold the last hit
        // instead, `after_the_80` would carry an `observed=80` line the first
        // does not and this would fail.
        let after_the_80 = this_bound(&ferroan_diag::render());
        assert_eq!(
            before_the_80, after_the_80,
            "the 80-unit cut added no ring line and replaced none: the ring holds \
             the first hit of the minute and not the last"
        );
    }

    /// 1249's `(short)` narrowing, carried onto the wire: a viewer sending 65480
    /// gets -56 in the add, which is the value the reply then reads back. A value
    /// under 32768 passes through untouched, as
    /// [`the_type_is_narrowed_the_way_the_pins_short_cast_narrows_it`] holds over
    /// the whole range.
    #[tokio::test]
    async fn a_type_over_the_short_range_is_narrowed_before_the_service_is_asked() {
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        *mock.found.lock().unwrap() = Some(found_row(FOLDER, PARENT, "Narrowed", -56, VIEWER));
        let client = category_service(mock.clone()).await;
        let answer = create_category(
            &post(VIEWER, "POST", body(FOLDER, PARENT, "Narrowed", 65_480)),
            Some(&frame),
            Some(&client),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            field(&mock.bodies()[0], "Type"),
            "-56",
            "the low sixteen bits of 65480 re-read as signed"
        );
        assert!(
            String::from_utf8_lossy(&answer.body).contains("<integer>-56</integer>"),
            "and the reply carries the same narrowed value"
        );
    }

    /// 1192-1196: the registration restricts no verb and the handler checks it
    /// itself, so a `GET` on this cap path is a 404 of its own and reaches no
    /// scene read and no service call.
    #[tokio::test]
    async fn a_verb_that_is_not_post_is_the_404_the_handler_gives() {
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        let client = category_service(mock.clone()).await;
        for method in ["GET", "PUT", "HEAD", "POST "] {
            let answer = create_category(
                &post(VIEWER, method, body(FOLDER, PARENT, "Q911Category", 3)),
                Some(&frame),
                Some(&client),
            )
            .await;
            assert_eq!(
                answer.status,
                StatusCode::NOT_FOUND,
                "{method:?} is not POST, and 1192-1196 answers 404"
            );
            assert!(answer.body.is_empty(), "and answers no body");
        }
        assert!(
            mock.bodies().is_empty(),
            "the verb is checked before anything is read: {:?}",
            mock.bodies()
        );
    }

    /// 1197-1201: a region with no inventory connector answers 501, before the
    /// presence is read.
    #[tokio::test]
    async fn a_region_with_no_inventory_service_answers_the_501() {
        let (frame, _feed) = frame_with_viewer().await;
        let answer = create_category(
            &post(VIEWER, "POST", body(FOLDER, PARENT, "Q911Category", 3)),
            Some(&frame),
            None,
        )
        .await;
        assert_eq!(answer.status, StatusCode::NOT_IMPLEMENTED);
        assert!(answer.body.is_empty());
    }

    /// 1203-1208: a viewer the frame holds no presence for is refused with a 503
    /// and no body, and the refusal is before the body is parsed — a stranger's
    /// unreadable document takes the 503 and not the 400.
    #[tokio::test]
    async fn a_viewer_the_frame_holds_no_presence_gets_the_503_before_the_body_is_read() {
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        let client = category_service(mock.clone()).await;
        let answer = create_category(
            &post(STRANGER, "POST", b"not llsd at all".to_vec()),
            Some(&frame),
            Some(&client),
        )
        .await;
        assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(answer.body.is_empty());
        assert!(
            mock.bodies().is_empty(),
            "no service call is made for a viewer who is not here: {:?}",
            mock.bodies()
        );
    }

    /// The six body tests at 1225-1250, each of which `break`s to the one refusal
    /// at 1276-1277, and the two read failures at 1211-1221. Every one of the
    /// eight answers the same 400 with the same empty body, and none of them
    /// reaches the service.
    #[tokio::test]
    async fn every_body_the_pin_refuses_is_the_same_400_and_spends_no_request() {
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        let client = category_service(mock.clone()).await;
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("not LLSD at all", b"not llsd at all".to_vec()),
            (
                "LLSD that is not a map",
                b"<llsd><array><integer>1</integer></array></llsd>".to_vec(),
            ),
            (
                "no folder_id",
                body_str(PARENT, PARENT, "Q911Category", 3)
                    .replace(&format!("<key>folder_id</key><uuid>{PARENT}</uuid>"), "")
                    .into_bytes(),
            ),
            (
                "a zero folder_id",
                body(Uuid::nil(), PARENT, "Q911Category", 3),
            ),
            (
                "a parent_id that is not a uuid",
                body_str(FOLDER, PARENT, "Q911Category", 3)
                    .replace(
                        &format!("<key>parent_id</key><uuid>{PARENT}</uuid>"),
                        "<key>parent_id</key><integer>1</integer>",
                    )
                    .into_bytes(),
            ),
            (
                "a name that is not a string",
                body_str(FOLDER, PARENT, "Q911Category", 3)
                    .replace(
                        "<key>name</key><string>Q911Category</string>",
                        "<key>name</key><integer>1</integer>",
                    )
                    .into_bytes(),
            ),
            ("an empty name", body(FOLDER, PARENT, "", 3)),
            (
                "a type that is not an integer",
                body_str(FOLDER, PARENT, "Q911Category", 3)
                    .replace(
                        "<key>type</key><integer>3</integer>",
                        "<key>type</key><string>three</string>",
                    )
                    .into_bytes(),
            ),
        ];
        for (name, request) in cases {
            let answer =
                create_category(&post(VIEWER, "POST", request), Some(&frame), Some(&client)).await;
            assert_eq!(
                answer.status,
                StatusCode::BAD_REQUEST,
                "{name} is the 400 at 1276-1277"
            );
            assert!(answer.body.is_empty(), "{name} carries no body");
            assert_eq!(answer.content_type, DEFAULT_MIME, "{name}");
        }
        assert!(
            mock.bodies().is_empty(),
            "every refusal is before 1253's add: {:?}",
            mock.bodies()
        );
    }

    /// 1253-1254: an add the service refuses is the same 400 as a body that could
    /// not be read, and the refusal ends the handler — no double check follows it.
    #[tokio::test]
    async fn a_folder_the_service_refused_to_add_is_the_same_400_and_stops_there() {
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        *mock.answer.lock().unwrap() = false;
        let client = category_service(mock.clone()).await;
        let answer = create_category(
            &post(VIEWER, "POST", body(FOLDER, PARENT, "Q911Category", 3)),
            Some(&frame),
            Some(&client),
        )
        .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert!(answer.body.is_empty());
        let bodies = mock.bodies();
        assert_eq!(
            bodies.len(),
            1,
            "1253's add and nothing after it, because 1254 `break`s: {bodies:?}"
        );
        assert_eq!(field(&bodies[0], "METHOD"), "ADDFOLDER");
    }

    /// 1256-1259: the double check answering null — an outage and a folder that is
    /// not there read alike — is the same 400, and the add was already made.
    #[tokio::test]
    async fn a_folder_the_service_cannot_read_back_is_the_same_400() {
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        let client = category_service(mock.clone()).await;
        let answer = create_category(
            &post(VIEWER, "POST", body(FOLDER, PARENT, "Q911Category", 3)),
            Some(&frame),
            Some(&client),
        )
        .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        let bodies = mock.bodies();
        assert_eq!(
            bodies.len(),
            2,
            "both calls were made, and the answer is the null at 1257: {bodies:?}"
        );
        assert_eq!(field(&bodies[0], "METHOD"), "ADDFOLDER");
        assert_eq!(field(&bodies[1], "METHOD"), "GETFOLDER");
    }

    /// 1245-1246: the name is cut to 63 UTF-16 code units before the row is built,
    /// so the cut reaches the wire and not only the reply.
    ///
    /// `NAME_METRICS` is taken because this test fires the bound as much as the
    /// report test does: 64 units are past 1245's `>`, so `cut_folder_name`
    /// records this one too, and an unlocked run of the two moves the report
    /// test's counter delta. The name is one unit past the bound and not
    /// something longer so that the ring the report test reads is exact
    /// whichever of the two ran first: both cut at `observed=64`, and a longer
    /// name here would put a second figure in that ring and make the report
    /// test's one figure an order of the dice again.
    #[tokio::test]
    async fn a_name_over_the_cut_is_cut_before_the_service_is_asked() {
        let _guard = NAME_METRICS.lock().await;
        let (frame, _feed) = frame_with_viewer().await;
        let mock = MockCategory::new();
        *mock.found.lock().unwrap() = Some(found_row(FOLDER, PARENT, "cut", 3, VIEWER));
        let client = category_service(mock.clone()).await;
        let long = "Q".repeat(MAX_FOLDER_NAME_UNITS + 1);
        let answer = create_category(
            &post(VIEWER, "POST", body(FOLDER, PARENT, &long, 3)),
            Some(&frame),
            Some(&client),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        let added = &mock.bodies()[0];
        assert_eq!(
            field(added, "Name"),
            "Q".repeat(63),
            "1245-1246's cut, and not the viewer's 64 characters"
        );
    }

    // -----------------------------------------------------------------------
    // Q948 review FIX 1: the recorded category capability, replayed
    // -----------------------------------------------------------------------

    /// The fixture's whole `categories` array. Read from the file and not with
    /// `include_str!`, because [`crate::inventory_ops_drive`]'s test module already
    /// carries this document as a literal and a second copy of a half-megabyte
    /// fixture inside one test binary buys nothing. The file's own digest is
    /// witnessed beside it, by `the_fixture_is_the_file_its_sha256sums_name` below,
    /// and not inside here, so that a mismatch blames the sums and not the walk.
    fn categories() -> Vec<serde_json::Value> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/give/cases.json"
        );
        let document: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(path).expect("the give fixture is committed"),
        )
        .expect("the give fixture parses");
        document["categories"]
            .as_array()
            .expect("the fixture carries a categories array")
            .clone()
    }

    /// The fixture is the file its `SHA256SUMS` names, and this is that file's only
    /// reader.
    ///
    /// `cargo xtask give verify` compares the whole document as text against a fresh
    /// run of the pinned oracle, so what the pin does is witnessed twice over and
    /// the file cannot drift from the oracle without a run failing. What no run
    /// witnesses is the file against *this* repository: a regenerate that moved the
    /// document and was committed without its sums would leave every expectation
    /// below walking a file the fixture README's own digest no longer names, and
    /// `verify` would still pass, because it re-runs the pin and not the sums. The
    /// item's brief asks for `SHA256SUMS`, and a sums file nothing reads is a note
    /// beside it rather than a check, so it is read here.
    ///
    /// The comparison is the digest of the bytes on disk and not of the parsed
    /// document, because that is what `sha256sum` writes and what the recipe in
    /// [fixtures/give/README.md](../../../fixtures/give/README.md) reproduces; a
    /// re-serialisation of the same JSON would hash differently and pass nothing.
    #[test]
    fn the_fixture_is_the_file_its_sha256sums_name() {
        use sha2::{Digest, Sha256};

        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/give");
        let sums =
            std::fs::read_to_string(format!("{dir}/SHA256SUMS")).expect("the sums are committed");
        let (expected, named) = sums.trim().split_once("  ").unwrap_or_else(|| {
            panic!(
                "SHA256SUMS is one `<digest>  <name>` line, the form `sha256sum` writes; \
                 it holds {sums:?}"
            )
        });
        assert_eq!(
            named, "cases.json",
            "SHA256SUMS names {named}, which is not the file Q948's five replays read"
        );
        let bytes =
            std::fs::read(format!("{dir}/cases.json")).expect("the give fixture is committed");
        let mut digest = Sha256::new();
        digest.update(&bytes);
        let observed: String = digest
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            observed, expected,
            "fixtures/give/cases.json moved under its SHA256SUMS: the sums name {expected} \
             and the bytes hash to {observed}. Regenerate with \
             `(cd fixtures/give && sha256sum cases.json > SHA256SUMS)` only after the run \
             that wrote the file has been read"
        );
    }

    /// One case's name, which is what every assertion in the walk below blames.
    fn case_name(case: &serde_json::Value) -> String {
        case["input"]["name"]
            .as_str()
            .expect("the case names itself")
            .to_owned()
    }

    fn fixture_uuid(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap_or_else(|error| panic!("the fixture's uuid {text}: {error}"))
    }

    /// One piece of text a recorded category case or expectation carries.
    fn fixture_text(json: &serde_json::Value, key: &str, what: &str) -> String {
        json[key]
            .as_str()
            .unwrap_or_else(|| panic!("{what}: the recorded {key} is text"))
            .to_owned()
    }

    /// One number a recorded category case or expectation carries.
    fn fixture_number(json: &serde_json::Value, key: &str, what: &str) -> i64 {
        json[key]
            .as_i64()
            .unwrap_or_else(|| panic!("{what}: the recorded {key} is a number"))
    }

    /// One boolean a recorded category case carries.
    fn fixture_flag(json: &serde_json::Value, key: &str, what: &str) -> bool {
        json[key]
            .as_bool()
            .unwrap_or_else(|| panic!("{what}: the recorded {key} is a flag"))
    }

    /// A recorded status as the status Ferroan answers with.
    fn status_of(code: i64, what: &str) -> StatusCode {
        let port = u16::try_from(code)
            .unwrap_or_else(|error| panic!("{what}: the recorded status {code}: {error}"));
        StatusCode::from_u16(port).unwrap_or_else(|error| {
            panic!("{what}: the recorded status {code} is not a status: {error}")
        })
    }

    /// One header line of a recorded head, by name, with the one space the listener's
    /// writer puts after the colon taken off. The head is recorded as the listener
    /// wrote it — `Name: value`, in the head's own order, neither sorted nor
    /// re-rendered — so the name is taken up to the first colon and the rest of the
    /// line is the value.
    fn head_field(expected: &serde_json::Value, name: &str, what: &str) -> String {
        let lines = expected["headers"]
            .as_array()
            .unwrap_or_else(|| panic!("{what}: the case carries a head"));
        lines
            .iter()
            .filter_map(|line| line.as_str())
            .find_map(|line| {
                let (key, value) = line.split_once(':')?;
                (key == name).then(|| value.strip_prefix(' ').unwrap_or(value).to_owned())
            })
            .unwrap_or_else(|| panic!("{what}: the recorded head carries no {name}"))
    }

    /// One recorded service call, spelled the way the oracle's rig spelled it:
    /// `addFolder` for 1253's add and `getFolder:<id>` for 1257's read. Those are
    /// the two terms `expected.calls` holds, and they are read back out of
    /// [`MockCategory`]'s recorded bodies, whose `METHOD` and `ID` terms are the
    /// wire's own.
    fn call_of(body: &str) -> String {
        match field(body, "METHOD").as_str() {
            "ADDFOLDER" => "addFolder".to_owned(),
            "GETFOLDER" => format!("getFolder:{}", field(body, "ID")),
            other => format!("?{other}"),
        }
    }

    /// One term of a recorded folder row as the query string spells it: the text
    /// terms verbatim and the two numbers in their decimal spelling.
    fn row_field(row: &serde_json::Value, key: &str, what: &str) -> String {
        match &row[key] {
            serde_json::Value::String(value) => value.clone(),
            other => other
                .as_i64()
                .unwrap_or_else(|| panic!("{what}: the recorded {key} is a number or text"))
                .to_string(),
        }
    }

    /// Q948 review FIX 1: all seventeen recorded `CreateInventoryCategory` cases
    /// replayed through [`create_category`], each over the bytes the pin's listener
    /// received and compared against the bytes it sent back — the status, the
    /// content type, the body and the body's length in bytes — and against the
    /// service calls the pin made and the row it handed to `AddFolder`.
    ///
    /// [`fixtures/give/README.md`]'s line 57 left the whole capability open on the
    /// ground that hosting the bunch needs a `Caps`, a config-options object and a
    /// scene graph, and the oracle now hosts all three over a real `BaseHttpServer`
    /// on a probed port. This is the other half, and what it adds to the sixteen unit
    /// tests above is the recording's own numbers. Those tests build their bodies
    /// from [`body_str`], seed their read-back from [`found_row`] and take their
    /// expected statuses off the handler's source. This test takes every figure from
    /// the fixture and asserts none of them off the source, so a road Ferroan answers
    /// differently from the handler, a body the `LLSDxmlEncode2` family spells
    /// differently from [`to_xml_builder`], and a case whose recorded status is not
    /// the status its own name claims are each things only the wire can say. One of
    /// them is.
    ///
    /// **Sixteen compare on all four. One does not**, and the walk says so where it
    /// happens rather than excepting it in a list. `a-category-with-no-inventory-
    /// service` records a **500** and not the 501 of 1197-1201, because
    /// `m_Scene.InventoryService` does not answer null and throws (`Scene.cs` 636-652,
    /// and `m_InventoryService` is assigned nowhere else on a `Scene` in the tree but
    /// inside that getter), the read sits before the handler's first `try` (1213), and
    /// the throw lands in `SimpleStreamHandler.Handle`'s own filterless `catch` at 98 —
    /// the `try` at 91 wraps 93-96 and 94 is the call, because `BunchOfCaps.cs` 294
    /// hands the method to the constructor at `SimpleStreamHandler.cs` 48 that sets
    /// `m_processRequest`. That catch sets a 500, logs nothing and lets 103 run, so
    /// `Handle` returns normally into `BaseHttpServer.cs` 711 with `RawBuffer` still
    /// null at 716's read — a zero-length 500 — and the listener's
    /// `catch (Exception e)` at 870, the one that would have logged at 872, is never
    /// reached. So 1197-1201 is unreachable through a `Scene`, and the head cannot tell
    /// the two catches apart: which one answered is read off `SimpleStreamHandler.cs`
    /// and not measured. Ferroan answers 501 because its inventory client is an `Option`
    /// and `None` is a state a region can really be in, so the case is replayed like the
    /// rest, the pin's 500 is asserted as the recording's own account of 1197, and
    /// Ferroan's 501 is asserted beside it. The divergence is reported and not fixed on
    /// either side, and is filed as TB484.
    ///
    /// The two 1203 cases collapse to one state here, and that is Ferroan's and not a
    /// shortcut: `frame.presence` holds no departed presence, so 1204's `sp == null`
    /// and `sp.IsDeleted` are one `None`, as `frame.rs` 21904-21906 records for the
    /// same shape. Both therefore replay on the frame [`frame_with_viewer`] builds —
    /// which holds a presence for [`VIEWER`] and none for the agent the recording
    /// named — and both answer the 503 the pin recorded for each of them. The
    /// `Retry-After: 60` the pin writes at 1207 is in both recorded heads and in
    /// neither answer, because [`CapAnswer`] carries no header field; Q951 owns that
    /// on the product side and this test records the header as a fact and compares
    /// the content type, which [`status`] does carry.
    ///
    /// **Four of the head's six lines and three more recorded figures are facts
    /// about the pin's listener and not about the answer**, and each is excepted
    /// here by name, because [`CapAnswer`] carries `status`, `content_type`,
    /// `body` and `content_range` and nothing else — no version phrase, no reason
    /// phrase and no head list. `version` (`HTTP/1.1`) and `reason`
    /// (`OK`, `BadRequest`, …) are the status line's other two terms, with nothing
    /// in the answer to compare them against; `expected.threw`, named further
    /// down, is the third. Of the six lines, `Date: «date»` is the listener's own
    /// clock (`OSHttpServer/HttpResponse.cs` 254) folded to the fixture's existing
    /// token, `Connection: close` and `Server: OSWebServer` are the status
    /// switch's (268-289) and the server's, and `Retry-After: 60` is 1207's, above.
    /// The other two **are** compared: `Content-Type` by name, and `Content-Length`
    /// read out of the head below beside `bodyLength` and not instead of it.
    /// `path` is the `«path»` token, and the two flags that say what it stands for
    /// are asserted per case: Ferroan routes this cap by `exchange.name` and never
    /// reads `exchange.path`, so a drawn path is a fact only the recording holds.
    ///
    /// One mock and one client serve all seventeen, the way
    /// `every_recorded_folder_op_leaves_the_creator_unanswered` serves one worker
    /// fourteen folder ops, so the walk opens one listener and one task and not
    /// seventeen. Every knob is reset for every case and the recorded bodies cleared,
    /// because a knob left over from one case would answer the next. `add_status` and
    /// `read_status` are `Option`s and not queues for that reason: a queue repeats
    /// its last entry once it runs out, which would leave every later add throwing.
    ///
    /// `NAME_METRICS` is held for the whole walk because one case — the 80-unit name
    /// — fires the folder-name bound, and
    /// `a_cut_folder_name_reports_the_name_and_an_exact_one_reports_nothing` reads
    /// that counter as a delta under the same guard. `expected.threw` is not
    /// compared: it is a fact about the C# rig and not about the answer, and all
    /// seventeen carry `false`.
    #[tokio::test]
    async fn every_recorded_category_case_replays() {
        let _guard = NAME_METRICS.lock().await;
        let cases = categories();
        assert_eq!(
            cases.len(),
            17,
            "the fixture carries seventeen category cases, and a case added to the \
             fixture is a case this walk has to account for"
        );
        let mock = MockCategory::new();
        let inventory = category_service(mock.clone()).await;
        let mut apart = 0usize;

        for case in &cases {
            let what = case_name(case);
            let input = &case["input"];
            let expected = &case["expected"];
            let agent = fixture_uuid(&fixture_text(input, "agent", &what));
            let method = fixture_text(input, "method", &what);
            let no_service = fixture_flag(input, "noInventoryService", &what);
            // 1203-1208: the agent the frame holds no presence for.
            let absent =
                !fixture_flag(input, "present", &what) || fixture_flag(input, "deleted", &what);

            // The cap path's two flags, asserted before the walk asks anything of
            // them. `GetNewCapPath()` (166-169) is `"/" + UUID.Random()` and the
            // path is read back out of the registry the constructor filled and not
            // typed, so a registration that took the literal road would carry the
            // path as text and leave the `«path»` token standing for nothing. The
            // draw is witnessed by the recording's own two figures and not by a
            // value on this side, because `create_category` routes on
            // `exchange.name` and never reads `exchange.path`.
            assert!(
                fixture_flag(expected, "pathIsDrawn", &what),
                "{what}: the bunch registered the cap under a drawn path"
            );
            assert_eq!(
                fixture_number(expected, "pathVersion", &what),
                4,
                "{what}: the draw is a version 4, as 166-169's UUID.Random() is"
            );

            let (frame, _feed) = if absent {
                frame_with_viewer().await
            } else {
                frame_seated(agent).await
            };

            mock.clear();
            *mock.answer.lock().unwrap() = !fixture_flag(input, "writeRefused", &what);
            *mock.add_status.lock().unwrap() =
                fixture_flag(input, "writeThrows", &what).then_some(503);
            let read_throws = fixture_flag(input, "readThrows", &what);
            *mock.read_status.lock().unwrap() = read_throws.then_some(503);
            let row_missing = fixture_flag(input, "rowMissing", &what);
            *mock.found.lock().unwrap() = if row_missing || read_throws {
                None
            } else {
                Some(found_row(
                    fixture_uuid(&fixture_text(input, "folderId", &what)),
                    fixture_uuid(&fixture_text(input, "readParentId", &what)),
                    &fixture_text(input, "readName", &what),
                    fixture_number(input, "readType", &what)
                        .try_into()
                        .unwrap_or_else(|error| {
                            panic!("{what}: the recorded read-back type: {error}")
                        }),
                    agent,
                ))
            };

            let answer = create_category(
                &post(
                    agent,
                    &method,
                    fixture_text(expected, "posted", &what).into_bytes(),
                ),
                Some(&frame),
                if no_service { None } else { Some(&inventory) },
            )
            .await;
            assert!(answer.handled, "{what}: the cap handled the request");

            // The status. Sixteen compare against the wire; the seventeenth is the
            // case the pin's own throw takes, and its two figures are asserted beside
            // each other so the divergence is witnessed here and not only described.
            let recorded = fixture_number(expected, "status", &what);
            let want = if no_service {
                apart += 1;
                assert_eq!(
                    recorded, 500,
                    "{what}: 1197-1201's 501 is unreachable through a `Scene`, because \
                     `Scene.InventoryService` throws and `SimpleStreamHandler.Handle`'s \
                     filterless catch at 98 answers what the throw left behind"
                );
                StatusCode::NOT_IMPLEMENTED
            } else {
                status_of(recorded, &what)
            };
            assert_eq!(
                answer.status, want,
                "{what}: the status the pin put on the wire"
            );

            // The content type, read out of the recorded head and not restated: the
            // pin writes its own default on every road (`OSHttpServer/HttpResponse.cs`
            // 10, 262) and [`status`] writes [`DEFAULT_MIME`] on every road, so the
            // two agree on all seventeen and the comparison is of the wire against
            // the answer and not of a constant against a constant. The socket and not
            // an `HttpClient` is what makes it real: an `HttpClient` renders the
            // default as `text/html; charset=UTF-8`, with a space the listener does
            // not write.
            assert_eq!(
                answer.content_type,
                head_field(expected, "Content-Type", &what),
                "{what}: the content type"
            );

            // The body, and the length the head named. `String::from_utf8` and not
            // the lossy read, so a body Ferroan wrote in an encoding the pin did not
            // fails here and not in a comparison of two lossy decodings of it.
            let want_body = fixture_text(expected, "body", &what);
            let got_body = String::from_utf8(answer.body.clone())
                .unwrap_or_else(|error| panic!("{what}: the answer's body is not UTF-8: {error}"));
            assert_eq!(got_body, want_body, "{what}: the body 1261-1270 built");
            assert_eq!(
                answer.body.len(),
                usize::try_from(fixture_number(expected, "bodyLength", &what))
                    .unwrap_or_else(|error| panic!("{what}: the recorded body length: {error}")),
                "{what}: the body's length in bytes, which is what the head named"
            );
            // The head's own line, read out of the head and not out of the
            // fixture's restatement of it. The two agreeing is what the reply says,
            // and a body the answer wrote in a length the head did not name fails
            // here and not in `bodyLength` alone.
            let head_length: usize = head_field(expected, "Content-Length", &what)
                .parse()
                .unwrap_or_else(|error| panic!("{what}: the head's Content-Length: {error}"));
            assert_eq!(
                answer.body.len(),
                head_length,
                "{what}: the length the head named, which is what the reply carried"
            );

            // The calls, in the order the handler made them. Without them a case that
            // stopped at the door would agree with the empty body below and still
            // pass, which is the whole of what separates the 404 from the 400.
            let bodies = mock.bodies();
            let served: Vec<String> = bodies.iter().map(|body| call_of(body)).collect();
            let want_calls: Vec<String> = expected["calls"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}: the case carries its calls"))
                .iter()
                .map(|call| {
                    call.as_str()
                        .unwrap_or_else(|| panic!("{what}: the recorded call is text"))
                        .to_owned()
                })
                .collect();
            assert_eq!(
                served, want_calls,
                "{what}: the service calls, in the order the handler made them"
            );

            // The row 1252 handed to `AddFolder`, field for field, against the
            // recording's `folders`. The six terms are the six the connector's
            // `AddFolder` (344-358) puts on the wire, and `Type` is the pin's
            // `(short)folderType` and not the viewer's integer: the type-zero case
            // records 0 and the cut case records the 63 units 1245-1246 left.
            let want_rows = expected["folders"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}: the case carries its rows"));
            let added: Vec<&String> = bodies
                .iter()
                .filter(|body| field(body, "METHOD") == "ADDFOLDER")
                .collect();
            assert_eq!(
                added.len(),
                want_rows.len(),
                "{what}: one add per recorded row, and the rows are {want_rows:?}"
            );
            for (got, want) in added.into_iter().zip(want_rows) {
                for (term, key) in [
                    ("ID", "id"),
                    ("Name", "name"),
                    ("Owner", "owner"),
                    ("Type", "type"),
                    ("ParentID", "parent"),
                    ("Version", "version"),
                ] {
                    // Decoded, because the term on the wire is form-encoded and the
                    // recording holds what the row held: `AddFolder` (344-358) puts
                    // the name through the same encoder Ferroan's does, so the pin's
                    // wire carried `A+New+Category` and its `folders` row carries
                    // `A New Category`. The four UUID terms and the two numbers carry
                    // nothing to decode, and decoding them is a no-op rather than a
                    // special case.
                    assert_eq!(
                        url_decode(&field(got, term)),
                        row_field(want, key, &what),
                        "{what}: the row 1252 handed the service, {term}"
                    );
                }
            }
        }

        assert_eq!(
            apart, 1,
            "one case of the seventeen is the one the pin answers with its listener's \
             500 and Ferroan with 1197's 501, and it is not a case that moved"
        );
    }
}
