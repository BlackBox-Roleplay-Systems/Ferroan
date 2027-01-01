// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The asset-upload recording replayed (Q931, P5.121).
//!
//! `fixtures/xfer-upload/asset-upload.json` is recorded from the pinned
//! `AssetTransactionModule`, `AgentAssetTransactions` and `AssetXferUploader`
//! on the pin's own client stack by `tools/xfer-upload-oracle`, in the same
//! process and after the terrain half in `observations.json`. This test puts
//! the same inputs through `ferroan_scene::asset_xfer` and compares what the
//! recording holds, per step:
//!
//! * the branch the pin took — `stored`, `asked`, `taken`, `completed`, `held`
//!   or `updated` — so a port that confirmed a piece it should have appended,
//!   or completed a transfer it should have held, fails here rather than in a
//!   byte count;
//! * every datagram the pin put on the wire that Ferroan also frames, field by
//!   field and then whole as hex: the `RequestXfer` ask, the `ConfirmXfer` per
//!   piece and the `AssetUploadComplete` at the end, so a byte anywhere that
//!   moved fails the case;
//! * the `UpdateCreateInventoryItem` at 267, which Ferroan does not yet frame
//!   with a transaction id — Q931's part 2 — by decoding the pin's own bytes
//!   and comparing every field against the item and the ids the port holds. The
//!   gap is measured rather than asserted, and the day the builder gains the id
//!   this is the test that says what the packet has to carry;
//! * the uploader's whole state after every step and the item row beside it, so
//!   a port that sent the same packets but repointed the item a step late
//!   fails;
//! * the derived asset id, which `UUID.Combine` produced at
//!   `LLClientView.cs` 10340 and which all eight cases repeat in the ask, the
//!   completion and the repoint;
//! * the xfer ids across both documents, which one counter handed out.
//!
//! Two figures are **not** reproduced and are named where they occur.
//! `stored_asset` is null in every step because every case asks for
//! `storeLocal`, so `LocalAssetServicesConnector.Store` (312-325) returns the
//! id at 317-319 without persisting; nothing here witnesses an asset coming
//! back out. And `old_data_bytes` is 0 throughout, so `SetOldData` (655-658)
//! and the old-texture exemption at 596 are not exercised by this recording.
//!
//! The probe's `validate_assets_returned` **is** reproduced, and it is the
//! recording's most interesting figure: 2147483647 in all three wearable cases,
//! the one whose texture the agent does not hold included. That is not a
//! wearable passing. It is the pin's per-line catch at 630-633 swallowing
//! `TestXInventoryDataPlugin.GetAssetPermissions`' `NotImplementedException`
//! (190), and [`PermissionsUnavailable`] is the face the throw arrives as — a
//! lookup that answers 0 is a refusal and one that throws is a skipped line, and
//! the two are told apart nowhere else.
//!
//! The caller's place is modelled here, not in the module: the pin's region
//! holds one `AssetTransactionModule` per scene and one collection per agent
//! (`AgentAssetTransactions` 42-207), and the worker that stores, repoints and
//! replies is `ferroan-region`'s. This test holds the four things the port's
//! API asks for — the collections, the region's xfer counter, the item row and
//! a clock — and nothing else, so the recording drives the port and not a model
//! of it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_protocol::msgs::asset_upload_complete::AssetBlock;
use ferroan_protocol::msgs::{
    AssetUploadComplete, ConfirmXferPacket, RequestXfer, UpdateCreateInventoryItem,
};
use ferroan_protocol::packet::{self, PacketFlags, build_raw};
use ferroan_protocol::{Msg, MsgId, Writer};
use ferroan_scene::asset_xfer::{
    self, AgentUploads, AssetXferUploader, DEFAULT_IDS, Held, HeldItem, PacketReply,
    PermissionsUnavailable, UploadState, UploadedAsset, Uploaders,
};
use ferroan_scene::omv_uuid_parsed;
use ferroan_scene::xfer_upload::XferIdSource;
use serde_json::Value;
use uuid::Uuid;

const FIXTURE: &str = include_str!("../../../fixtures/xfer-upload/asset-upload.json");
const TERRAIN_FIXTURE: &str = include_str!("../../../fixtures/xfer-upload/observations.json");

/// The pin the recording was taken at (docs/REFERENCES.md, D157).
const REVISION: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The number of cases the asset half holds. A truncated document fails here
/// instead of replaying nothing.
const CASE_COUNT: usize = 8;

/// The throttle category all of the pin's asset senders pass
/// (`LLClientView.cs` 6044, 6056, 6065 and
/// `SendBulkUpdateInventoryItem` 2855-2860): `ThrottleOutPacketType.Asset`,
/// which is 6 (`Source/OpenSim.Framework/ThrottleOutPacketType.cs` 30-48). The
/// outbox slot the packet lands in is that same index.
const CATEGORY_ASSET: i64 = 6;

/// `ValidateAssets` 548's starting figure, and the one the recording's probe
/// reads back as `validate_assets_returned` on the side that passes.
const FULL_PERMISSIONS: u32 = 0x7fff_ffff;

/// The clock every step runs at. The recording holds no per-step time and a
/// constant is what keeps [`asset_xfer::IDLE_MS`] from retiring an upload mid
/// case.
const NOW_MS: i64 = 1_767_225_600_000;

#[test]
fn the_asset_upload_replays_branch_for_branch_datagram_for_datagram_and_state_for_state() {
    let document: Value = serde_json::from_str(FIXTURE).expect("the fixture parses");
    assert_eq!(
        document["tool"].as_str(),
        Some("tools/xfer-upload-oracle"),
        "the recording is the upload oracle's"
    );
    assert_eq!(document["revision"].as_str(), Some(REVISION));
    let cases = document["cases"].as_array().expect("the cases");
    assert_eq!(cases.len(), CASE_COUNT, "every case replayed");

    // The id the viewer's `AssetUploadRequest` carries and the secure session
    // it is combined with. Both are the recording's own figures.
    let transaction = uuid(&document["transaction"]);
    let session = uuid(&document["secure_session"]);
    // `LLClientView.cs` 10340's `UUID.Combine(request.AssetBlock.TransactionID,
    // c.SecureSessionId)`. The document's `derived_asset_id` is the running
    // pin's answer rather than a transcription, and it is repeated as every
    // ask's `vfile_id`, every completion's `uuid` and every repointed item's
    // asset id, so one figure witnesses the byte rule across all three.
    assert_eq!(
        asset_xfer::combined_asset_id(transaction, session),
        uuid(&document["derived_asset_id"]),
        "the derived asset id is Combine(transaction, secure session)"
    );

    // The ten library defaults against the pin's own `defaultIDs` (40-54),
    // which is the set the probe's `default_textures_contain` tests against.
    let defaults = document["scene"]["default_textures"]
        .as_array()
        .expect("the scene's default textures");
    assert_eq!(
        defaults.len(),
        DEFAULT_IDS.len(),
        "ten defaults on both sides"
    );
    for (record, mine) in defaults.iter().zip(DEFAULT_IDS.iter()) {
        assert_eq!(uuid(record), *mine, "the grid's default textures");
    }

    // The asset types the recording names, against the two `ValidateAssets`
    // 552-571 branches on. `AssetType.Animation` at 20 is a different figure
    // from `CustomAssetType.AnimationSet`'s 0x60 that the port names and does
    // not branch on.
    let types = &document["scene"]["asset_types"];
    assert_eq!(
        types["Clothing"].as_i64(),
        Some(i64::from(asset_xfer::asset_types::CLOTHING)),
        "AssetType.Clothing"
    );
    assert_eq!(
        types["Bodypart"].as_i64(),
        Some(i64::from(asset_xfer::asset_types::BODYPART)),
        "AssetType.Bodypart"
    );

    // One counter, both routes. See `terrain_ask_count`.
    let asks = terrain_ask_count();
    let mut ids = XferIdSource::default();
    for _ in 0..asks {
        ids.next_xfer_id();
    }
    let first_ask = cases
        .iter()
        .flat_map(|case| case["steps"].as_array().expect("the steps"))
        .find(|step| step["op"].as_str() == Some("request"))
        .and_then(|step| step["sent"].as_array().and_then(|sent| sent.first()))
        .and_then(|sent| sent["fields"]["xfer_id"].as_u64())
        .expect("the first ask carries an xfer id");
    assert_eq!(
        first_ask,
        XferIdSource::default().next_xfer_id() + asks,
        "the asset half starts where the {asks} terrain asks stopped"
    );

    let mut place = Place::new(&document, ids);
    for case in cases {
        let name = case["name"].as_str().expect("a case name");
        let steps = case["steps"]
            .as_array()
            .unwrap_or_else(|| panic!("{name}: the case carries no steps"));
        assert!(!steps.is_empty(), "{name}: the case carries no steps");
        place.reset();
        replay(name, steps, &mut place);
    }
}

/// The number of spellings the recording's `uuid_spellings` block holds. A
/// truncated document fails here instead of comparing none.
const SPELLING_COUNT: usize = 21;

/// The uuid field `AssetXferUploader.cs` 592 and 683 both read with
/// `new UUID(parts[1])`, recorded rather than transcribed: `uuid_spellings` is
/// [`SPELLING_COUNT`] spellings run through that constructor against the pinned
/// OpenMetaverse assembly by `tools/xfer-upload-oracle`, and this compares
/// [`omv_uuid_parsed`]'s acceptance and its parsed value against the recording
/// spelling for spelling. The expectation is the recording's and not the port's.
///
/// The claim is narrow and is the whole of it: **Ferroan's read agrees with the
/// pin's constructor on every spelling except the three where the pin's own
/// constructor and its `UUID.TryParse` disagree.** Those three are taken from the
/// recording too, as the rows whose `ctor` says `took` and whose `try_parse` says
/// `false`, so nothing here is written down twice and a re-run of the oracle that
/// moved one of them reddens this test rather than passing quietly. The three are
/// a trailing tab and the two over-length fields the constructor truncates to its
/// first 36 or 32 characters; [`asset_xfer::MAX_OLD_TEXTURES`]'s module records
/// why the divergence stands, and `a_uuid_field_is_read_by_both_texts_the_same_way`
/// in `src/asset_xfer.rs` runs the same spellings through the two functions that
/// consume the field.
///
/// Each spelling also goes through `extract_textures_from_old_data`, the function
/// that consumes the field on the old-texture route, so the measurement is wired
/// to a read and not only to the port: a parser swapped underneath that read
/// fails here as well as in the module. A spelling carrying whitespace is left to
/// the module's own test, because 683's field arrives from `split_whitespace` and
/// what reaches the parser is then not the recorded text.
#[test]
fn the_uuid_spellings_are_read_as_the_pins_constructor_reads_them() {
    let document: Value = serde_json::from_str(FIXTURE).expect("the fixture parses");
    let spellings = &document["uuid_spellings"];
    assert_eq!(
        spellings["assembly"].as_str(),
        Some("OpenMetaverse.Types, Version=1.2.0.0, Culture=neutral, PublicKeyToken=null"),
        "the measurement is of the assembly the pin links and not of a reading of it"
    );
    let cases = spellings["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("the spellings"));
    assert_eq!(cases.len(), SPELLING_COUNT, "every spelling compared");

    let mut diverged = Vec::new();
    let mut wired = 0usize;
    for case in cases {
        let text = case["text"]
            .as_str()
            .unwrap_or_else(|| panic!("a spelling: {case}"));
        let ctor = case["ctor"]
            .as_str()
            .unwrap_or_else(|| panic!("{text:?}: the constructor's answer"));
        let took = match ctor {
            "took" => true,
            other => {
                assert!(
                    other.starts_with("threw "),
                    "{text:?}: {other} is neither an answer nor a throw"
                );
                false
            }
        };

        match omv_uuid_parsed(text) {
            Some(value) => {
                assert!(
                    took,
                    "{text:?}: Ferroan reads a field the pin's constructor throws on"
                );
                assert_eq!(
                    value,
                    uuid_text(
                        case["value"].as_str().unwrap_or_else(|| panic!(
                            "{text:?}: the value the constructor produced"
                        ))
                    ),
                    "{text:?}: the id the pin's constructor produced"
                );
                assert_eq!(
                    value == Uuid::nil(),
                    bool_field(case, "is_zero"),
                    "{text:?}: whether the id is zero"
                );
            }
            // Refused, as the constructor refuses it, or one of the three the
            // recorded divergence accounts for.
            None => {
                if took {
                    diverged.push(text.to_owned());
                }
            }
        }

        // The same field through the function that reads it on the old-texture
        // route, so the measurement is wired to a read and not only to the port.
        // A spelling carrying whitespace is left out: 683's field arrives from
        // `split_whitespace`, so what reaches the parser is not the recorded text
        // and the two would be compared on different inputs.
        if !text.contains(char::is_whitespace) {
            wired += 1;
            let old = format!("textures 1\n0 {text}\n");
            let pairs = asset_xfer::extract_textures_from_old_data(Some(old.as_bytes())).pairs;
            match omv_uuid_parsed(text) {
                Some(value) => assert_eq!(
                    pairs,
                    vec![(0, value)],
                    "{text:?}: the old-texture read the recording measures"
                ),
                None => assert!(
                    pairs.is_empty(),
                    "{text:?}: the old-texture read took a field the recording refuses"
                ),
            }
        }
    }
    assert!(
        wired > SPELLING_COUNT / 2,
        "the real path was compared on {wired} of the {SPELLING_COUNT} spellings, \
         so the block moved to ones carrying whitespace"
    );

    let ctor_took_try_parse_refused: Vec<&str> = cases
        .iter()
        .filter(|case| {
            case["ctor"].as_str() == Some("took") && case["try_parse"].as_bool() == Some(false)
        })
        .filter_map(|case| case["text"].as_str())
        .collect();
    assert_eq!(
        diverged.len(),
        3,
        "the divergence is three spellings, not all of them"
    );
    assert_eq!(
        diverged, ctor_took_try_parse_refused,
        "Ferroan follows `UUID.TryParse`'s strictness, so it diverges from the \
         constructor exactly where the pin's own two parsers diverge"
    );
    assert!(
        diverged.iter().any(|text| text.len() > 36),
        "the over-length fields the constructor truncates are among them: {diverged:?}"
    );
}

/// How many ids the terrain half took from the region's counter.
///
/// Both documents were recorded in one oracle process, terrain first
/// (`tools/xfer-upload-oracle/Program.cs`, `Main`), against the one
/// `Util.GetNextXferID` counter both uploaders draw from: `Util.cs` 159 seeds
/// it at 5000 and 691-700 hands out the value before the increment. The asset
/// half therefore starts where the terrain half stopped. The figure is counted
/// from that document rather than written down, so a case either half gains
/// moves the other's starting point with it and the assertion above fails
/// rather than drifting.
fn terrain_ask_count() -> u64 {
    let terrain: Value =
        serde_json::from_str(TERRAIN_FIXTURE).expect("the terrain recording parses");
    let cases = terrain["cases"].as_array().expect("the terrain cases");
    let mut asks = 0u64;
    for case in cases {
        for step in case["steps"].as_array().expect("the terrain steps") {
            if step["op"].as_str() == Some("ask") {
                asks += 1;
            }
        }
    }
    assert!(asks > 0, "the terrain recording holds asks to count");
    asks
}

/// The caller's place: one agent's collections, the region's counter, the item
/// row and a clock.
struct Place {
    ids: XferIdSource,
    uploads: AgentUploads,
    agent: Uuid,
    transaction: Uuid,
    item: Uuid,
    folder: Uuid,
    derived: Uuid,
    row: Option<Row>,
}

impl Place {
    fn new(document: &Value, ids: XferIdSource) -> Self {
        let transaction = uuid(&document["transaction"]);
        let session = uuid(&document["secure_session"]);
        Self {
            ids,
            uploads: AgentUploads::default(),
            agent: uuid(&document["agent"]),
            transaction,
            item: uuid(&document["item"]),
            folder: uuid(&document["folder"]),
            derived: asset_xfer::combined_asset_id(transaction, session),
            row: None,
        }
    }

    /// A fresh case: the collections are per agent and per transaction, so the
    /// counter carries over and nothing else does.
    fn reset(&mut self) {
        self.uploads = AgentUploads::default();
        self.row = None;
    }

    /// The agent's uploader for this transaction, when there is one.
    ///
    /// Two keys, as the pin's two: [`AgentUploads`] is the module's
    /// `AgentTransactions` dictionary (`AssetTransactionModule.cs` 108-123) and
    /// `Uploaders` is one client's `AgentAssetTransactions` (42-207).
    fn uploaders(&self) -> Option<&AssetXferUploader> {
        self.uploads
            .get(self.agent)
            .and_then(|collection| collection.get(self.transaction))
    }

    fn uploader(&self) -> &AssetXferUploader {
        self.uploaders()
            .expect("the agent has an upload for this transaction")
    }

    /// The agent's collection, created when it is not there yet, as
    /// `GetUserTransactions` (108-123) does. The two routes that scan or retire
    /// an uploader — `HandleXfer` (92-134) and `RemoveXferUploader` (136-152) —
    /// run on this collection and not on the dictionary, so every site below
    /// reaches it through here.
    fn collection(&mut self) -> &mut Uploaders {
        self.uploads.user_transactions(self.agent)
    }
}

/// The inventory service's row for the wearable, which the transaction repoints
/// and the packet then names.
#[derive(Clone)]
struct Row {
    id: Uuid,
    asset_id: Uuid,
    asset_type: i8,
    inv_type: i8,
    name: String,
    description: String,
    owner: Uuid,
    creator: Uuid,
    folder: Uuid,
    creation_date: i32,
    base_permissions: u32,
    current_permissions: u32,
    next_permissions: u32,
    everyone_permissions: u32,
    flags: u32,
}

fn row_from(item: &Value, id: Uuid) -> Row {
    Row {
        id,
        asset_id: uuid(&item["asset_id"]),
        asset_type: item["asset_type"].as_i64().expect("asset_type") as i8,
        inv_type: item["inv_type"].as_i64().expect("inv_type") as i8,
        name: item["name"].as_str().expect("name").to_owned(),
        description: item["description"]
            .as_str()
            .expect("description")
            .to_owned(),
        owner: uuid(&item["owner"]),
        creator: uuid(&item["creator"]),
        folder: uuid(&item["folder"]),
        creation_date: item["creation_date"].as_i64().expect("creation_date") as i32,
        base_permissions: item["base_permissions"].as_u64().expect("base_permissions") as u32,
        current_permissions: item["current_permissions"]
            .as_u64()
            .expect("current_permissions") as u32,
        next_permissions: item["next_permissions"].as_u64().expect("next_permissions") as u32,
        everyone_permissions: item["everyone_permissions"]
            .as_u64()
            .expect("everyone_permissions") as u32,
        flags: item["flags"].as_u64().expect("flags") as u32,
    }
}

/// One case: the caller's place holding the agent's uploads, each step driving
/// it and comparing what the pin did.
fn replay(name: &str, steps: &[Value], place: &mut Place) {
    for (index, step) in steps.iter().enumerate() {
        let op = step["op"].as_str().unwrap_or("?");
        let where_ = format!("{name} step {index} ({op})");
        match op {
            "store" => store_step(step, place, &where_),
            "request" => request_step(step, place, &where_),
            "packet" => packet_step(step, place, &where_),
            "update" => update_step(step, place, &where_),
            "probe" => probe_step(step, place, &where_),
            other => panic!("{where_}: unknown op {other}"),
        }
        // The probe reads the uploader and changes nothing, so the recording
        // carries no state beside it.
        if let Some(state) = step.get("state").filter(|state| !state.is_null()) {
            compare_state(state, place, &where_);
        }
    }
}

/// The inventory service already holds the wearable, under the asset the edit
/// is going to replace. Nothing goes on the wire and no upload exists yet.
fn store_step(step: &Value, place: &mut Place, where_: &str) {
    assert_eq!(
        step["reply"].as_str(),
        Some("stored"),
        "{where_}: the branch"
    );
    assert!(
        step["sent"].as_array().expect("sent").is_empty(),
        "{where_}: storing the item sends nothing"
    );
    let id = uuid(&step["item"]["id"]);
    assert_eq!(
        id, place.item,
        "{where_}: the stored item is the document's"
    );
    let row = row_from(&step["state"]["item"], id);
    // The two readings of the item agree: the argument the service was given
    // and the row it holds afterwards.
    assert_eq!(uuid(&step["item"]["asset_id"]), row.asset_id, "{where_}");
    assert_eq!(
        step["item"]["asset_type"].as_i64(),
        Some(i64::from(row.asset_type)),
        "{where_}"
    );
    assert_eq!(
        step["item"]["inv_type"].as_i64(),
        Some(i64::from(row.inv_type)),
        "{where_}"
    );
    assert_eq!(
        step["item"]["name"].as_str(),
        Some(row.name.as_str()),
        "{where_}"
    );
    assert_eq!(
        step["item"]["description"].as_str(),
        Some(row.description.as_str()),
        "{where_}"
    );
    assert_eq!(uuid(&step["item"]["folder"]), row.folder, "{where_}");
    place.row = Some(row);
}

/// `HandleUDPUploadRequest` (233-277) through `StartUpload` (194-235): the
/// ask, or the completion when the whole asset came in the packet.
fn request_step(step: &Value, place: &mut Place, where_: &str) {
    let type_ = step["type"].as_i64().expect("type") as i8;
    let data = unhex(step["data"].as_str().expect("data"));
    let store_local = bool_field(step, "store_local");
    let tempfile = bool_field(step, "tempfile");

    let mut ask = None;
    let mut complete = None;
    let reply;
    {
        let uploads = place.uploads.user_transactions(place.agent);
        let uploader = uploads
            .request_xfer_uploader(place.transaction, NOW_MS)
            .unwrap_or_else(|error| panic!("{where_}: {error:?}"));
        uploader
            .start_upload(
                place.derived,
                type_,
                place.agent,
                &data,
                store_local,
                tempfile,
            )
            .unwrap_or_else(|error| panic!("{where_}: {error:?}"));
        if uploader.has_inline_data() {
            // 227-234: the whole asset fits the packet, so it completes inside
            // the request and no ask goes out. The recording's `xfer_id` stays
            // 0 for the case that does this.
            complete = Some(asset_upload_complete(
                &uploader
                    .send_complete_message()
                    .expect("an inline request under the ceiling completed"),
            ));
            reply = "completed";
        } else {
            ask = Some(uploader.request_start_xfer(&mut place.ids));
            reply = "asked";
        }
    }

    assert_eq!(step["reply"].as_str(), Some(reply), "{where_}: the branch");
    let mut wire: Vec<Wire<'_>> = Vec::new();
    if let Some(message) = &ask {
        wire.push(Wire::Request(message));
    }
    if let Some(message) = &complete {
        wire.push(Wire::Complete(message));
    }
    compare_sent(&step["sent"], &wire, place, where_);
}

/// `HandleXferPacket` (138-179): confirm the piece, and take the whole asset
/// when the viewer's number carried the last-packet bit.
fn packet_step(step: &Value, place: &mut Place, where_: &str) {
    let xfer_id = step["id"].as_u64().expect("id");
    let packet_id = step["number"].as_u64().expect("number") as u32;
    let data = unhex(step["data"].as_str().expect("data"));

    let (confirm, taken) = {
        let uploader = place
            .collection()
            .find_by_xfer_mut(xfer_id)
            .unwrap_or_else(|| panic!("{where_}: no upload owns xfer id {xfer_id}"));
        match uploader.handle_xfer_packet(xfer_id, packet_id, &data, NOW_MS) {
            PacketReply::Confirm { confirm, taken } => (confirm, taken),
            PacketReply::Foreign => {
                panic!("{where_}: the pin confirmed this packet, Ferroan's id gate took nothing")
            }
            PacketReply::Refused { refusal, .. } => {
                panic!("{where_}: Ferroan refused the bytes ({refusal:?}) where the pin confirmed")
            }
        }
    };

    assert_eq!(
        step["reply"].as_str(),
        Some(if taken.is_some() {
            "completed"
        } else {
            "taken"
        }),
        "{where_}: the branch"
    );

    let mut wire: Vec<Wire<'_>> = vec![Wire::Confirm(&confirm)];
    let mut complete = None;
    if let Some(asset) = taken.as_ref() {
        if place
            .uploaders()
            .is_some_and(|uploader| uploader.held_item().is_some())
        {
            // `SendCompleteMessage` 256-272's four-way choice runs before the
            // send at 273, so a held item puts the 267 on the wire first.
            // `update_transaction_while_the_upload_is_still_running` says so: its
            // last step sends the update and then the completion.
            complete_item_update(place, asset.full_id, where_);
            wire.push(Wire::UpdateCreate);
            // 440: the upload is retired once its item is done. With no held
            // item there is nothing to retire it for and the uploader waits for
            // departure, which is what the recording reads in the steps that
            // upload a bare asset.
            let transaction = place.transaction;
            place.collection().remove_xfer_uploader(transaction);
        }
        // 273: the completion goes out whatever the choice above did, so
        // every case that ends a transfer records it after the confirm.
        complete = Some(asset_upload_complete(asset));
    }
    if let Some(message) = &complete {
        wire.push(Wire::Complete(message));
    }
    compare_sent(&step["sent"], &wire, place, where_);
}

/// `RequestUpdateInventoryItem` (189-206) into `RequestUpdateInventoryItem`
/// (341-389), and `CompleteItemUpdate` (417-445) when the transfer is over.
fn update_step(step: &Value, place: &mut Place, where_: &str) {
    let recorded_before = step["upload_state_before"]
        .as_str()
        .expect("upload_state_before");
    assert_eq!(
        state_name(place.uploader().state()),
        recorded_before,
        "{where_}: the state the update read"
    );

    let row = place.row.clone().expect("the item");
    let held = HeldItem {
        id: row.id,
        name: row.name.clone(),
        description: row.description.clone(),
        asset_type: row.asset_type,
        // 368-374 compares the *incoming* item's asset id, which is the one the
        // service still holds; the repoint is what the upload then does to it.
        asset_id: row.asset_id,
    };

    let outcome = {
        let transaction = place.transaction;
        let uploader = place
            .collection()
            .get_mut(transaction)
            .unwrap_or_else(|| panic!("{where_}: no upload for the transaction"));
        uploader.request_update_item(held)
    };

    let mut wire: Vec<Wire<'_>> = Vec::new();
    match outcome {
        Held::StoreWithAssetId(asset_id) => {
            // 367-375: the item is written now, under the id the upload will
            // land on, and held until the transfer ends. Nothing goes on the
            // wire at this step and the reply comes at completion instead.
            place.row.as_mut().expect("the item").asset_id = asset_id;
            assert_eq!(step["reply"].as_str(), Some("held"), "{where_}: the branch");
        }
        Held::Held => {
            // 382-383 with a zero `FullID`: held, and nothing written yet. No
            // case here reaches it, because every case's request named an
            // asset.
            assert_eq!(step["reply"].as_str(), Some("held"), "{where_}: the branch");
        }
        Held::Complete => {
            // 361-364: the transfer is already over, so the caller does the
            // whole of `CompleteItemUpdate` now.
            let full_id = place.uploader().full_id();
            complete_item_update(place, full_id, where_);
            wire.push(Wire::UpdateCreate);
            let transaction = place.transaction;
            place.collection().remove_xfer_uploader(transaction);
            assert_eq!(
                step["reply"].as_str(),
                Some("updated"),
                "{where_}: the branch"
            );
        }
        Held::Poisoned => {
            // Ferroan's own fourth face, and the pin has no path to it: the
            // ceiling refused a datagram of this transaction, so the item is
            // not written under an id whose bytes were never accepted. No case
            // in the recording reaches it — every case's bytes fit under
            // `MAX_UPLOAD_BYTES` — so a step that answered this did something
            // the pin's replay never did.
            panic!(
                "{where_}: Ferroan poisoned the transaction and wrote nothing where the pin \
                 held or completed the item"
            );
        }
    }
    compare_sent(&step["sent"], &wire, place, where_);
}

/// `CompleteItemUpdate` 420-443: the permissions gate, the store, the repoint
/// and the reply. The store is the pin's `LocalAssetServicesConnector.Store`
/// and persists nothing here; the repoint and the reply are what the recording
/// reads.
fn complete_item_update(place: &mut Place, full_id: Uuid, where_: &str) {
    let perms =
        place
            .uploader()
            .validate(Uuid::nil(), place.agent, FULL_PERMISSIONS, &lookup_threw);
    assert_ne!(
        perms, 0,
        "{where_}: 423-430 refused, but the pin sent the viewer its reply"
    );
    place.row.as_mut().expect("the item").asset_id = full_id;
}

/// The probe step: the oracle reflectively invokes the private `ValidateAssets`
/// on the retained uploader and reads three figures back.
fn probe_step(step: &Value, place: &mut Place, where_: &str) {
    let uploader = place.uploader();
    let data = uploader.data().to_vec();
    // 585-593's loose parse, which `ExtractTexturesFromOldData` (660-696)
    // shares line for line: the texture the wearable names, if it names one.
    // The expectation is the recording's and not this parse's.
    let asked = asset_xfer::extract_textures_from_old_data(Some(&data))
        .pairs
        .first()
        .map(|(_, id)| *id);
    let recorded = step["default_textures_contain"]
        .as_bool()
        .expect("default_textures_contain");
    assert_eq!(
        asked.map(|id| DEFAULT_IDS.contains(&id)),
        Some(recorded),
        "{where_}: the texture the wearable names is one of the pin's ten defaults"
    );

    // `wearable_texture_the_agent_does_not_hold` reaches 602 with a texture
    // neither a default nor the old asset's, the lookup throws, 630-633 swallows
    // it and `return 0` at 620 is unreachable, so `retPerms` keeps 548's figure
    // exactly as a default texture does. Both faces answer the same and for
    // different reasons, which is what `default_textures_contain` above tells
    // apart and what this compares.
    let perms = uploader.validate(Uuid::nil(), place.agent, FULL_PERMISSIONS, &lookup_threw);
    assert_eq!(
        Some(perms as i64),
        step["validate_assets_returned"].as_i64(),
        "{where_}: the permissions the probe read back"
    );
    assert_eq!(
        perms == 0,
        step["is_zero"].as_bool().expect("is_zero"),
        "{where_}: whether the probe saw zero"
    );
}

/// The uploader's whole state and the item row, as the recording reads them.
fn compare_state(recorded: &Value, place: &Place, where_: &str) {
    let uploader_record = &recorded["uploader"];
    match place.uploaders() {
        None => assert!(
            uploader_record.is_null(),
            "{where_}: Ferroan holds no upload and the recording reads one"
        ),
        Some(uploader) => {
            assert!(
                !uploader_record.is_null(),
                "{where_}: the recording reads no uploader, Ferroan holds one"
            );
            assert_eq!(
                uploader_record["upload_state"].as_str(),
                Some(state_name(uploader.state())),
                "{where_}: the upload state"
            );
            assert_eq!(
                uploader_record["xfer_id"].as_u64(),
                Some(uploader.xfer_id()),
                "{where_}: the xfer id"
            );
            match uploader_record["asset_id"].as_str() {
                None => assert!(
                    uploader.full_id().is_nil(),
                    "{where_}: the recording reads no asset id and Ferroan's is not nil"
                ),
                Some(text) => assert_eq!(
                    uuid_text(text),
                    uploader.full_id(),
                    "{where_}: the asset id"
                ),
            }
            assert_eq!(
                uploader_record["asset_type"].as_i64(),
                Some(i64::from(uploader.type_())),
                "{where_}: the asset type"
            );
            assert_eq!(
                uploader_record["asset_local"].as_bool(),
                Some(uploader.local()),
                "{where_}: the asset is local"
            );
            assert_eq!(
                uploader_record["asset_bytes"].as_u64(),
                Some(uploader.data().len() as u64),
                "{where_}: the assembled bytes"
            );
            assert_eq!(
                uploader_record["old_data_bytes"].as_u64(),
                Some(uploader.old_data().map_or(0, |bytes| bytes.len()) as u64),
                "{where_}: the old asset's bytes"
            );
            // `m_createItem` and `m_updateTaskItem` (84-85) are Q931's parts 3
            // and 4, and nothing in this recording exercises either: a new
            // wearable under a new name, and an item inside an object.
            assert_eq!(
                uploader_record["create_item"].as_bool(),
                Some(false),
                "{where_}: no create item is held"
            );
            assert_eq!(
                uploader_record["update_task_item"].as_bool(),
                Some(false),
                "{where_}: no task item is held"
            );
            // 382: `m_updateItem` is true exactly while an item is held.
            assert_eq!(
                uploader_record["update_item"].as_bool(),
                Some(uploader.held_item().is_some()),
                "{where_}: an item is held"
            );
        }
    }
    match (&recorded["item"], &place.row) {
        (Value::Null, None) => {}
        (Value::Null, Some(_)) => panic!("{where_}: the recording holds no item and Ferroan does"),
        (recorded_item, Some(row)) => compare_item(recorded_item, row, where_),
        (_, None) => panic!("{where_}: the recording holds an item and Ferroan does not"),
    }
    // Every case asks for `storeLocal`, so 269-272 takes the `m_asset.Local`
    // arm and `LocalAssetServicesConnector.Store` (312-325) returns the id at
    // 317-319 without calling the asset service, whose cache the recording
    // measures null. Nothing is persisted, and this test does not witness an
    // asset coming back out.
    assert!(
        recorded["stored_asset"].is_null(),
        "{where_}: nothing is stored locally"
    );
}

fn compare_item(recorded: &Value, row: &Row, where_: &str) {
    assert_eq!(
        uuid(&recorded["asset_id"]),
        row.asset_id,
        "{where_}: the item's asset"
    );
    assert_eq!(
        recorded["asset_type"].as_i64(),
        Some(i64::from(row.asset_type)),
        "{where_}"
    );
    assert_eq!(
        recorded["inv_type"].as_i64(),
        Some(i64::from(row.inv_type)),
        "{where_}"
    );
    assert_eq!(
        recorded["name"].as_str(),
        Some(row.name.as_str()),
        "{where_}"
    );
    assert_eq!(
        recorded["description"].as_str(),
        Some(row.description.as_str()),
        "{where_}"
    );
    assert_eq!(uuid(&recorded["owner"]), row.owner, "{where_}");
    assert_eq!(uuid(&recorded["creator"]), row.creator, "{where_}");
    assert_eq!(uuid(&recorded["folder"]), row.folder, "{where_}");
    assert_eq!(
        recorded["creation_date"].as_i64(),
        Some(i64::from(row.creation_date)),
        "{where_}"
    );
    assert_eq!(
        recorded["base_permissions"].as_u64(),
        Some(u64::from(row.base_permissions)),
        "{where_}"
    );
    assert_eq!(
        recorded["current_permissions"].as_u64(),
        Some(u64::from(row.current_permissions)),
        "{where_}"
    );
    assert_eq!(
        recorded["next_permissions"].as_u64(),
        Some(u64::from(row.next_permissions)),
        "{where_}"
    );
    assert_eq!(
        recorded["everyone_permissions"].as_u64(),
        Some(u64::from(row.everyone_permissions)),
        "{where_}"
    );
    assert_eq!(
        recorded["flags"].as_u64(),
        Some(u64::from(row.flags)),
        "{where_}"
    );
}

/// One message the pin would have framed, named so a mismatch says which.
enum Wire<'a> {
    Request(&'a RequestXfer),
    Confirm(&'a ConfirmXferPacket),
    Complete(&'a AssetUploadComplete),
    /// The 267. Ferroan does not build it with a transaction id yet — Q931's
    /// part 2 — so it is witnessed by decoding the pin's own bytes and
    /// comparing every field against the item and the ids the port holds.
    UpdateCreate,
}

impl Wire<'_> {
    /// The message number and body, encoded the way `build_packet` does it.
    fn payload(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut w = Writer::new();
        match self {
            Wire::Request(message) => {
                RequestXfer::ID.encode(&mut out);
                message.encode_body(&mut w);
            }
            Wire::Confirm(message) => {
                ConfirmXferPacket::ID.encode(&mut out);
                message.encode_body(&mut w);
            }
            Wire::Complete(message) => {
                AssetUploadComplete::ID.encode(&mut out);
                message.encode_body(&mut w);
            }
            Wire::UpdateCreate => unreachable!("the 267 is compared by decoding"),
        }
        out.extend_from_slice(&w.buf);
        out
    }

    /// The coding the pin's own senders asked for. All four set
    /// `Header.Zerocoded = true` (`LLClientView.cs` 6043, 6055, 6064 and
    /// `SendBulkUpdateInventoryItem` 2855-2860) whatever the template says, so
    /// the flag byte is left to `build_raw`'s shrink test: a payload carrying a
    /// zero byte grows under zero coding and loses the bit, which is why the
    /// recording reads 64 for a Texture's completion and 192 for a Clothing's.
    fn zerocoded(&self) -> bool {
        true
    }

    fn name(&self) -> &'static str {
        match self {
            Wire::Request(_) => "RequestXfer",
            Wire::Confirm(_) => "ConfirmXferPacket",
            Wire::Complete(_) => "AssetUploadComplete",
            Wire::UpdateCreate => "UpdateCreateInventoryItem",
        }
    }

    fn id(&self) -> MsgId {
        match self {
            Wire::Request(_) => RequestXfer::ID,
            Wire::Confirm(_) => ConfirmXferPacket::ID,
            Wire::Complete(_) => AssetUploadComplete::ID,
            Wire::UpdateCreate => unreachable!("the 267 is compared by decoding"),
        }
    }
}

/// Compare every datagram the recording holds with what Ferroan frames for the
/// same message: the header bytes, then the pin's own bytes decoded into the
/// message Ferroan's machine built, field by field, then the whole datagram
/// re-framed and compared as hex. The 267 is the fourth case of the third of
/// those, and cannot be the second.
fn compare_sent(recorded: &Value, wire: &[Wire<'_>], place: &Place, where_: &str) {
    let sent = recorded
        .as_array()
        .unwrap_or_else(|| panic!("{where_}: sent is not an array"));
    assert_eq!(
        sent.len(),
        wire.len(),
        "{where_}: the pin sent {} datagram(s), Ferroan framed {}",
        sent.len(),
        wire.len()
    );
    for (record, message) in sent.iter().zip(wire) {
        let flags = record["flags"]
            .as_u64()
            .unwrap_or_else(|| panic!("{where_}: flags")) as u8;
        let sequence = record["sequence"]
            .as_u64()
            .unwrap_or_else(|| panic!("{where_}: seq")) as u32;
        let datagram = unhex(record["datagram"].as_str().expect("{where_}: datagram"));

        // The six header bytes, as the outbox held them. The sequence is 0 in
        // every recorded datagram: `SendPacketFinal` (LLUDPServer.cs
        // 1119-1124) stamps it when the send loop transmits a queued packet,
        // after the drain the oracle reads.
        assert_eq!(datagram[0], flags, "{where_}: the flag byte");
        assert_eq!(
            u32::from_be_bytes([datagram[1], datagram[2], datagram[3], datagram[4]]),
            sequence,
            "{where_}: the sequence"
        );
        assert_eq!(
            datagram[5],
            record["extra"].as_u64().expect("{where_}: extra") as u8,
            "{where_}: the extra length"
        );
        assert_eq!(
            record["length"].as_u64(),
            Some(datagram.len() as u64),
            "{where_}: the recorded length"
        );
        assert_eq!(
            record["slot"].as_i64(),
            Some(CATEGORY_ASSET),
            "{where_}: the outbox slot is the pin's Asset category"
        );
        assert_eq!(
            record["category"].as_i64(),
            Some(CATEGORY_ASSET),
            "{where_}: the send category"
        );

        if matches!(message, Wire::UpdateCreate) {
            compare_267(record, place, where_);
            continue;
        }

        // The pin's bytes, read back into the message Ferroan built. Every
        // field the pin wrote is compared whole, so a field in the wrong place
        // or a wrong default fails here.
        let parsed = packet::parse_packet(&datagram).unwrap_or_else(|error| {
            panic!("{where_}: the recorded datagram does not parse: {error}")
        });
        assert_eq!(parsed.id, message.id(), "{where_}: the message number");
        match message {
            Wire::Request(mine) => {
                let theirs: RequestXfer =
                    parsed.decode().unwrap_or_else(|e| panic!("{where_}: {e}"));
                assert_eq!(theirs, **mine, "{where_}: the ask the pin sent");
            }
            Wire::Confirm(mine) => {
                let theirs: ConfirmXferPacket =
                    parsed.decode().unwrap_or_else(|e| panic!("{where_}: {e}"));
                assert_eq!(theirs, **mine, "{where_}: the confirm the pin sent");
            }
            Wire::Complete(mine) => {
                let theirs: AssetUploadComplete =
                    parsed.decode().unwrap_or_else(|e| panic!("{where_}: {e}"));
                assert_eq!(theirs, **mine, "{where_}: the completion the pin sent");
            }
            Wire::UpdateCreate => unreachable!("handled above"),
        }

        // The whole datagram, as Ferroan frames it.
        let mut framed = Vec::new();
        build_raw(
            &message.payload(),
            message.zerocoded(),
            sequence,
            flags & PacketFlags::RELIABLE != 0,
            false,
            &[],
            &mut framed,
        );
        assert_eq!(
            hex(&framed),
            record["datagram"].as_str().expect("{where_}: datagram"),
            "{where_}: {} does not frame the pin's datagram",
            message.name()
        );
    }
}

/// The 267, decoded out of the pin's own bytes and compared field by field
/// against the item and the ids the port holds.
///
/// Ferroan does not build this packet with a transaction id yet, so nothing
/// here frames it and the encoder witness is Q931's part 2. What is witnessed
/// is everything the packet has to carry once it does: the transaction the
/// viewer named, the asset the upload derived, the item the service holds, and
/// the text fields as the pin itself read them back.
fn compare_267(record: &Value, place: &Place, where_: &str) {
    let datagram = unhex(record["datagram"].as_str().expect("{where_}: datagram"));
    let parsed = packet::parse_packet(&datagram)
        .unwrap_or_else(|error| panic!("{where_}: the recorded 267 does not parse: {error}"));
    assert_eq!(
        parsed.id,
        UpdateCreateInventoryItem::ID,
        "{where_}: the message number"
    );
    let theirs: UpdateCreateInventoryItem =
        parsed.decode().unwrap_or_else(|e| panic!("{where_}: {e}"));
    let row = place.row.as_ref().expect("the item");
    let fields = &record["fields"];

    assert_eq!(
        theirs.agent_data.agent_id, place.agent,
        "{where_}: the agent"
    );
    assert!(
        theirs.agent_data.sim_approved,
        "{where_}: the sim approved it"
    );
    // `SendBulkUpdateInventoryItem` (2855-2860) names the transaction here, and
    // this is the one field of the three in `AgentData` that Ferroan's builder
    // still writes as zero.
    assert_eq!(
        theirs.agent_data.transaction_id, place.transaction,
        "{where_}: the transaction the viewer named"
    );

    assert_eq!(
        theirs.inventory_data.len(),
        1,
        "{where_}: one item in the update"
    );
    let item = &theirs.inventory_data[0];
    assert_eq!(item.item_id, row.id, "{where_}: the item");
    assert_eq!(item.folder_id, place.folder, "{where_}: the folder");
    assert_eq!(
        item.callback_id, 0,
        "{where_}: a transaction's update names no callback"
    );
    assert_eq!(item.creator_id, place.agent, "{where_}: the creator");
    assert_eq!(item.owner_id, place.agent, "{where_}: the owner");
    assert_eq!(item.group_id, Uuid::nil(), "{where_}: no group");
    // The five masks are compared against the pin's own reading and against the
    // row's four permission fields by name. The recording's item carries one
    // figure in all four, so the mapping is by name and not by value, and
    // nothing here claims to tell `owner` from `base`.
    assert_eq!(item.base_mask, row.base_permissions, "{where_}");
    assert_eq!(item.owner_mask, row.current_permissions, "{where_}");
    assert_eq!(item.next_owner_mask, row.next_permissions, "{where_}");
    assert_eq!(item.everyone_mask, row.everyone_permissions, "{where_}");
    assert_eq!(
        item.group_mask,
        fields["group_mask"].as_u64().expect("group_mask") as u32,
        "{where_}: the group mask, which the row holds no field for"
    );
    assert!(!item.group_owned, "{where_}: not group owned");
    assert_eq!(
        item.asset_id, place.derived,
        "{where_}: the item now points at the uploaded asset"
    );
    assert_eq!(item.type_, row.asset_type, "{where_}: the asset type");
    assert_eq!(item.inv_type, row.inv_type, "{where_}: the inventory type");
    assert_eq!(item.flags, row.flags, "{where_}");
    assert_eq!(item.sale_type, 0, "{where_}");
    assert_eq!(item.sale_price, 0, "{where_}");
    assert_eq!(
        hex(&item.name),
        fields["name"].as_str().expect("name"),
        "{where_}: the name as the pin read it back"
    );
    assert_eq!(
        hex(&item.description),
        fields["description"].as_str().expect("description"),
        "{where_}: the description as the pin read it back"
    );
    assert_eq!(
        item.creation_date, row.creation_date,
        "{where_}: the creation date"
    );
    // `inventory_crc` is crate-private, so the figure is compared against the
    // pin's own reading rather than recomputed; `create_update.rs`'s unit
    // tests hold the algorithm and Q912 holds its call sites.
    assert_eq!(
        item.crc,
        fields["crc"].as_u64().expect("crc") as u32,
        "{where_}: the crc"
    );
    assert_eq!(
        theirs.omitted_trailing_blocks, 0,
        "{where_}: every block was written"
    );
}

/// What `SendCompleteMessage` sends at 273, through
/// `SendAssetUploadCompleteMessage` (6037-6046): the derived id, the request's
/// type and `Success` true.
fn asset_upload_complete(taken: &UploadedAsset) -> AssetUploadComplete {
    AssetUploadComplete {
        asset_block: AssetBlock {
            uuid: taken.full_id,
            type_: taken.type_,
            success: true,
        },
    }
}

/// What the pin's harness answers: it throws.
///
/// `TestXInventoryDataPlugin.GetAssetPermissions` (190) is
/// `throw new NotImplementedException()`, so every lookup the wearable branch
/// makes at 602 and 542 leaves `ValidateAssets` for the per-line catch at
/// 630-633 to swallow. This is that throw and not a zero answer — a zero would
/// refuse the wearable the recording shows accepted — and the oracle's scene
/// never reaches a real inventory service, so no case here can tell the two
/// apart except through this closure.
fn lookup_threw(_owner: Uuid, _asset: Uuid) -> Result<u32, PermissionsUnavailable> {
    Err(PermissionsUnavailable)
}

fn state_name(state: UploadState) -> &'static str {
    match state {
        UploadState::New => "New",
        UploadState::Uploading => "Uploading",
        UploadState::Complete => "Complete",
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "a hex figure carries a whole number of bytes"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).unwrap_or_else(|error| {
                panic!("{} is hex: {error}", &text[index * 2..index * 2 + 2])
            })
        })
        .collect()
}

fn uuid(value: &Value) -> Uuid {
    uuid_text(
        value
            .as_str()
            .unwrap_or_else(|| panic!("a uuid string: {value}")),
    )
}

fn uuid_text(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{text} is a uuid: {error}"))
}

fn bool_field(value: &Value, key: &str) -> bool {
    value[key]
        .as_bool()
        .unwrap_or_else(|| panic!("{key} is a boolean"))
}
