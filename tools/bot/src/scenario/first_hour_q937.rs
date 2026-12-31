// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q937: the four steps of the first hour whose doors are not circuit packets,
//! or whose packet is one the walk had no builder for.
//!
//! [`super::no_builder`] left these four untried on both servers alike, and each
//! of the four reasons it gave is now answered somewhere else:
//!
//! * `change-clothes` — the appearance blob belongs to
//!   [`super::super::set_appearance`], which owns the fixture. This file reads the
//!   same fixture and posts the same packet, and waits for the rebroadcast the
//!   pin's appearance timer sends to every *other* viewer
//!   (`SendAppearanceToAllOtherAgents`, two seconds after the edit).
//! * `upload-texture` and `upload-mesh` — an upload is a CAPS exchange and not a
//!   circuit packet, so neither is [`super::knock`]'s question. Both live here,
//!   against `NewFileAgentInventory`, and both answer through [`Knock::Heard`]
//!   with the reply's own substance in the note.
//! * `edit-shirt-save` — the viewer's own save, in the viewer's own order: an
//!   `AssetUploadRequest` (333) under a fresh transaction id, the
//!   `UpdateInventoryItem` (266) that names it, and the `UpdateCreateInventoryItem`
//!   (267) the region answers on the circuit. Q931 owns the asset transaction module
//!   and builds the door this step knocks on; Ferroan has no arm for the upload yet,
//!   so the row is expected to be MISSING there and a gaps line names Q931. *What
//!   the shirt step's answer is* below says why, with the pin's own line numbers,
//!   and why the zero-transaction road this step used to walk answers nothing on
//!   either server.
//!
//! Everything here is a child of [`super`] so that it can reach the walk's own
//! machinery — [`super::SLICE`], [`super::note_known`], [`super::name_of`] —
//! without any of it becoming public. The shared file carries the delegation and
//! nothing else.
//!
//! # What the two uploads witness
//!
//! Both are walked through **both** hops. The mesh's second hop is the one an
//! earlier revision of this module stopped short of, and it stopped on a reason that
//! is not true: `UploadCompleteHandler` was read as rezzing a prim for every
//! instance, and it does not. `BunchOfCaps.cs` builds a `SceneObjectGroup` in memory
//! (1042, and 1047 adds the part to it), serialises that group into the asset's
//! bytes (1085), and the rest of the handler stores the asset and one inventory item
//! (1105 onward, 1162, 1169). The group is never added to the scene and no
//! `AddNewSceneObject` is called for it, so completing a mesh upload rezzes nothing
//! and changes the region only by the asset and the item it stores.
//!
//! What the second hop needs that the offer did not is a `face_list` on every
//! instance: `:910` casts `inner_instance_list["face_list"]` to an `OSDArray` with no
//! guard, so an instance without one throws out of the handler. The walk sends six
//! empty face maps, because `:925` falls back to `PrimitiveBaseShape.CreateBox()` for
//! an instance that names no mesh, a box has six sides, and `:963` sizes the texture
//! entry to `face_list.Count`. Every key inside a face is optional — `:936` to
//! `:961` reads all eight through `TryGet*` — so an empty map is a valid face.
//!
//! On Ferroan that second hop is a **refusal**: `fetch_caps.rs` 1119-1120 answers
//! `upload_error("mesh upload is not stored")`, so the row reads PASS on the pin and
//! FAIL on Ferroan. That is what walking the hop is for — before it the table showed
//! a closed door as open. A gaps line excuses a MISSING and not a FAIL, so the row
//! carries no gaps entry and the refusal belongs to the rest of Q919, which
//! `docs/found/Q919.md` already records.
//!
//! The model information is one instance with no mesh and no texture:
//! `MeshCost.MeshModelCost` (139-153 at Pin10 `7dbaf74dd6`) refuses an offer whose
//! `instance_list` is empty or missing with `"missing model information."`, so an
//! empty list would have measured the walk's own request and not the region. One
//! instance is enough for the arm at 281-286 that needs no geometry, and
//! `MeshModelCost` reads nothing else from it.
//!
//! What that arm adds is the **fee block** and not the price, which the first run
//! settled by measurement. `model_streaming_cost` 0.5 (283), `physics_cost` 1.0
//! (284) and `simulation_cost` 0.5 (288) go into `meshcostdata`, while
//! `upload_price` is `(int)meshsfee` alone (352, and `BunchOfCaps.cs` 634) — and
//! `meshsfee` is `primCreationCost` 0.002 (63, 290) scaled by
//! `ModelMeshCostFactor`, clamped to `ModelMinCostFactor`, scaled by the base cost
//! and then rounded by `+0.5f` (342-350). The shipped economy config leaves both
//! factors at `0.0f` (57, 59, whose own comment carries the `0.5f` it replaced), so
//! the product is 0 and the rounding is truncated away: **the pin prices a mesh
//! upload at 0**. The run measured 0 on both servers, and Ferroan answers 0 for a
//! different reason and says so (`fetch_caps.rs` 962-964: the mesh cost is a stub
//! it does not compute), so the two columns agreeing on a price of 0 is not
//! evidence that the pricing is ported. `docs/found/Q937.md` records it.
//!
//! # What the shirt step's subject is
//!
//! An uploaded texture, relabelled as a wearable by the update block itself, and
//! not a clothing item. `fetch_caps::upload_kind` (2165) has no wearable branch,
//! so Ferroan refuses `inventory_type: "wearable"` at the offer with `"this upload
//! type is not served by this capability"` while the pin serves it
//! (`BunchOfCaps.cs` 718-730 maps `wearable` + `clothing` to `InventoryType
//! .Wearable` and `AssetType.Clothing`). Uploading clothing would therefore have
//! made the two columns incomparable — one region handing the step an item and the
//! other never knocking on its door. The refusal is recorded here and in
//! `docs/found/Q937.md` as a gap this walk found and could not knock on, and it
//! wants a row of its own: the lane found it and this review did not put it in
//! scope.
//!
//! The relabelling is the reference's own and not a trick: `Scene.Inventory.cs`
//! 1127 assigns `item.InvType = itemUpd.InvType` **before** the wearable rule at
//! 1135, and `inventory_ops_drive.rs` assigns `stored.inv_type` in the same order.
//!
//! # What the shirt step's answer is
//!
//! **A viewer does not save an edited wearable with an update carrying a zero
//! transaction id.** It uploads the item's new asset in an `AssetUploadRequest`
//! (333) under a fresh transaction id and then names that transaction in the
//! `UpdateInventoryItem` (266) block, and the pin serves both hops:
//! `LLClientView.cs` 8589 dispatches the upload and 10334-10346 decodes it into two
//! ids, `AssetTransactionModule.cs` 97 binds the delegate and 275-276 keys the
//! region's uploader on the transaction, `AssetXferUploader.cs` 226-231 completes
//! the asset inside `StartUpload` itself, 361-363 short-circuits the later update
//! into `CompleteItemUpdate`, and 431-439 stores the asset, sets the item's asset id
//! and answers with `SendInventoryItemCreateUpdate(item, m_transactionID, 0)`. That
//! last call is `UpdateCreateInventoryItem` (267) written on the circuit
//! (`LLClientView.cs` 2867-2917), and it is the only packet this step accepts.
//!
//! The zero-transaction road this step used to walk is a **different** road, and
//! the proof that it answers nothing was never wrong -- only about the wrong door.
//! `Scene.Inventory.cs` 1144-1146 sends a non-zero id to
//! `AgentTransactionsModule.HandleItemUpdateFromTransaction` and a zero one to the
//! `sendUpdate` bulk reply at 1156-1157, so under a zero id the wearable rule at
//! 1135 is the whole of it, and that rule cannot fire. 1035 runs first and
//! unconditionally -- `item.Flags = (item.Flags & ~(uint)255) | (itemUpd.Flags &
//! (uint)255)` -- so by 1135 the stored item's low nibble *is* the block's low
//! nibble, and the rule asks of that one value that it be `== 0` and of the block's
//! that it be `!= 0`. No value of the block's flags revives it, and neither can any
//! of the four `|=` between the two: the smallest `InventoryItemFlags` they add is
//! `ObjectSlamSale` 4096 and the largest is `SharedSingleReference` 2^30, with no
//! bit of any of them inside `0xf` (`fixtures/give/cases.json`'s
//! `enums.inventoryItemFlags`, the recorded witness for the OpenMetaverse assembly
//! 1.2.0.0, which the pin's tree does not carry). **This part is a measurement and
//! not a reading**: the give oracle runs the pin, and its `updates` case
//! `update-wearable-folded-nibble` is this step's own shape -- a stored wearable
//! with flags 0, a block naming `InvType.Wearable` with `flags` 15, the whole
//! `PermissionMask.FoldedMask` -- and records `bulkUpdates: []` from Pin10
//! `7dbaf74dd6`. `tools/give-oracle/Program.cs` 996-1002 names that row as the
//! witness and `docs/found/Q912.md` line 6 states the rule's unreachability. That
//! is what made the old row a permanent MISSING on the **reference** side, which no
//! gaps line excuses.
//!
//! **Ferroan has no arm for `AssetUploadRequest`** -- no mention of it anywhere in
//! `crates/ferroan-client/src/circuit.rs` -- so the row is expected to PASS on the
//! pin and to be MISSING on Ferroan, and `fixtures/first-hour/gaps.txt` names Q931
//! for it. Q931 is the item that ports the transaction module, and this is the door
//! it builds; the claim that no item builds it because the reference does not open
//! it was false, and is corrected here, in `docs/found/Q937.md` and in
//! `tools/bot/src/first_hour.rs`. Neither verdict has been measured: the live walk
//! has not been run for this round, and both are read off the sources named above.
//!
//! The event-queue poll this step used to run is **gone**, and the whole
//! bulk-update reading with it. It was a correct measurement of a door the pin does
//! not open: `SendBulkUpdateInventory` (`LLClientView.cs` 2855-2859) hands the item
//! to `IEventQueue` and writes nothing on the circuit, and the one implementation
//! of that interface queues the element for a viewer to dequeue
//! (`EventQueueGetHandlers.cs` 473) -- Ferroan doing the same through
//! `deliver_op_answer` (`scene_inventory_ops.rs` 378-387) and the sink
//! `startup.rs` 2356-2366 installs. The second run's capture showed the queue
//! reached twice inside the wait, the first poll answering 200 with the four
//! elements a login leaves behind and the second, carrying that batch's ack, coming
//! back 404 with an empty body sixteen seconds later -- each region's own
//! nothing-queued answer. The queue was live and the element was not in it, because
//! under a zero transaction id the element was never going to be written. A 267
//! arrives on the circuit, and is read off the circuit.
//!
//! # Bounds
//!
//! No new limit. Both uploads are bounded by `BODY_LIMIT` inside the two POST
//! helpers, every size this file sends is a compile-time constant, and the one new
//! bound is a **time** one: `crate::login`'s HTTP client waits 90 s for a reply,
//! which is six times [`first_hour::STEP_WAIT`], so each step's whole exchange is
//! wrapped in a timeout of the walk's own wait. An exchange that overruns it
//! records MISSING — the request went out and nothing came back inside the wait,
//! which is the one verdict a gaps line can excuse — and an HTTP failure is not a
//! silence and is recorded as one.
//!
//! The shirt step's asset is the one size in this module that is not a compile-time
//! constant: the step posts `Harness.texture`, the JPEG 2000 codestream the run was
//! given -- the same bytes `upload-texture` already posts and the same ones
//! `scenario.rs` 223-225 checks start with the codestream marker. It goes out
//! through [`crate::session::Session::send`] like every other packet here, and the
//! two packets the step reads are region replies decoded by the same
//! `IncomingPacket::decode` every other reader in the walk uses, so no new bound is
//! added for either and no file is added under `docs/limits/`. What this module adds
//! is the two deadlines of its own waits, each [`first_hour::STEP_WAIT`] like every
//! other step's.
//!
//! The event-queue poll this step used to run was the module's one reader of a size
//! that came from outside, and the bound on that was [`crate::caps`]'s own:
//! `MAX_EVENT_BODY` (8 MiB, `caps.rs` 95) cutting the reply and reporting through
//! the limit id `BOT_EVENT_BODY`, and `POLL_TIMEOUT` (90 s, 99) outlasting the pin's
//! 58-second held poll. Both still exist and are still reported, for the steps that
//! still poll one.

use std::collections::HashMap;
use std::time::Instant;

use ferroan_llsd::Llsd;
use ferroan_protocol::msgs::{
    AgentSetAppearance, AssetUploadComplete, AssetUploadRequest, AvatarAppearance,
    UpdateCreateInventoryItem, UpdateInventoryItem, agent_set_appearance, asset_upload_request,
    avatar_appearance, update_inventory_item,
};
use ferroan_protocol::{IncomingPacket, Msg, MsgId};
use uuid::Uuid;

use super::super::{Harness, post_bytes_llsd, post_llsd, textures_folder};
use super::{Built, Heard, Knock, NO_REASON, Read, SLICE, name_of, note_known};
use crate::first_hour::{self, Step};
use crate::login::LoginResponse;
use crate::session::{Agent, Session};

/// The steps this module knocks on, and the only steps it does.
///
/// [`super::knock`] asks [`handled`] before it asks [`super::answers`], so a step
/// named here is knocked on without an entry in the circuit answer table — which
/// is right for the two uploads, whose answers are not circuit packets at all, and
/// harmless for the two that are, because both wait here rather than in
/// [`super::wait_for_answer`].
pub(super) const HANDLED: &[&str] = &[
    "change-clothes",
    "upload-texture",
    "upload-mesh",
    "edit-shirt-save",
];

/// Whether `id` is one of this module's four steps.
pub(super) fn handled(id: &str) -> bool {
    HANDLED.contains(&id)
}

/// What a run hands every step here: the HTTP client the walk was given, the
/// folder an upload goes into, and the one capability the uploads read through.
///
/// Built once in [`super::run`], from the owner's own login reply and the seed
/// capabilities that `Session::run_until_ready` collected while logging in.
pub(super) struct Context {
    http: reqwest::Client,
    /// The agent's `Textures` folder, from the login reply's inventory skeleton.
    textures: Option<Uuid>,
    /// The `NewFileAgentInventory` capability the seed named, absolute.
    upload_cap: Option<String>,
}

impl Context {
    /// Read the two things a run can only learn from its own login: the folder and
    /// the capability.
    pub(super) fn new(
        http: reqwest::Client,
        login: &LoginResponse,
        caps: &HashMap<String, String>,
    ) -> Self {
        Self {
            http,
            textures: textures_folder(login),
            upload_cap: caps.get(UPLOAD_CAP).cloned(),
        }
    }

    /// A context with neither a folder nor a capability.
    ///
    /// For [`super`]'s own tests, which knock on `copy-object` and never on one of
    /// the four and so only need the argument [`super::knock`] takes. Every step
    /// here then records [`Knock::Unready`] rather than knocking on a door it has
    /// nothing to work with, which is what a real run does when the login reply
    /// names no Textures folder or the seed names no capability.
    ///
    /// Test-only, and reached as `q937::Context::unready`: a module path names a
    /// free item, so the associated form is the one that resolves.
    #[cfg(test)]
    pub(super) fn unready(http: reqwest::Client) -> Self {
        Self {
            http,
            textures: None,
            upload_cap: None,
        }
    }
}

/// The capability an upload goes to. Already in [`crate::caps::SEED_CAPS`], so no
/// seed request is widened for this item.
const UPLOAD_CAP: &str = "NewFileAgentInventory";

/// Knock on one of the four steps. [`handled`] is the only thing that decides
/// whether this is called, and the catch-all arm is a step added to [`HANDLED`]
/// without an arm here; `the_handled_steps_are_the_walks_own` refuses that.
pub(super) async fn knock(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    step: &'static Step,
    built: &mut Built,
    context: &Context,
) -> Knock {
    match step.id {
        "change-clothes" => clothes(owner, chat, built).await,
        "upload-texture" => upload(harness, context, false).await,
        "upload-mesh" => upload(harness, context, true).await,
        "edit-shirt-save" => shirt(harness, owner, chat, built, context).await,
        _ => Knock::Untried(NO_REASON),
    }
}

// ---------------------------------------------------------------------------
// change clothes
// ---------------------------------------------------------------------------

/// The fixture's wire entry (`incoming_hex`): what a viewer's bake pass sends, 142
/// bytes. The post carries it verbatim, and an appearance carrying it back is an
/// echo and not an answer.
const INCOMING_HEX: &str = "c228d1cf4b5d4ba884f4899a0796aa979000aaaaaaaa00004000800000000000000b8800aaaaaaaa00004000800000000000000a8400aaaaaaaa0000400080000000000000098200aaaaaaaa0000400080000000000000080000000000000000803f820000002040000000803f000000000000000000000000000000000000000000000000000000000000000000";
/// The fixture's `bakes_hex`: the conversion's `GetBakesBytes`, 136 bytes — the
/// stored look the rebroadcast must carry byte for byte, and the one shape where
/// the pin's two serializers coincide.
const BAKES_HEX: &str = "c228d1cf4b5d4ba884f4899a0796aa979000aaaaaaaa00004000800000000000000b8800aaaaaaaa00004000800000000000000a8400aaaaaaaa0000400080000000000000098200aaaaaaaa0000400080000000000000080000000000000000803f000000803f000000000000000000000000000000000000000000000000000000000000000000";
/// The four baked faces the post's wearable list names, in the fixture's order:
/// cache id and texture index. The region does not read them (it keeps no wearable
/// cache) and a viewer's post carries them.
const BAKED_FACES: [(Uuid, u8); 4] = [
    (
        Uuid::from_u128(0xaaaa_aaaa_0000_4000_8000_0000_0000_0008),
        8,
    ),
    (
        Uuid::from_u128(0xaaaa_aaaa_0000_4000_8000_0000_0000_0009),
        9,
    ),
    (
        Uuid::from_u128(0xaaaa_aaaa_0000_4000_8000_0000_0000_000a),
        10,
    ),
    (
        Uuid::from_u128(0xaaaa_aaaa_0000_4000_8000_0000_0000_000b),
        11,
    ),
];
/// The posted size and visual parameters: the fixture's `size` and
/// `visual_params`. The parameters are what the rebroadcast has to carry with the
/// stored look, since the look the region stored is the look the region sends.
const SIZE: [f32; 3] = [0.45, 0.6, 1.95];
const VISUAL_PARAMS: [u8; 3] = [9, 8, 7];

/// Post the viewer's bake pass and wait for the region to store it and send it back
/// to the **other** viewer.
///
/// The packet is the one [`super::super::set_appearance`] rebuilds from the same
/// fixture and proves against the pinned C#'s recorded datagram. It is duplicated
/// here rather than shared because a sibling scenario's private functions are not
/// reachable from a child of another scenario, and `the_constants_match_the_fixture`
/// pins both copies to the same bytes.
///
/// Three conditions decide whether an arriving `AvatarAppearance` answers this step,
/// and each is a condition of the pin's rebroadcast rather than of this bot's
/// patience. [`appearance_read`] checks all three, and each of the three ways they
/// can fail has a test of its own through this function:
///
/// * **the observer's circuit.** `SendAppearanceToAllOtherAgents` returns without
///   sending to the presence whose local id equals its own (`ScenePresence.cs`
///   4553-4554) and sends to every other root agent (4556), so the setter's own
///   circuit never carries the answer. A region that answered only the walker would
///   be answering a question nobody asked, and [`AnswerOn::Observer`] keeps that
///   circuit out of the read while still driving it, because a session that is not
///   driven stops being a session.
/// * **the walker as sender.** The rebroadcast's sender block is the sending
///   presence's own id: `ScenePresence.cs` 4613 passes `UUID`, and `LLClientView.cs`
///   4605-4614 writes that argument as the first sixteen bytes of the sender block.
///   An appearance from any other agent is somebody else's look, and is traffic in
///   flight rather than an answer to this post.
/// * **the posted visual parameters.** The same call passes `Appearance.VisualParams`
///   beside `Appearance.Texture.GetBakesBytes()`, and `LLClientView.cs` 4631-4635
///   writes them into the packet after the entry. A rebroadcast carrying the right
///   entry and other parameters is a region that kept the bake pass and dropped the
///   parameters — the failure `super::set_appearance::checked` records, arrived at
///   here through this step's own wait.
///
/// An appearance carrying the entry that was *sent* is recorded as a wrong reply
/// rather than ignored: it says the region echoed the bake pass instead of storing
/// the conversion, which is the one failure of this step a viewer would see.
async fn clothes(owner: &mut Session, chat: &mut Session, built: &mut Built) -> Knock {
    let agent = owner.agent();
    // Copied out before the post, so the reader below can compare a sender against
    // the walker's id while `owner` is still borrowed mutably by the wait.
    let (walker, session_id) = (agent.agent_id, agent.session_id);
    let message = appearance_post(walker, session_id);
    if let Err(error) = owner.send(&message, true).await {
        return Knock::Refused(error.to_string());
    }
    Knock::Heard(
        wait_on(
            owner,
            chat,
            built,
            AvatarAppearance::ID,
            &|packet| appearance_read(walker, packet),
            AnswerOn::Observer,
        )
        .await,
    )
}

/// What an arriving appearance is to this step: the walker's stored conversion
/// carrying the posted parameters answers, an echo of the entry that was sent is a
/// wrong reply, and every other look — the arrival look, another agent's — is
/// traffic in flight.
fn appearance_read(walker: Uuid, packet: &IncomingPacket) -> Read {
    let Ok(reply) = packet.decode::<AvatarAppearance>() else {
        return Read::Wrong("an appearance the bot could not decode".to_owned());
    };
    if reply.sender.id != walker {
        return Read::Other;
    }
    match entry_read(&reply.object_data.texture_entry) {
        Read::Answer => params_read(&reply.visual_param),
        found => found,
    }
}

/// The parameters the rebroadcast has to carry with the stored look. The region
/// stores the look it is sent — Ferroan's `apply_visual_params` (`set_appearance.rs`
/// 100) replaces the stored parameters on a differing length or any differing byte,
/// and the pin sends `Appearance.VisualParams` beside `GetBakesBytes` — so the
/// parameters that come back are the parameters that went, and a rebroadcast with
/// others is a region that stored the entry and dropped the rest of the post.
fn params_read(params: &[avatar_appearance::VisualParam]) -> Read {
    let seen: Vec<u8> = params.iter().map(|param| param.param_value).collect();
    if seen == VISUAL_PARAMS {
        return Read::Answer;
    }
    Read::Wrong(format!(
        "the region rebroadcast the stored look with the visual parameters {seen:?} and not the \
         {:?} it was sent",
        VISUAL_PARAMS
    ))
}

/// What an arriving appearance's entry is to this step: the stored conversion
/// answers, an echo of the entry that was sent is a wrong reply, and every other
/// look — the arrival look, the other viewer's — is traffic in flight.
fn entry_read(entry: &[u8]) -> Read {
    let Ok(bakes) = unhex(BAKES_HEX) else {
        // A malformed fixture constant is this file's own defect and
        // `the_constants_match_the_fixture` refuses one. Nothing here can turn it
        // into a fact about the region, so nothing is recorded as one.
        return Read::Other;
    };
    if *entry == *bakes {
        return Read::Answer;
    }
    // Bound the same way as `bakes` above and for the same reason: a malformed
    // fixture constant is this file's own defect and
    // `the_constants_match_the_fixture` refuses one, so nothing here can turn it
    // into a fact about the region either.
    let Ok(incoming) = unhex(INCOMING_HEX) else {
        return Read::Other;
    };
    if *entry == *incoming {
        return Read::Wrong(
            "the region echoed the appearance it was sent instead of storing the conversion and rebroadcasting it"
                .to_owned(),
        );
    }
    Read::Other
}

/// The post a viewer's bake pass sends: the fixture's wire entry, its four baked
/// faces in the wearable list, its size and visual parameters, and a serial number
/// that is not zero, because the template's comment says a value of 0 resets.
fn appearance_post(agent_id: Uuid, session_id: Uuid) -> AgentSetAppearance {
    AgentSetAppearance {
        agent_data: agent_set_appearance::AgentData {
            agent_id,
            session_id,
            serial_num: 1,
            size: SIZE.into(),
        },
        wearable_data: BAKED_FACES
            .iter()
            .map(
                |(cache_id, texture_index)| agent_set_appearance::WearableData {
                    cache_id: *cache_id,
                    texture_index: *texture_index,
                },
            )
            .collect(),
        object_data: agent_set_appearance::ObjectData {
            texture_entry: unhex(INCOMING_HEX).unwrap_or_default(),
        },
        visual_param: VISUAL_PARAMS
            .iter()
            .map(|param_value| agent_set_appearance::VisualParam {
                param_value: *param_value,
            })
            .collect(),
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// the two uploads
// ---------------------------------------------------------------------------

/// Why an upload step could not knock on its door: neither is a fact about the
/// region, so neither is a MISSING the gaps list could excuse.
const NO_TEXTURES_FOLDER: &str =
    "the login reply's inventory skeleton named no Textures folder to upload into";
const NO_UPLOAD_CAP: &str = "the seed named no NewFileAgentInventory capability";

/// One or the other upload, walked through `NewFileAgentInventory`.
///
/// The owner's session is not taken: the capability URL already carries the agent,
/// and a CAPS request names nobody.
async fn upload(harness: &Harness, context: &Context, mesh: bool) -> Knock {
    let Some(folder) = context.textures else {
        return Knock::Unready(NO_TEXTURES_FOLDER);
    };
    let Some(url) = context.upload_cap.as_deref() else {
        return Knock::Unready(NO_UPLOAD_CAP);
    };
    let exchange = exchange(&context.http, harness.texture.as_slice(), url, folder, mesh);
    // [`crate::login`]'s HTTP client waits 90 s for a reply and the walk waits
    // [`first_hour::STEP_WAIT`], so the timeout below is the walk's own and not the
    // transport's. An exchange that overruns it records MISSING -- the request went
    // out and nothing came back inside the wait, which is the one verdict a gaps
    // line can excuse -- and the cause is not carried into the note because a
    // timeout of the walk's own wait is not a fact about the region.
    let Ok(result) = tokio::time::timeout(first_hour::STEP_WAIT, exchange).await else {
        return Knock::Heard(Heard::default());
    };
    Knock::Heard(match result {
        Ok(upload) => offer_read(&upload, mesh),
        // An HTTP failure is a broken transport and not a silent region, and the
        // walk keeps that apart: `resolve` gives a transport failure its own note
        // rather than folding it into the one verdict a gaps line excuses.
        Err(error) => Heard {
            error: Some(error),
            ..Default::default()
        },
    })
}

/// What an upload's two hops answered, as the two LLSD maps the capability
/// returned. `complete` is `None` when the first hop refused, in which case there
/// was no uploader to post a second body to.
struct Upload {
    offer: Llsd,
    complete: Option<Llsd>,
}

impl Upload {
    /// The offer's `state`, or `""` when the reply carried no state at all.
    fn state(&self) -> &str {
        self.offer.get("state").as_str()
    }

    /// The offer's `uploader`, or `""`.
    fn uploader(&self) -> &str {
        self.offer.get("uploader").as_str()
    }

    /// The refusal's message, from either hop, or `""` when neither hop refused.
    fn refusal(&self) -> String {
        for reply in self.complete.iter().chain(std::iter::once(&self.offer)) {
            let message = reply.get("error").get("message").as_str();
            if !message.is_empty() {
                return message.to_owned();
            }
        }
        String::new()
    }

    /// Whether the offer carries a map under `key`, which is how the fee block is
    /// told from an offer that carried none.
    fn has(&self, key: &str) -> bool {
        !matches!(self.offer.get(key), Llsd::Undef)
    }
}

/// The offer, and the completion behind it.
///
/// Both hops are the two the harness's own `upload_texture` makes and the two
/// `BunchOfCaps` serves: a POST of an LLSD map to the capability, answered with an
/// `uploader` path, then a POST to that path. There is no multipart anywhere on this
/// route, on either server.
///
/// The second body is the asset's own bytes for a texture and the resources map for a
/// mesh. `BunchOfCaps.cs` 742 deserialises LLSD XML off it and 762-764 reads
/// `instance_list`, `mesh_list` and `texture_list` back off that map — the same block
/// the offer carried under `asset_resources`, which is what makes the two hops one
/// model information and not two.
async fn exchange(
    http: &reqwest::Client,
    texture: &[u8],
    url: &str,
    folder: Uuid,
    mesh: bool,
) -> Result<Upload, String> {
    let offered = post_llsd(http, url, &offer(folder, mesh)).await?;
    // A refusal is a complete answer: the region took the request and said no, so
    // there is no uploader to post bytes to and the second hop is not made.
    if offered.get("state").as_str() != "upload" || offered.get("uploader").as_str().is_empty() {
        return Ok(Upload {
            offer: offered,
            complete: None,
        });
    }
    let uploader = offered.get("uploader").as_str().to_owned();
    let completed = if mesh {
        post_llsd(http, &uploader, &resources()).await?
    } else {
        post_bytes_llsd(http, &uploader, texture).await?
    };
    Ok(Upload {
        offer: offered,
        complete: Some(completed),
    })
}

/// The LLSD map an upload offers with.
///
/// A texture names itself the way the harness's own upload names itself. A mesh
/// adds `asset_resources` with one instance and no mesh and no texture, because
/// `MeshModelCost` refuses an empty `instance_list` and prices a single instance
/// through an arm that needs no geometry. `inventory_type` is `object` for a mesh
/// and `texture` for a texture: those are the two the reference's own type map
/// recognises (`BunchOfCaps.cs` 699-739) and the two `upload_kind` in
/// `fetch_caps.rs` 2165 reads.
fn offer(folder: Uuid, mesh: bool) -> Llsd {
    let mut request = Llsd::new_map();
    if mesh {
        request.insert("asset_type", "mesh");
        request.insert("inventory_type", "object");
        request.insert("asset_resources", resources());
        request.insert("name", MESH_NAME);
    } else {
        request.insert("asset_type", "texture");
        request.insert("inventory_type", "texture");
        request.insert("name", TEXTURE_NAME);
    }
    request.insert("description", "synthetic harness upload");
    request.insert("folder_id", folder);
    request.insert("texture_folder_id", folder);
    request.insert("next_owner_mask", NEXT_OWNER_MASK);
    // The two zero masks are written as LLSD integers and not as bare literals:
    // `Llsd` is `From` both `i32` and `u32`, so a literal has no type to infer.
    request.insert("group_mask", Llsd::Integer(0));
    request.insert("everyone_mask", Llsd::Integer(0));
    request
}

/// The sides of the shape the pin falls back to for an instance that names no mesh.
///
/// `BunchOfCaps.cs` 913-923 reads the optional `mesh` key, indexes `mesh_list` with
/// it and calls `PrimitiveBaseShape.CreateMesh`; with no `mesh` key `pbs` is left null
/// and 925 falls back to `PrimitiveBaseShape.CreateBox()`, which has six sides. 963
/// then sizes the texture entry to `face_list.Count`, so six is the count that
/// describes the shape the handler actually builds.
const MESH_FACES: usize = 6;

/// One instance, no mesh and no texture: the smallest model information
/// `MeshModelCost` will price, and the smallest body the pin's upload handler will
/// build from it.
///
/// The six empty faces are not decoration and the offer cannot do without them.
/// `:910` casts `inner_instance_list["face_list"]` to an `OSDArray` with no guard, so
/// an instance without the key throws out of the handler; `:965-967` read `position`
/// and `rotation` the same unguarded way; and every key *inside* a face goes through
/// `TryGet*` (`:936` to `:961`), so an empty map is a face the handler accepts.
fn resources() -> Llsd {
    let mut instance = Llsd::new_map();
    let mut scale = Llsd::new_array();
    for side in MESH_SCALE {
        scale.push(Llsd::Real(f64::from(side)));
    }
    instance.insert("scale", scale);
    let mut position = Llsd::new_array();
    for axis in [0.0_f32; 3] {
        position.push(Llsd::Real(f64::from(axis)));
    }
    instance.insert("position", position);
    let mut rotation = Llsd::new_array();
    for unit in [0.0, 0.0, 0.0, 1.0] {
        rotation.push(Llsd::Real(unit));
    }
    instance.insert("rotation", rotation);
    instance.insert("mesh_name", MESH_NAME);
    let mut faces = Llsd::new_array();
    for _ in 0..MESH_FACES {
        faces.push(Llsd::new_map());
    }
    instance.insert("face_list", faces);
    let mut instances = Llsd::new_array();
    instances.push(instance);
    let mut block = Llsd::new_map();
    block.insert("instance_list", instances);
    block.insert("texture_list", Llsd::new_array());
    block.insert("mesh_list", Llsd::new_array());
    block.insert("metric", "m");
    block
}

/// What an upload's answer is, read off the two maps the capability returned.
///
/// A refusal is a wrong reply and not a silence: the region answered, and what it
/// answered is that it will not serve this upload, which is a fact about the region
/// and belongs in a FAIL and not in the one verdict a gaps line excuses. The
/// message it gave is carried, because "the region refused the mesh upload offer"
/// and "the region refused the mesh upload offer: Insuficient funds" are different
/// findings.
fn offer_read(upload: &Upload, mesh: bool) -> Heard {
    let kind = if mesh { "mesh" } else { "texture" };
    if upload.state() == "error" {
        let message = upload.refusal();
        return Heard {
            wrong: Some(if message.is_empty() {
                format!("the region refused the {kind} upload offer and named no reason")
            } else {
                format!("the region refused the {kind} upload offer: {message}")
            }),
            ..Default::default()
        };
    }
    if upload.state() != "upload" || upload.uploader().is_empty() {
        return Heard {
            wrong: Some(format!(
                "the region answered the {kind} upload offer with state {:?}, neither an uploader nor a refusal",
                upload.state()
            )),
            ..Default::default()
        };
    }
    // Both uploads are read the same way past the offer. The second body went to the
    // uploader the offer named, so the answer is the completion behind it, and a
    // completion that is not `complete` or that names no item is a refusal of those
    // bytes and not a silence.
    let Some(complete) = &upload.complete else {
        // Unreachable from [`exchange`], which completes every offer it is given an
        // uploader for, and bounded anyway: a `None` here would otherwise be read as
        // a completion.
        return Heard {
            wrong: Some(format!("the {kind} upload was offered and never completed")),
            ..Default::default()
        };
    };
    let item = complete.get("new_inventory_item").as_uuid();
    if complete.get("state").as_str() != "complete" || item.is_nil() {
        let message = complete.get("error").get("message").as_str();
        return Heard {
            wrong: Some(if message.is_empty() {
                format!(
                    "the region answered the {kind} upload's completion with state {:?}",
                    complete.get("state").as_str()
                )
            } else {
                format!("the region refused the {kind} upload's second body: {message}")
            }),
            ..Default::default()
        };
    }
    // A mesh's own numbers are the two that differ between the servers: the reference
    // prices a model through `MeshModelCost` and Ferroan's stub prices 0
    // (`fetch_caps.rs` 963-970), and the reference answers a fee breakdown where the
    // stub answers zeros. Both stay in the note, so the recording says which region
    // offered what even where the two verdicts agree.
    let offered = if mesh {
        format!(
            "; the offer priced it at {} and answered {} fee block",
            upload.offer.get("upload_price").as_i32(),
            if upload.has("data") { "a" } else { "no" }
        )
    } else {
        String::new()
    };
    Heard {
        answer: Some(format!(
            "a {kind} upload completed: asset {}, inventory item {item}{offered}",
            complete.get("new_asset").as_uuid()
        )),
        ..Default::default()
    }
}

/// The name a texture upload carries, which is the harness's own.
const TEXTURE_NAME: &str = "Ferroan Harness Texture";
/// The name a mesh upload carries. A viewer prefixes a test upload with `TEST-`
/// when the grid asks for one; the shipped configuration turns both of those
/// branches off (`BunchOfCaps.cs` 546-565), so the name is the walk's own.
const MESH_NAME: &str = "Q937 Mesh Box";
/// The next-owner mask an upload asks for: the harness's own. The completion turns
/// it into the item's next permissions and answers them back, and the shirt step
/// echoes *those* rather than this, so that the reference's
/// `item.NextPermissions = itemUpd.NextPermissions & item.BasePermissions` (1105)
/// is the no-op it is meant to be and no overwrite flag is set on the way.
const NEXT_OWNER_MASK: u32 = 0x0008_e000;
/// One side of the offered mesh instance, in metres. `MeshModelCost` skips an
/// instance below `PrimScaleMin` and refuses one above `NonPhysicalPrimScaleMax`
/// (243-256); half a metre sits inside either default by a wide margin.
const MESH_SCALE: [f32; 3] = [0.5, 0.5, 0.5];

// ---------------------------------------------------------------------------
// edit a shirt and save it
// ---------------------------------------------------------------------------

/// `InventoryType.Wearable`, which is what the update block names so that both
/// servers turn the item it names into a wearable before the folded-nibble rule
/// reads its type.
const INV_TYPE_WEARABLE: i8 = 18;
/// The folded nibble of an item's flags. `Scene.Inventory.cs` 1135 reads
/// `(item.Flags & 0xf) != 0` of the block and `== 0` of the stored item; the
/// nibble is all of the field this step needs from it, so one bit is set and
/// nothing else is touched.
const FLAGS_FOLDED: u32 = 0x1;
/// `AssetType.Clothing`, the type the shirt's own asset is uploaded as. The pin's
/// seed sets it on the shirt it creates for every new account
/// (`UserAccountService.cs` 930-943, the assignment at 934), and
/// `AssetXferUploader.ValidateAssets` tests it at 570-571 to decide whether the
/// bytes just uploaded are a wearable document whose textures have to be the
/// resident's own. The number is not in the pinned checkout: `AssetType` comes from
/// `UtopiaSkye.OpenMetaverse.Types` 1.2.9 (`Directory.Build.props` 31), a package
/// the pin references and does not carry, which is why the three sibling constants
/// in `crates/ferroan-scene/src/inventory_transfer.rs` 100-105 cite the enum member
/// and no line of C#.
const ASSET_TYPE_CLOTHING: i8 = 5;
/// The shirt's name and description, as the reference's `Util.FieldToString` reads
/// them: NUL-terminated, and the terminator is not part of the string.
const SHIRT_NAME: &[u8] = b"Q937 shirt\0";
const SHIRT_DESCRIPTION: &[u8] = b"edited and saved by the first-hour walk\0";

/// The shirt's name without its terminator, which is the form a region writes back
/// into a 267 block and the form [`created_read`] compares against. Two constants
/// rather than one derivation because the two forms are different Rust shapes, and
/// `the_shirt_name_is_what_the_post_carries` ties them together so a change to one
/// cannot leave the other standing for a name nothing posts.
const SHIRT_NAME_TEXT: &str = "Q937 shirt";

/// Upload an item, relabel it as a wearable, and **save it the way a viewer saves
/// one**: a fresh transaction id, the asset's bytes in an `AssetUploadRequest` on
/// the circuit, the update that names that transaction, and the
/// `UpdateCreateInventoryItem` the region answers.
///
/// Every hop is the pin's own and each is cited where it is built --
/// [`shirt_asset_request`], [`upload_read`] and [`shirt_update`]. What the step
/// accepts as its answer is only the last: a 267 carrying this step's transaction
/// id, naming this step's item and holding a new asset id.
///
/// The order matters and is the pin's. `AssetXferUploader.StartUpload` ends in
/// `SendCompleteMessage` (248-274), which sets the upload state to `Complete` and
/// sends the 334; a 266 that names the transaction then finds that state and
/// short-circuits at 361-363 into `CompleteItemUpdate` rather than being held. A
/// step that posted the update first would find `m_uploadState` still `New`, take
/// the hold at 366-383 and be answered by nothing.
///
/// The 334 and the 267 do **not** carry the same id, and the difference is the trap
/// this step is written around. The 334's only uuid is the asset's own, derived as
/// `UUID.Combine(request.AssetBlock.TransactionID, c.SecureSessionId)`
/// (`LLClientView.cs` 10340) and written at `AssetXferUploader.cs` 273; nothing in
/// it is the transaction id. The 267's `AgentData.TransactionID` **is** the
/// transaction id -- `SendInventoryItemCreateUpdate(item, m_transactionID, 0)`
/// (`AssetXferUploader.cs` 439) writes it at `LLClientView.cs` 2878 -- and its
/// `AssetID` is the derived one (2884). So the upload is read loosely and the
/// create is read strictly, which is the reverse of what the two packets' names
/// suggest.
///
/// The subject is the item the set-up upload created, relabelled a wearable by the
/// update block; see the module header for the two assignments of `InvType` that
/// make that the reference's own behaviour rather than this walk's trick.
///
/// **Ferroan has no arm for `AssetUploadRequest`** -- there is no mention of it in
/// `crates/ferroan-client/src/circuit.rs` -- so on Ferroan the step records MISSING
/// at the second hop and `fixtures/first-hour/gaps.txt` names Q931 for it. On the
/// pin it records PASS. Neither verdict has been measured: the live walk has not
/// been run for this round, and both are read off the two sources named above.
async fn shirt(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    context: &Context,
) -> Knock {
    let Some(folder) = context.textures else {
        return Knock::Unready(NO_TEXTURES_FOLDER);
    };
    let Some(url) = context.upload_cap.as_deref() else {
        return Knock::Unready(NO_UPLOAD_CAP);
    };
    let exchange = exchange(
        &context.http,
        harness.texture.as_slice(),
        url,
        folder,
        false,
    );
    let upload = match tokio::time::timeout(first_hour::STEP_WAIT, exchange).await {
        Ok(Ok(upload)) => upload,
        Ok(Err(error)) => {
            return Knock::Heard(Heard {
                error: Some(format!(
                    "the shirt step could not get an item to edit: {error}"
                )),
                ..Default::default()
            });
        }
        Err(_) => {
            // The walk's own wait ran out, and that is MISSING and not a FAIL for
            // the reason [`upload`] gives.
            return Knock::Heard(Heard::default());
        }
    };
    // The set-up is read by the same reader the upload steps use, so a refusal of
    // the item this step needs is recorded in the same words as a refusal of an
    // upload, and the step's own packet has not gone out yet.
    let heard = offer_read(&upload, false);
    let Some(complete) = upload.complete.as_ref() else {
        return Knock::Heard(heard);
    };
    let item = complete.get("new_inventory_item").as_uuid();
    if complete.get("state").as_str() != "complete" || item.is_nil() {
        return Knock::Heard(heard);
    }
    // A fresh transaction id, because the id is what keys the region's uploader
    // (`AgentAssetsTransactions.cs` 68-90) and a second run of the walk must not
    // find the first one's still cached against an item that no longer exists.
    // The asset's size is bounded one layer down, by the circuit's datagram limit;
    // [`shirt_asset_request`] says why that is the bound and not the field's.
    let transaction = Uuid::new_v4();
    let request = shirt_asset_request(transaction, harness.texture.as_slice());
    if let Err(error) = owner.send(&request, true).await {
        return Knock::Refused(error.to_string());
    }
    let uploaded = wait_on(
        owner,
        chat,
        built,
        AssetUploadComplete::ID,
        &upload_read,
        AnswerOn::Either,
    )
    .await;
    if uploaded.answer.is_none() {
        // The asset did not upload, so the update below would name a transaction
        // whose upload never completed and the pin would hold it rather than answer
        // it (`AssetXferUploader.cs` 366-383). The step ends on the upload's own
        // words, and the row claims no 267 was owed.
        return Knock::Heard(uploaded);
    }
    let agent = owner.agent();
    let update = shirt_update(agent, item, folder, complete, transaction);
    if let Err(error) = owner.send(&update, true).await {
        return Knock::Refused(error.to_string());
    }
    Knock::Heard(
        wait_on(
            owner,
            chat,
            built,
            UpdateCreateInventoryItem::ID,
            &|packet| created_read(transaction, item, packet),
            AnswerOn::Either,
        )
        .await,
    )
}

/// The `AssetUploadRequest` that puts the shirt's asset on the circuit: the
/// transaction the update will name, the type the item's asset carries, and the
/// bytes.
///
/// The asset's own bound is not this function's to keep and is not the field's:
/// `AssetData` is a `Variable 2` field whose length is a `u16`, so `Writer::var2`
/// would cut a longer asset in silence (`crates/ferroan-protocol/src/lib.rs`
/// 611-616), but a 333 is one non-variable block on a non-zerocoded message and
/// goes out as a single datagram, which `Circuit::send_with` refuses past
/// `MAX_DATAGRAM` -- 4096 bytes -- with `CircuitError::TooLarge`
/// (`tools/bot/src/circuit.rs` 227-233). That refusal reaches [`shirt`] as a
/// `Knock::Refused` carrying the two numbers, so the cut is unreachable and the
/// bound that does fire is a reported one.
///
/// `LLClientView.cs` 10334-10346 decodes it and hands two ids on -- the derived one
/// as the asset id and the packet's own as the transaction -- and
/// `AssetTransactionModule.cs` 275-276 keys the region's uploader on the
/// transaction, so the id here and the one [`shirt_update`] names must be the same.
/// `Tempfile` is false because the walk wants an item it can wear and not a scratch
/// asset, and `StoreLocal` is false because the asset belongs to the grid's asset
/// service and not to the sim's local store; the choice changes nothing the walk
/// can read, since `SendCompleteMessage`'s `else if (m_asset.Local)` branch
/// (`AssetXferUploader.cs` 264-268) is only reached when no item flag is set, and
/// `CompleteItemUpdate` stores the asset unconditionally at 431.
fn shirt_asset_request(transaction: Uuid, asset: &[u8]) -> AssetUploadRequest {
    AssetUploadRequest {
        asset_block: asset_upload_request::AssetBlock {
            transaction_id: transaction,
            type_: ASSET_TYPE_CLOTHING,
            tempfile: false,
            store_local: false,
            asset_data: asset.to_vec(),
        },
    }
}

/// What an `AssetUploadComplete` says about the asset this step sent.
///
/// Three fields, and none of them is the transaction id: `UUID` is the asset's own
/// derived id and cannot be recomputed here without the session's secure half, and
/// `Type` echoes the request's. So this read is success, a non-nil asset id and the
/// type that was asked for, and the strict match is on the 267 -- which is the
/// reverse of what the two packets' names suggest, and the reason the step waits
/// here before it posts anything.
///
/// A refusal is [`Read::Wrong`] and not [`Read::Other`]: the region answered this
/// step's own upload, and `CompleteItemUpdate`'s failure path (`AssetXferUploader.cs`
/// 421-433) sends an alert and a bulk update **instead of** a 267, so a wrong answer
/// here is the whole of what the region said.
fn upload_read(packet: &IncomingPacket) -> Read {
    let Ok(reply) = packet.decode::<AssetUploadComplete>() else {
        return Read::Wrong("an upload completion the bot could not decode".to_owned());
    };
    let block = &reply.asset_block;
    if !block.success {
        return Read::Wrong(format!(
            "the region refused the clothing asset of type {} and answered the upload a success \
             of false",
            block.type_
        ));
    }
    if block.uuid.is_nil() {
        return Read::Wrong("the region completed the asset upload and named no asset".to_owned());
    }
    if block.type_ != ASSET_TYPE_CLOTHING {
        return Read::Wrong(format!(
            "the region completed the upload as asset type {} and not the {} it was sent",
            block.type_, ASSET_TYPE_CLOTHING
        ));
    }
    Read::Answer
}

/// What an `UpdateCreateInventoryItem` says about the shirt this step saved.
///
/// The 267 is the pin's answer to a 266 that named a transaction:
/// `CompleteItemUpdate` stores the asset, sets the item's asset id to it and calls
/// `SendInventoryItemCreateUpdate(item, m_transactionID, 0)`
/// (`AssetXferUploader.cs` 431-439), which writes `AgentData.TransactionID` from
/// that id (`LLClientView.cs` 2878), `ItemID` and `AssetID` from the item
/// (2883-2884) and the name through `Util.StringToBytes256` (2887). All four are
/// this step's own, so a 267 carrying any of them differently is a wrong answer and
/// not traffic.
///
/// A 267 under **another** transaction id is [`Read::Other`] and not a wrong answer:
/// the walk's own set-up upload and the steps behind it both move inventory, and
/// `read_of`'s rule -- traffic that names an identity this step is not about is
/// [`Read::Other`] -- is the one the whole walk already keeps. The name is the
/// witness the old bulk-update read used and this keeps: an item create naming the
/// item says the region moved it, and one carrying [`SHIRT_NAME_TEXT`] says the
/// *save* happened.
///
/// The terminator is stripped rather than required: the bot posts the name
/// NUL-terminated inside the 266 block, `Util.FieldToString` reads it back without
/// one and `Util.StringToBytes256` writes it out again.
fn created_read(transaction: Uuid, item: Uuid, packet: &IncomingPacket) -> Read {
    let Ok(reply) = packet.decode::<UpdateCreateInventoryItem>() else {
        return Read::Wrong("an item create the bot could not decode".to_owned());
    };
    if reply.agent_data.transaction_id != transaction {
        return Read::Other;
    }
    let Some(block) = reply
        .inventory_data
        .iter()
        .find(|block| block.item_id == item)
    else {
        return Read::Wrong(format!(
            "the region answered the save of {item} under the transaction it named with an item \
             create for none of its items"
        ));
    };
    if block.asset_id.is_nil() {
        return Read::Wrong(format!(
            "the region answered the save of {item} and named no asset for it"
        ));
    }
    let name = String::from_utf8_lossy(&block.name);
    let name = name.trim_end_matches('\0');
    if name != SHIRT_NAME_TEXT {
        return Read::Wrong(format!(
            "the region saved the item under the name {name:?} and not {:?}",
            SHIRT_NAME_TEXT
        ));
    }
    Read::Answer
}

/// The `UpdateInventoryItem` block that saves the item: one entry, **this step's
/// transaction id in both places the template carries one**, the three masks echoed
/// back from the upload's own completion so that no overwrite bit is set and the
/// stored flags stay clear for the folded-nibble rule, type 18, the nibble set,
/// and the shirt's name and description.
///
/// The block's id is the one the reference routes on: `HandleUpdateInventoryItem`
/// passes `InventoryData[i].TransactionID` and not `AgentData`'s
/// (`LLClientView.cs` 10505-10507) and `Scene.Inventory.cs` 1144-1146 sends a
/// non-zero id to `AgentTransactionsModule.HandleItemUpdateFromTransaction` and a
/// zero one to the `sendUpdate` bulk reply. Both fields carry it anyway, because a
/// viewer sends the same id in both and the step's own contract is the id it put on
/// the wire in [`shirt_asset_request`].
fn shirt_update(
    agent: Agent,
    item: Uuid,
    folder: Uuid,
    complete: &Llsd,
    transaction: Uuid,
) -> UpdateInventoryItem {
    UpdateInventoryItem {
        agent_data: update_inventory_item::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
            transaction_id: transaction,
        },
        inventory_data: vec![update_inventory_item::InventoryData {
            item_id: item,
            folder_id: folder,
            transaction_id: transaction,
            group_mask: complete.get("new_group_mask").as_u32(),
            everyone_mask: complete.get("new_everyone_mask").as_u32(),
            next_owner_mask: complete.get("new_next_owner_mask").as_u32(),
            group_owned: false,
            inv_type: INV_TYPE_WEARABLE,
            sale_price: 0,
            sale_type: 0,
            flags: FLAGS_FOLDED,
            name: SHIRT_NAME.to_vec(),
            description: SHIRT_DESCRIPTION.to_vec(),
            // Zero is the viewer's "newly created" and 1121 stamps it, which both
            // servers do; a date of this walk's own would have made the two
            // recordings differ by a second for no reason either reads.
            creation_date: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// the waits
// ---------------------------------------------------------------------------

/// Which of the two circuits an answer may arrive on.
///
/// The walker's circuit and the observer's are both driven on every slice either
/// way, and both keep noting their packets into [`Built`]; what this decides is
/// only which circuit's packets the reader is allowed to call an answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AnswerOn {
    /// Either circuit. A step whose subject is a packet the region answers to the
    /// agent that asked for it — an upload offer, an upload completion, an item
    /// update — is served on the circuit that asked.
    Either,
    /// Only the observer's. A rebroadcast the pin sends to every *other* open
    /// viewer (`SendAppearanceToAllOtherAgents`, `ScenePresence.cs` 4553-4556) is
    /// not a reply on the setter's own circuit, so an appearance arriving there is
    /// not this step's answer and must not be recorded as one.
    Observer,
}

/// Drive both circuits for [`first_hour::STEP_WAIT`] and return what they heard.
///
/// [`super::wait_for_answer`] is the walk's own and it reads through
/// [`super::Seek`] and [`super::read_of`], both of which are the circuit answer
/// table's; these steps have a reader each and no entry in that table, so the
/// wait is the shape of [`super::built_local`] — one drive slice at a time, every
/// packet noted into [`Built`] after it is read and never before — over both
/// circuits instead of one.
async fn wait_on(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    id: MsgId,
    read: &dyn Fn(&IncomingPacket) -> Read,
    answer_on: AnswerOn,
) -> Heard {
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    let mut heard = Heard::default();
    while Instant::now() < deadline {
        // `None` on the walker's circuit under [`AnswerOn::Observer`] drives that
        // circuit and notes its packets without letting any of them be the answer.
        let on_owner = match answer_on {
            AnswerOn::Either => Some(read),
            AnswerOn::Observer => None,
        };
        if poll_one(owner, built, id, on_owner, &mut heard).await {
            return heard;
        }
        if poll_one(chat, built, id, Some(read), &mut heard).await {
            return heard;
        }
    }
    heard
}

/// Drive one circuit for one slice and fold what arrived into `heard`. `true` ends
/// the wait: an answer arrived, or the circuit failed. A wrong reply does not end
/// it, so a region that sends a stray packet before the real one still records the
/// real one.
///
/// `read` is `None` on a circuit [`AnswerOn::Observer`] excludes: the circuit is
/// still driven and its packets still noted into [`Built`], but none of them is
/// read, so none of them can end the wait as an answer or as a wrong reply.
async fn poll_one(
    session: &mut Session,
    built: &mut Built,
    id: MsgId,
    read: Option<&dyn Fn(&IncomingPacket) -> Read>,
    heard: &mut Heard,
) -> bool {
    if let Err(error) = session.drive(SLICE).await {
        heard.error.get_or_insert_with(|| error.to_string());
        return true;
    }
    while let Some(packet) = session.poll_inbox() {
        built.walker.note(&packet, built.walker.who);
        let found = match read {
            Some(read) if packet.id == id => read(&packet),
            _ => Read::Other,
        };
        // After the read and never before it, for the reason [`super::slice`]
        // gives: filling the set with this packet first would refuse the one thing
        // a later step is waiting for.
        note_known(built, &packet);
        match found {
            Read::Answer => {
                heard.answer = Some(name_of(&packet));
                return true;
            }
            Read::Wrong(reason) => {
                heard.wrong.get_or_insert(reason);
            }
            Read::Other => {}
        }
    }
    false
}

/// The constants are the fixture's own, pinned by `the_constants_match_the_fixture`
/// and the rebuild test, so a malformed one surfaces as an error rather than as a
/// wrong look.
fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err("a fixture constant has an odd hex length".to_string());
    }
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .map_err(|error| format!("a fixture constant is not hex: {error}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::read_http_request;
    use ferroan_protocol::msgs::{asset_upload_complete, update_create_inventory_item};
    use ferroan_protocol::{build_packet, parse_packet};
    use std::sync::{Arc, Mutex};
    use tokio::io::AsyncWriteExt;
    use tokio::net::{TcpListener, UdpSocket};

    /// The fixture the appearance constants are pinned to, compiled in. The same
    /// file [`super::super::set_appearance`] reads, so the two copies of the
    /// constants cannot drift apart without this test reddening.
    const FIXTURE: &str = include_str!("../../../../fixtures/viewer-bakes/cases.json");

    fn section() -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(FIXTURE)
            .unwrap()
            .get("set_appearance")
            .cloned()
            .unwrap_or_default()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The oracle's fixed ids, so the rebuild test produces the exact packet
    /// `packet_hex` records.
    const ORACLE_AGENT: Uuid = Uuid::from_u128(1);
    const ORACLE_SESSION: Uuid = Uuid::from_u128(2);

    #[test]
    fn the_constants_match_the_fixture() {
        let section = section();
        assert_eq!(INCOMING_HEX, section["incoming_hex"].as_str().unwrap());
        assert_eq!(BAKES_HEX, section["bakes_hex"].as_str().unwrap());
        let size = section["size"].as_array().unwrap();
        assert_eq!(size.len(), SIZE.len());
        for (index, axis) in size.iter().enumerate() {
            assert_eq!(
                axis.as_f64().unwrap() as f32,
                SIZE[index],
                "size axis {index}"
            );
        }
        let params = section["visual_params"].as_array().unwrap();
        assert_eq!(params.len(), VISUAL_PARAMS.len());
        for (index, param) in params.iter().enumerate() {
            assert_eq!(
                param.as_u64(),
                Some(VISUAL_PARAMS[index] as u64),
                "param {index}"
            );
        }
        let faces = section["baked_faces"].as_array().unwrap();
        assert_eq!(faces.len(), BAKED_FACES.len());
        for ((id, texture_index), recorded) in BAKED_FACES.iter().zip(faces.iter()) {
            assert_eq!(recorded["index"].as_u64(), Some(*texture_index as u64));
            assert_eq!(recorded["id"].as_str(), Some(id.to_string().as_str()));
        }
        // The two entries differ, and the difference is the whole of what
        // `entry_read` decides on: 142 bytes in, 136 out.
        assert_ne!(INCOMING_HEX, BAKES_HEX);
        assert_eq!(INCOMING_HEX.len() / 2, 142);
        assert_eq!(BAKES_HEX.len() / 2, 136);
    }

    /// The rebuilt post is the datagram the pinned C# records, header and
    /// zero-coding included.
    #[test]
    fn the_appearance_post_rebuilds_the_recorded_packet() {
        let message = appearance_post(ORACLE_AGENT, ORACLE_SESSION);
        let mut bytes = Vec::new();
        build_packet(&message, 1, true, false, &[], &mut bytes).unwrap();
        assert_eq!(
            hex(&bytes),
            section()["packet_hex"].as_str().unwrap(),
            "the rebuilt AgentSetAppearance differs from the pinned C# datagram"
        );
    }

    /// The appearance read accepts the stored conversion, refuses an echo of the
    /// entry that was sent, and keeps out every other look.
    #[test]
    fn the_appearance_read_separates_a_conversion_from_an_echo() {
        assert!(matches!(
            entry_read(&unhex(BAKES_HEX).unwrap()),
            Read::Answer
        ));
        assert!(matches!(
            entry_read(&unhex(INCOMING_HEX).unwrap()),
            Read::Wrong(_)
        ));
        // The arrival look and another viewer's look are traffic, and an empty
        // entry is neither of the two the step asks about.
        assert!(matches!(entry_read(&[0u8; 64]), Read::Other));
        assert!(matches!(entry_read(&[]), Read::Other));
        // One byte off either entry is not an answer and not the echo either.
        let mut bakes = unhex(BAKES_HEX).unwrap();
        let last = bakes.len() - 1;
        bakes[last] ^= 0x01;
        assert!(matches!(entry_read(&bakes), Read::Other));
        let mut incoming = unhex(INCOMING_HEX).unwrap();
        incoming[0] ^= 0x01;
        assert!(matches!(entry_read(&incoming), Read::Other));
    }

    /// The rebroadcast a region sends when it stored the bake pass: the walker as
    /// sender (`ScenePresence.cs` 4613 passes `UUID` and `LLClientView.cs` 4605-4614
    /// writes it as the sender block), the stored conversion, and `params` as the
    /// visual-parameter block (`LLClientView.cs` 4631-4635).
    fn rebroadcast(sender: Uuid, params: &[u8]) -> AvatarAppearance {
        AvatarAppearance {
            sender: avatar_appearance::Sender {
                id: sender,
                is_trial: false,
            },
            object_data: avatar_appearance::ObjectData {
                texture_entry: unhex(BAKES_HEX).unwrap(),
            },
            visual_param: params
                .iter()
                .map(|param_value| avatar_appearance::VisualParam {
                    param_value: *param_value,
                })
                .collect(),
            ..Default::default()
        }
    }

    /// The packet a region would put on the wire for one of those appearances.
    fn wire(appearance: &AvatarAppearance) -> Vec<u8> {
        let mut bytes = Vec::new();
        build_packet(appearance, 1, true, false, &[], &mut bytes).unwrap();
        bytes
    }

    /// The same round trip stopped at the reader: the datagram a region would put
    /// on the wire for any of this module's own messages, handed back as the
    /// `IncomingPacket` the readers take. [`wire`] keeps the bytes for the tests
    /// that send them over a socket; this one stops at the decode, so a reader is
    /// asked the question with bytes and not with the struct it was built from.
    fn datagram<M: Msg>(message: &M) -> IncomingPacket {
        let mut bytes = Vec::new();
        build_packet(message, 1, true, false, &[], &mut bytes).unwrap();
        parse_packet(&bytes).unwrap()
    }

    /// `appearance_read` asks three things of an arriving packet and refuses each
    /// way it can be refused: another agent's look is traffic in flight, the
    /// walker's stored conversion with other parameters is a wrong reply, and only
    /// the walker's conversion carrying the posted parameters answers.
    #[test]
    fn the_appearance_read_asks_for_the_walker_and_the_posted_parameters() {
        let read = |appearance: AvatarAppearance| {
            let bytes = wire(&appearance);
            let packet = parse_packet(&bytes).unwrap();
            appearance_read(ORACLE_AGENT, &packet)
        };
        assert!(matches!(
            read(rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS)),
            Read::Answer
        ));
        // Somebody else's look, parameters and all, is not an answer to this post.
        assert!(matches!(
            read(rebroadcast(Uuid::from_u128(3), &VISUAL_PARAMS)),
            Read::Other
        ));
        // The walker's stored conversion with other parameters is a region that kept
        // the entry and dropped the rest of the post.
        assert!(matches!(
            read(rebroadcast(ORACLE_AGENT, &[1, 2, 3])),
            Read::Wrong(_)
        ));
        assert!(matches!(
            read(rebroadcast(ORACLE_AGENT, &[])),
            Read::Wrong(_)
        ));
    }

    /// Two viewers, each on its own region socket.
    ///
    /// One socket per circuit and not one for both, because `receive_datagram`
    /// (`session.rs` 528) drops a datagram whose source is not the address the
    /// circuit was connected to: a single region would have to choose which viewer
    /// to answer, and the choice would be the test's, not the step's. Each session
    /// sends `UseCircuitCode` on connect, which the sockets here never read and never
    /// ack; the circuit resends it and nothing else depends on that.
    async fn two_viewers() -> (Session, Session, UdpSocket, UdpSocket) {
        let walker = Agent {
            agent_id: ORACLE_AGENT,
            session_id: ORACLE_SESSION,
            circuit_code: 1,
        };
        let observer = Agent {
            agent_id: Uuid::from_u128(3),
            session_id: Uuid::from_u128(4),
            circuit_code: 2,
        };
        let sim_owner = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let sim_chat = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let owner = Session::connect(sim_owner.local_addr().unwrap(), walker)
            .await
            .unwrap();
        let chat = Session::connect(sim_chat.local_addr().unwrap(), observer)
            .await
            .unwrap();
        (owner, chat, sim_owner, sim_chat)
    }

    /// Hand one appearance to one circuit before the step runs, so that the datagram
    /// is already waiting in that session's socket when [`wait_on`] drives it and
    /// there is no race between the region and the post.
    async fn to_circuit(sim: &UdpSocket, who: &Session, appearance: &AvatarAppearance) {
        sim.send_to(&wire(appearance), who.local_addr().unwrap())
            .await
            .unwrap();
    }

    /// The three ways [`clothes`] can fail to be answered, and the one way it must
    /// be.
    ///
    /// Each negative is a region that did send an `AvatarAppearance` and would have
    /// been recorded as PASS before the three conditions were checked: one on the
    /// setter's own circuit, which the pin never sends to (`ScenePresence.cs`
    /// 4553-4554); one from an agent that is not the walker; one carrying the stored
    /// conversion without the parameters that were posted. The positive is what keeps
    /// the three from passing on a step that answers nothing at all.
    ///
    /// Every one of them waits [`first_hour::STEP_WAIT`] out, because a wrong reply
    /// and traffic in flight both leave the wait running by design, and the
    /// assertions therefore read `answer` as well as `error`: a circuit that failed
    /// would end a wait early and could otherwise pass a negative for the wrong
    /// reason.
    #[tokio::test]
    async fn clothes_answers_only_the_observers_rebroadcast_of_the_walker() {
        let unwrap_heard = |knock: Knock| match knock {
            Knock::Heard(heard) => heard,
            // `Knock` derives no `Debug`, so the other four arms are named together
            // rather than printed. Every one of them is a post that did not go out or
            // a step that did not run, and neither can come from a session that
            // connected and was answered by nothing.
            Knock::Sent(_) | Knock::Untried(_) | Knock::Unready(_) | Knock::Refused(_) => {
                panic!("the step did not run its own wait")
            }
        };

        // The positive control: the pin's rebroadcast, on the other viewer's
        // circuit, from the walker, with the posted parameters.
        let (mut owner, mut chat, _sim_owner, sim_chat) = two_viewers().await;
        to_circuit(&sim_chat, &chat, &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS)).await;
        let heard = unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default()).await);
        assert_eq!(heard.answer.as_deref(), Some("AvatarAppearance"));
        assert_eq!(heard.error, None, "the positive control's circuit failed");

        // An appearance on the setter's own circuit is not an answer, however right
        // its entry, sender and parameters are.
        let (mut owner, mut chat, sim_owner, _sim_chat) = two_viewers().await;
        to_circuit(
            &sim_owner,
            &owner,
            &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS),
        )
        .await;
        let heard = unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default()).await);
        assert_eq!(
            heard.answer, None,
            "an appearance on the setter's own circuit was recorded as the answer"
        );
        assert_eq!(heard.error, None);

        // An appearance from an agent that is not the walker is somebody else's look.
        let (mut owner, mut chat, _sim_owner, sim_chat) = two_viewers().await;
        to_circuit(
            &sim_chat,
            &chat,
            &rebroadcast(Uuid::from_u128(9), &VISUAL_PARAMS),
        )
        .await;
        let heard = unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default()).await);
        assert_eq!(
            heard.answer, None,
            "another agent's appearance was recorded as the answer"
        );
        assert_eq!(
            heard.wrong, None,
            "another agent's look is traffic in flight, not a wrong reply"
        );
        assert_eq!(heard.error, None);

        // The walker's stored conversion without the posted parameters is a region
        // that stored the bake pass and dropped the parameters.
        let (mut owner, mut chat, _sim_owner, sim_chat) = two_viewers().await;
        to_circuit(&sim_chat, &chat, &rebroadcast(ORACLE_AGENT, &[])).await;
        let heard = unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default()).await);
        assert_eq!(
            heard.answer, None,
            "a rebroadcast without the posted parameters was recorded as the answer"
        );
        assert!(
            heard.wrong.is_some(),
            "a rebroadcast without the posted parameters was neither an answer nor a wrong reply"
        );
        assert_eq!(heard.error, None);
    }

    #[test]
    fn the_shirt_name_is_what_the_post_carries() {
        // The posted form and the read-back form are two constants and the reader
        // compares against the second. Tied here by stripping the terminator off the
        // first rather than by writing the literal twice, so a name change that moved
        // one and not the other reddens instead of turning every block the region
        // sends back into a wrong reply.
        let posted = SHIRT_NAME
            .strip_suffix(b"\0")
            .and_then(|bare| std::str::from_utf8(bare).ok());
        assert_eq!(posted, Some(SHIRT_NAME_TEXT));
    }

    #[test]
    fn the_offer_asks_the_masks_the_completion_echoes() {
        // The three permission masks the offer asks for, written out and not read
        // off the constant that stands for them. `PermissionMask.All` at `Util.cs`
        // 86 of the pin, whose own comment there says All does not contain Export,
        // and zero for the other two -- the same key `tools/bot/src/scenario.rs`
        // 2797 asks for. The region stores all three and echoes them back in the
        // completion, and the shirt step's block carries that echo, so a change to
        // any of the three reaches the wire twice and this is the one place that
        // says what each was meant to be.
        let request = offer(Uuid::from_u128(4), false);
        assert_eq!(request.get("next_owner_mask").as_i32(), 0x0008_e000);
        assert_eq!(request.get("group_mask").as_i32(), 0);
        assert_eq!(request.get("everyone_mask").as_i32(), 0);
        // The constant the offer reads is the value asserted above, so a change to
        // it cannot leave the request asserting a number nothing sends.
        assert_eq!(NEXT_OWNER_MASK, 0x0008_e000);
    }

    /// The upload the shirt step sends after its set-up item exists: a fresh
    /// transaction, the clothing type, and the asset. Every figure below is written
    /// out and not read off the constant the builder reads, for the reason
    /// `the_mesh_offer_carries_one_instance_and_no_model` gives.
    #[test]
    fn the_shirt_upload_request_carries_the_transaction_the_type_and_the_asset() {
        // The first four bytes of a JPEG 2000 codestream, which is what the walk's
        // harness texture starts with (`world::is_j2c`, `world.rs` 681) and what
        // `AssetXferUploader.ValidateAssets` would read as text if it ever got a
        // chance to.
        let asset = [0xffu8, 0x4f, 0xff, 0x51];
        let transaction = Uuid::from_u128(0x5151);
        let request = shirt_asset_request(transaction, &asset);
        assert_eq!(
            request.asset_block.transaction_id, transaction,
            "the id the region's uploader is keyed on (`AgentAssetsTransactions.cs` 68-90)"
        );
        // `AssetType.Clothing`. The number has no line of C# behind it -- the enum
        // lives in the DLL-only `UtopiaSkye.OpenMetaverse.Types` 1.2.9
        // (`Directory.Build.props` 31) -- so the assertion writes 5 and the
        // constant's own doc says where the member comes from. 1 is
        // `AssetType.Texture`, which is what the set-up upload in this same step
        // sends, so a builder that copied that arm would land here as a failure and
        // not as a pass.
        assert_eq!(request.asset_block.type_, 5);
        // Neither flag: a tempfile is an asset the region may drop before the item
        // that needs it is updated, and a locally stored one goes to the sim's own
        // store rather than the grid's asset service (`AssetXferUploader.cs`
        // 216-217, and the `else if (m_asset.Local)` arm at 264-268 this step's
        // flags make unreachable).
        assert!(!request.asset_block.tempfile);
        assert!(!request.asset_block.store_local);
        assert_eq!(request.asset_block.asset_data, asset);
        // And the wire carries all four. `IncomingPacket::decode` refuses a message
        // number that does not match (`packet.rs` 137-141), so this also says the
        // step sends a 333 and not something else.
        let back = datagram(&request);
        assert_eq!(
            back.decode::<AssetUploadRequest>().unwrap(),
            request,
            "the fields the region reads back differ from the ones this step sent"
        );
    }

    /// `upload_read` accepts the region's completion of this step's own upload and
    /// refuses each way it can be refused. The strict match is on the 267, and this
    /// is the reverse of what the two packets' names suggest: a 334 carries the
    /// derived asset id and **never** the transaction
    /// (`LLClientView.cs` 10340 combines the two before the invoke), so the id that
    /// ties a completion to this step is the type it was sent as.
    #[test]
    fn the_upload_read_separates_a_completion_a_refusal_and_another_type() {
        let asset = Uuid::from_u128(11);
        let complete = |uuid: Uuid, type_: i8, success: bool| AssetUploadComplete {
            asset_block: asset_upload_complete::AssetBlock {
                uuid,
                type_,
                success,
            },
        };
        let read = |message: AssetUploadComplete| upload_read(&datagram(&message));
        // A success naming an asset and echoing the type asked for.
        assert!(matches!(
            read(complete(asset, ASSET_TYPE_CLOTHING, true)),
            Read::Answer
        ));
        // The region refused it. `AssetXferUploader.cs` 421-433 sends an alert and
        // a bulk update **instead of** a 267, so this is the whole of what it said
        // and the step ends on these words; a refusal is a wrong answer and not
        // traffic in flight.
        let refused = read(complete(asset, ASSET_TYPE_CLOTHING, false));
        assert!(
            matches!(refused, Read::Wrong(_)),
            "a refusal is the region answering this step's own upload"
        );
        // A success naming no asset: `CompleteItemUpdate` sets `item.AssetID` from
        // `m_asset.FullID` (`AssetXferUploader.cs` 434-437), so a nil there is an
        // item pointing at nothing.
        assert!(matches!(
            read(complete(Uuid::nil(), ASSET_TYPE_CLOTHING, true)),
            Read::Wrong(_)
        ));
        // A success of another type: the region stored something other than the
        // clothing this step sent.
        assert!(matches!(read(complete(asset, 1, true)), Read::Wrong(_)));
        // Not a completion at all.
        let request = shirt_asset_request(Uuid::from_u128(0x5151), b"q937");
        assert!(matches!(upload_read(&datagram(&request)), Read::Wrong(_)));
    }

    /// The `UpdateCreateInventoryItem` a region answers a 266 that named a
    /// transaction with, in the shape `SendInventoryItemCreateUpdate` writes it
    /// (`LLClientView.cs` 2867-2917): the agent, `SimApproved`, the transaction,
    /// and one block carrying the item, the asset and the name.
    fn created(
        transaction: Uuid,
        item: Uuid,
        asset: Uuid,
        name: &[u8],
    ) -> UpdateCreateInventoryItem {
        UpdateCreateInventoryItem {
            agent_data: update_create_inventory_item::AgentData {
                agent_id: ORACLE_AGENT,
                sim_approved: true,
                transaction_id: transaction,
            },
            inventory_data: vec![update_create_inventory_item::InventoryData {
                item_id: item,
                asset_id: asset,
                type_: ASSET_TYPE_CLOTHING,
                inv_type: INV_TYPE_WEARABLE,
                name: name.to_vec(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// `created_read` asks for this step's own transaction, item and a new asset,
    /// and keeps out every 267 that is not it. The transaction is what separates an
    /// answer from traffic: the walk's own set-up upload and the steps behind it
    /// both move inventory, and a 267 under another id is somebody else's.
    #[test]
    fn the_create_read_asks_for_the_transaction_the_item_and_a_new_asset() {
        let transaction = Uuid::from_u128(0x5151);
        let item = Uuid::from_u128(7);
        let asset = Uuid::from_u128(11);
        let read = |message: UpdateCreateInventoryItem| {
            created_read(transaction, item, &datagram(&message))
        };
        // The save: the region stored the asset, set the item's asset id to it and
        // answered under the transaction the 266 named.
        assert!(matches!(
            read(created(transaction, item, asset, SHIRT_NAME)),
            Read::Answer
        ));
        // The terminator is stripped rather than required, because
        // `Util.StringToBytes256` writes one and `Util.FieldToString` reads one
        // back without it (`LLClientView.cs` 2887, `Util.cs` 2880-2883).
        let without = SHIRT_NAME.strip_suffix(b"\0").unwrap().to_vec();
        assert!(matches!(
            read(created(transaction, item, asset, &without)),
            Read::Answer
        ));
        // Another transaction's 267 is traffic in flight and not a wrong answer.
        assert!(matches!(
            read(created(Uuid::from_u128(0x5152), item, asset, SHIRT_NAME)),
            Read::Other
        ));
        // This transaction, but the item it named is not in the reply.
        assert!(matches!(
            read(created(transaction, Uuid::from_u128(8), asset, SHIRT_NAME)),
            Read::Wrong(_)
        ));
        // The item is there and names no asset.
        assert!(matches!(
            read(created(transaction, item, Uuid::nil(), SHIRT_NAME)),
            Read::Wrong(_)
        ));
        // The item is there, has an asset, and is not the shirt.
        assert!(matches!(
            read(created(transaction, item, asset, b"Q937 other\0")),
            Read::Wrong(_)
        ));
        // Not a 267 at all.
        let not_a_create = datagram(&AssetUploadComplete {
            asset_block: asset_upload_complete::AssetBlock {
                uuid: asset,
                type_: ASSET_TYPE_CLOTHING,
                success: true,
            },
        });
        assert!(matches!(
            created_read(transaction, item, &not_a_create),
            Read::Wrong(_)
        ));
    }

    #[test]
    fn the_shirt_update_carries_the_transaction_the_type_and_the_nibble() {
        // The completion the region answers, carrying three masks that are **not**
        // the three the offer asks for. The first version of this test read the
        // same constants on both sides, which made every mask assertion a round
        // trip: it stayed green through a change to the value it named, and the
        // mutation battery of 31 December 2026 showed three of its assertions
        // surviving a defect each one was written to refuse.
        let mut complete = Llsd::new_map();
        complete.insert("new_next_owner_mask", 0x0001_e000u32);
        complete.insert("new_group_mask", 0x0000_00e0u32);
        complete.insert("new_everyone_mask", 0x0000_0014u32);
        let item = Uuid::from_u128(7);
        let folder = Uuid::from_u128(9);
        // A transaction of this step's own, not the zero id: `Scene.Inventory.cs`
        // 1144 routes a non-zero id to `AgentTransactionsModule.HandleItemUpdateFromTransaction`
        // and a zero one to the `sendUpdate` bulk reply at 1157, which is the arm
        // this step used to knock on and which answers nothing on either server.
        let transaction = Uuid::from_u128(0x5151);
        let update = shirt_update(
            Agent {
                agent_id: ORACLE_AGENT,
                session_id: ORACLE_SESSION,
                circuit_code: 1,
            },
            item,
            folder,
            &complete,
            transaction,
        );
        assert_eq!(update.inventory_data.len(), 1);
        let block = &update.inventory_data[0];
        assert_eq!(block.item_id, item);
        assert_eq!(block.folder_id, folder);
        // The id the region routes on is the **block's** (`LLClientView.cs`
        // 10505-10507 passes `InventoryData[i].TransactionID` and not
        // `AgentData`'s), so that is the one that has to be right; `AgentData`'s
        // carries the same id because a viewer sends it there too and because the
        // step's contract is the id it put on the wire in the upload request.
        assert_eq!(block.transaction_id, transaction);
        assert_eq!(update.agent_data.transaction_id, transaction);
        // `InventoryType.Wearable`, written out and not read off the constant: the
        // rule at `Scene.Inventory.cs` 1135 is gated on this type, and
        // `inventory_ops_drive.rs` 332 fixes it as 18.
        assert_eq!(block.inv_type, 18);
        // 1135 asks for a low nibble that is not zero and 1137 keeps every bit
        // outside it, so the step sends a nibble the rule fires on and nothing the
        // rule would drop. Which nibble is the step's own choice and is not pinned:
        // the pin refuses only zero.
        assert_ne!(block.flags & 0xf, 0);
        assert_eq!(block.flags & !0xf, 0);
        // The three masks echoed off the completion and not zeroed, which is what
        // leaves the pin's three overwrite-bit comparisons at 1103-1113 no-ops.
        assert_eq!(block.next_owner_mask, 0x0001_e000);
        assert_eq!(block.group_mask, 0x0000_00e0);
        assert_eq!(block.everyone_mask, 0x0000_0014);
        assert_eq!(ferroan_protocol::field_str(&block.name), "Q937 shirt");
        assert_eq!(
            ferroan_protocol::field_str(&block.description),
            "edited and saved by the first-hour walk"
        );
        // Zero is the viewer's "newly created", which 1121 stamps on both servers.
        assert_eq!(block.creation_date, 0);
    }

    #[test]
    fn the_mesh_offer_carries_one_instance_and_no_model() {
        // Every figure below is written out and not read off the constant the offer
        // reads. `offer` and `resources` build the request *from* those constants, so
        // an assertion that names the same one on both sides is an identity: it holds
        // whatever the constant is changed to, and the change it was written to
        // refuse goes through green. `the_shirt_update_carries_the_type_and_the_nibble`
        // above records this module having made that mistake once already, and
        // `the_offer_asks_the_masks_the_completion_echoes` is the shape the fix took
        // there -- the literal in the assertion and the constant pinned to it beside.
        let request = offer(Uuid::from_u128(3), true);
        assert_eq!(request.get("asset_type").as_str(), "mesh");
        assert_eq!(request.get("inventory_type").as_str(), "object");
        let block = request.get("asset_resources");
        // An empty instance list is refused by `MeshModelCost` at 147-153 with
        // "missing model information.", which would have measured this walk's
        // request and not the region's answer to it.
        let Llsd::Array(instances) = block.get("instance_list") else {
            panic!("the mesh offer carried no instance list");
        };
        assert_eq!(instances.len(), 1, "one instance, not a model");
        assert_eq!(instances[0].get("mesh_name").as_str(), "Q937 Mesh Box");
        // One instance is priced through the arm that needs no geometry. What this
        // assertion witnesses is that the offer carries half a metre on each axis and
        // not another figure; that half a metre is inside the two bounds
        // `MeshModelCost` applies -- a side below `PrimScaleMin` is skipped at 246-251
        // and one above `NonPhysicalPrimScaleMax` is refused at 253-257, the two
        // defaults being 0.001 m and 256 m at `MeshCost.cs` 93-94 -- is the claim
        // `MESH_SCALE`'s own doc makes, and no assertion here can redden on it.
        assert_eq!(instances[0].get("scale").as_vec3(), [0.5, 0.5, 0.5]);
        // The face list the second hop's handler casts unguardedly at `:910`, and the
        // count `:963` sizes the texture entry with. Six and not `MESH_FACES`, for the
        // reason above: the constant is what the offer is built from.
        let Llsd::Array(faces) = instances[0].get("face_list") else {
            panic!("the mesh offer's instance carried no face list");
        };
        assert_eq!(
            faces.len(),
            6,
            "one face per side of the box `:925` falls back to"
        );
        for face in faces {
            assert!(
                matches!(face, Llsd::Map(map) if map.is_empty()),
                "a face carried a key the handler reads through TryGet* anyway"
            );
        }
        // `position` and `rotation` are read the same unguarded way at `:965-967`, so
        // they are asserted to be present and of the right shape rather than assumed.
        assert_eq!(instances[0].get("position").as_vec3(), [0.0, 0.0, 0.0]);
        let orientation = instances[0].get("rotation");
        let Llsd::Array(axes) = orientation else {
            panic!("the mesh offer's instance carried no rotation");
        };
        assert_eq!(axes.len(), 4, "a quaternion, not a vector");
        // No mesh and no texture, and the two lists are what the pin reads to build
        // them: `mesh_list` becomes one stored mesh asset per entry (828-852) and
        // `texture_list` one texture per entry (781-784). Neither list rezzes
        // anything. The instance also carries no `mesh` key, so the shape lookup at
        // 913-923 finds nothing and 925 falls back to a box; the six empty faces
        // keep the white texture's defaults, every `TryGet*` at 936-958 missing.
        // What is left is one part in a group (1040-1047), serialised into the
        // asset's bytes at 1085 and stored at 1100-1103 with one inventory item.
        // Asserting both lists empty is what keeps the step from storing a mesh
        // asset it never described.
        for key in ["mesh_list", "texture_list"] {
            let Llsd::Array(items) = block.get(key) else {
                panic!("the mesh offer carried no {key}");
            };
            assert!(items.is_empty(), "{key} carried geometry");
        }
        assert_eq!(block.get("metric").as_str(), "m");
        // The texture's offer carries no model information at all, and names itself
        // the way the harness's own upload does.
        let texture = offer(Uuid::from_u128(3), false);
        assert_eq!(texture.get("asset_type").as_str(), "texture");
        assert_eq!(texture.get("inventory_type").as_str(), "texture");
        assert_eq!(texture.get("name").as_str(), "Ferroan Harness Texture");
        assert!(matches!(texture.get("asset_resources"), Llsd::Undef));
        assert_eq!(
            texture.get("next_owner_mask").as_u32(),
            0x0008_e000,
            "the mask the shirt step echoes back"
        );
        assert_eq!(texture.get("group_mask").as_u32(), 0);
        assert_eq!(texture.get("everyone_mask").as_u32(), 0);
    }

    #[test]
    fn the_upload_read_separates_an_offer_a_refusal_and_neither() {
        // The three field sets `BunchOfCaps` answers, in the shapes it answers them:
        // an offer is `state` "upload" with an `uploader` path and a price, a refusal
        // is `state` "error" with an `error` map holding the message, and a completion
        // is `state` "complete" with the asset and the item it stored (1105 onward,
        // 1162, 1169).
        let offered = |state: &str, uploader: &str| {
            let mut map = Llsd::new_map();
            map.insert("state", state);
            map.insert("uploader", uploader);
            map.insert("upload_price", Llsd::Integer(0));
            map
        };
        let refused = |message: &str| {
            let mut error = Llsd::new_map();
            error.insert("message", message);
            let mut map = offered("error", "");
            map.insert("error", error);
            map
        };
        let item = Uuid::from_u128(12);
        let asset = Uuid::from_u128(11);
        let completed = |item: Uuid, asset: Uuid| {
            let mut map = Llsd::new_map();
            map.insert("state", "complete");
            map.insert("new_asset", asset.to_string());
            map.insert("new_inventory_item", item);
            map
        };
        let read = |mesh: bool, offer: Llsd, complete: Option<Llsd>| {
            offer_read(&Upload { offer, complete }, mesh)
        };
        // A refusal carries its own message, and names no reason when there is none.
        // Either way it is a wrong reply and not a silence: the region answered, and
        // what it said is that it will not serve the upload. Against Ferroan this is
        // where the mesh row lands, that region answering "mesh upload is not stored"
        // at `fetch_caps.rs` 1119-1120 — a FAIL and not a MISSING, so no gaps line
        // excuses it and the row carries none.
        let heard = read(true, refused("missing model information."), None);
        assert!(heard.answer.is_none());
        assert!(
            heard.wrong.unwrap().contains("missing model information."),
            "the region's own words are the finding"
        );
        let heard = read(true, refused(""), None);
        assert!(heard.wrong.unwrap().contains("named no reason"));
        // Neither an uploader nor a stated refusal is not an answer, and neither is a
        // silence: a map with no fields at all is the same case.
        let heard = read(true, offered("upload", ""), None);
        assert!(
            heard
                .wrong
                .unwrap()
                .contains("neither an uploader nor a refusal")
        );
        assert!(read(true, Llsd::new_map(), None).wrong.is_some());
        // Both uploads are read the same way past the offer, so the four cases below
        // are put to both and not to the texture alone: a mesh offer with no
        // completion behind it is not an answer any more, and the mesh arm used to
        // return one without looking for a completion at all.
        for mesh in [true, false] {
            let kind = if mesh { "mesh" } else { "texture" };
            let mut priced = offered("upload", "/abc");
            priced.insert("data", Llsd::new_map());
            let heard = read(mesh, priced, None);
            assert!(
                heard.answer.is_none(),
                "a {kind} offer alone was recorded as an answer"
            );
            assert!(
                heard.wrong.unwrap().contains("never completed"),
                "the {kind} offer's missing completion is named"
            );
            // A completion that refused says so in the region's own words.
            let mut bad = Llsd::new_map();
            bad.insert("state", "error");
            bad.insert("error", {
                let mut error = Llsd::new_map();
                error.insert("message", "upload is too large");
                error
            });
            let heard = read(mesh, offered("upload", "/abc"), Some(bad));
            assert!(heard.answer.is_none());
            assert!(heard.wrong.unwrap().contains("upload is too large"));
            // A completion with no item is not an answer either.
            assert!(
                read(mesh, offered("upload", "/abc"), Some(Llsd::new_map()))
                    .wrong
                    .is_some()
            );
            // A completed upload names the asset and the item the region gave it.
            let note = read(
                mesh,
                offered("upload", "/abc"),
                Some(completed(item, asset)),
            )
            .answer
            .expect("a completed upload is an answer");
            assert!(note.contains(&asset.to_string()), "{note}");
            assert!(note.contains(&item.to_string()), "{note}");
            assert!(
                note.starts_with(&format!("a {kind} upload completed")),
                "{note}"
            );
        }
        // The mesh's note also carries the two numbers that differ between the
        // servers, and the texture's carries neither: the reference prices a model
        // through `MeshModelCost` and answers a fee breakdown, while the stub prices 0
        // (`fetch_caps.rs` 963-970) and answers zeros.
        let mut priced = offered("upload", "/abc");
        priced.insert("data", Llsd::new_map());
        let note = read(true, priced, Some(completed(item, asset)))
            .answer
            .expect("a completed mesh is an answer");
        assert!(note.contains("priced it at 0"), "{note}");
        assert!(note.contains("a fee block"), "{note}");
        // The same offer without a fee block says so, which is what a stub that
        // prices nothing answers and what the reference does not.
        let note = read(
            true,
            offered("upload", "/abc"),
            Some(completed(item, asset)),
        )
        .answer
        .expect("a completed mesh is an answer");
        assert!(note.contains("no fee block"), "{note}");
        let note = read(
            false,
            offered("upload", "/abc"),
            Some(completed(item, asset)),
        )
        .answer
        .expect("a completed texture is an answer");
        assert!(
            !note.contains("fee block"),
            "a texture's note carried a fee block"
        );
        assert!(
            !note.contains("priced it at"),
            "a texture's note carried a price"
        );
    }

    #[test]
    fn the_handled_steps_are_the_walks_own() {
        // The four, named and counted. A step that leaves this list stops being
        // delegated at all: `super::knock` falls through to the answer table, finds
        // no entry for it and records UNTRIED with the shared file's own reason, so
        // the walk would report a step it does do as a step nobody built. The loop
        // below walks whatever the list holds, so on its own it cannot notice one
        // gone -- which is what the battery's tenth mutation showed.
        for id in [
            "change-clothes",
            "upload-texture",
            "upload-mesh",
            "edit-shirt-save",
        ] {
            assert!(HANDLED.contains(&id), "{id} is not one of the four");
        }
        assert_eq!(HANDLED.len(), 4, "the four are not what the list holds");
        let mut seen = std::collections::BTreeSet::new();
        for id in HANDLED {
            assert!(seen.insert(id), "{id} is named twice");
            let Some(step) = first_hour::STEPS.iter().find(|step| step.id == *id) else {
                panic!("{id} is handled here and is not a step of the table");
            };
            assert!(
                first_hour::KNOCKED.contains(id),
                "{id} is knocked on here and not listed in KNOCKED"
            );
            // The shared file's reason for leaving the step untried is gone with
            // it. A stale arm is unreachable from [`super::knock`] once the
            // delegation is in front of the answer table, and nothing else would
            // notice: this is the one place that reads [`super::no_builder`] for a
            // step this module owns.
            assert_eq!(
                super::super::no_builder(step),
                NO_REASON,
                "the shared file still gives {id} a reason for not knocking on it"
            );
        }
        // And the four are gone from the untried list, which is what each taught
        // step leaves behind. The list is one line per step and the judge holds it
        // to the walked set, so a line left here would fail the run as well.
        let untried = include_str!("../../../../fixtures/first-hour/untried.txt");
        for id in HANDLED {
            assert!(
                !untried
                    .lines()
                    .any(|line| line.split('\t').next() == Some(*id)),
                "{id} still stands in the untried list"
            );
        }
    }

    #[test]
    fn the_shared_file_delegates_before_the_answer_table() {
        // The delegation is the only way a step here is reached, and nothing at run
        // time says it is missing: a name in [`HANDLED`] without one records UNTRIED
        // with the reason the shared file gives for a step nobody built. Two
        // substrings of the shared file are the whole static witness, and they are
        // the two the gate is made of. Their order matters as much as their
        // presence, so the witness reads `knock`'s own body and not the file: behind
        // the `answers` gate a step with no entry never reaches this module at all,
        // and a file-wide `contains` cannot tell the two orders apart.
        let source = include_str!("first_hour.rs");
        let start = source
            .find("async fn knock(")
            .expect("the shared file has no knock");
        // `knock`'s own body: the first line holding nothing but a closing brace,
        // which no nested block of a formatted file produces.
        let body = &source[start..start + source[start..].find("\n}\n").expect("no body end")];
        let asked = body
            .find("q937::handled(step.id)")
            .expect("the walk does not ask this module whether it handles the step");
        let handed = body
            .find("q937::knock(")
            .expect("the walk does not hand the step to this module");
        let table = body
            .find("answers(step.id)")
            .expect("the walk's gate no longer reads the answer table");
        assert!(
            asked < handed,
            "the walk hands the step to this module before it asks"
        );
        assert!(
            asked < table,
            "the delegation sits behind the answer table, so a step with no entry never reaches this module"
        );
    }

    /// The raw bytes the texture and the mesh steps post, small and recognisable:
    /// the body assertion below asks for them at the end of a recorded request, so
    /// a hop that wrapped them in LLSD instead of posting them raw reddens.
    const POSTED_BYTES: &[u8] = b"q937 posted bytes";

    /// The folder the offer names. A fixed id, because the offer's `folder_id` is
    /// not what these tests are about and a random one would make the recorded
    /// request unreadable.
    const FOLDER: Uuid = Uuid::from_u128(7);

    fn http_reply(status: &str, body: &[u8]) -> Vec<u8> {
        let mut out = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(body);
        out
    }

    /// An offer in the shape `BunchOfCaps` answers it: `state` "upload", the
    /// `uploader` it names and a price of 0, which is what both regions answered
    /// on the walk.
    fn offer_reply(uploader: &str) -> Vec<u8> {
        http_reply(
            "200 OK",
            format!("<llsd><map><key>state</key><string>upload</string><key>uploader</key><string>{uploader}</string><key>upload_price</key><integer>0</integer></map></llsd>").as_bytes(),
        )
    }

    /// What `serve_cap` hands back: the requests it recorded, and the task serving
    /// them. A name, because `Arc<Mutex<Vec<Vec<u8>>>>` in a return position trips
    /// clippy's `type_complexity`.
    type Served = (Arc<Mutex<Vec<Vec<u8>>>>, tokio::task::JoinHandle<()>);

    /// A loopback stand-in for the `NewFileAgentInventory` capability. The caller
    /// binds first, because the offer's `uploader` has to name this server for the
    /// second hop to be one `exchange` would really make, and then hands the
    /// listener over with the replies in order.
    ///
    /// Each request is recorded **whole and before the reply is written**, so a
    /// request whose answer the client already holds is in the record by the time
    /// the call that made it returns: the counts below are read without a wait and
    /// cannot race the server. A request past the end of `replies` is answered 500
    /// rather than left open, so a step that posts a hop it should not post is
    /// recorded and reddens on the count instead of hanging on an accept.
    fn serve_cap(listener: TcpListener, replies: Vec<Vec<u8>>) -> Served {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&seen);
        let server = tokio::spawn(async move {
            let mut replies = replies.into_iter();
            while let Ok((mut sock, _)) = listener.accept().await {
                let request = read_http_request(&mut sock).await;
                recorded.lock().unwrap().push(request);
                let reply = match replies.next() {
                    Some(reply) => reply,
                    None => http_reply("500 Internal Server Error", b"past the last reply"),
                };
                let _ = sock.write_all(&reply).await;
                let _ = sock.shutdown().await;
            }
        });
        (seen, server)
    }

    /// The two URLs a step is given: the capability the offer is posted to, and the
    /// `uploader` the offer would name.
    async fn cap_listener() -> (TcpListener, String, String) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        (
            listener,
            format!("http://{addr}/cap"),
            format!("http://{addr}/bytes"),
        )
    }

    /// The texture step is the two hops the harness's own upload makes and the two
    /// `BunchOfCaps` serves: an LLSD map to the capability, then the raw bytes to
    /// the `uploader` the offer named. Nothing here is multipart on either side.
    #[tokio::test]
    async fn the_texture_upload_posts_the_offer_and_then_the_bytes() {
        let (listener, url, uploader) = cap_listener().await;
        let (seen, server) = serve_cap(
            listener,
            vec![
                offer_reply(&uploader),
                http_reply(
                    "200 OK",
                    b"<llsd><map><key>state</key><string>complete</string></map></llsd>",
                ),
            ],
        );
        let http = crate::login::http_client().unwrap();
        let upload = exchange(&http, POSTED_BYTES, &url, FOLDER, false)
            .await
            .expect("the texture completes");
        server.abort();
        assert!(
            upload.complete.is_some(),
            "the second hop is the completion"
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2, "a texture upload is two POSTs and no more");
        let first = String::from_utf8_lossy(&seen[0]);
        assert!(first.starts_with("POST /cap HTTP/1.1"), "{first}");
        assert!(
            first
                .to_ascii_lowercase()
                .contains("content-type: application/llsd+xml"),
            "{first}"
        );
        assert!(
            first.contains("<key>asset_type</key><string>texture</string>")
                && first.contains("<key>inventory_type</key><string>texture</string>"),
            "the offer names the two types the reference's map recognises: {first}"
        );
        let second = String::from_utf8_lossy(&seen[1]);
        assert!(second.starts_with("POST /bytes HTTP/1.1"), "{second}");
        assert!(
            second
                .to_ascii_lowercase()
                .contains("content-type: application/octet-stream"),
            "{second}"
        );
        assert!(
            seen[1].ends_with(POSTED_BYTES),
            "the bytes go as the body and not wrapped in LLSD"
        );
    }

    /// A refusal is a complete answer: the region took the request and said no, so
    /// there is no uploader to post to and the second hop is not made. Without the
    /// short-circuit above it the walk would post bytes to an empty path.
    #[tokio::test]
    async fn a_refused_offer_is_answered_by_one_hop_alone() {
        let refusal = http_reply(
            "200 OK",
            b"<llsd><map><key>state</key><string>error</string><key>error</key><map><key>message</key><string>missing model information.</string></map></map></llsd>",
        );
        let (listener, url, _uploader) = cap_listener().await;
        let (seen, server) = serve_cap(listener, vec![refusal]);
        let http = crate::login::http_client().unwrap();
        let upload = exchange(&http, POSTED_BYTES, &url, FOLDER, false)
            .await
            .expect("a refusal is an answer and not a transport failure");
        server.abort();
        assert!(upload.complete.is_none(), "there is nothing to complete");
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "the second hop is not made to a refusal");
        let refusal = upload.refusal();
        assert!(
            refusal.contains("missing model information."),
            "the region's own words are the finding: {refusal}"
        );
    }

    /// **The mesh's second hop is this item's idempotency property and nothing else
    /// in the module witnesses it.** The hop posts the resources map itself as LLSD
    /// XML — `BunchOfCaps.cs` 742 deserialises XML off it and 762-764 reads
    /// `instance_list`, `mesh_list` and `texture_list` back — and the handler builds
    /// the group in memory (1042, 1047), serialises it into the asset's bytes at
    /// 1085 and stores that asset and one inventory item; it never adds the group to
    /// the scene, so nothing is rezzed and a second run reproduces the table. The
    /// offer here is a good one and its `uploader` would answer, so deleting the hop
    /// posts nothing at all and this reddens on the count, on the content type and on
    /// `complete`; the readers the texture test covers stay green through that
    /// deletion, which is why they are not the witness.
    ///
    /// The completion carries both ids so that the note the row records is read off
    /// the same two hops and not off a map with no item in it.
    #[tokio::test]
    async fn a_mesh_offer_posts_the_resources_map_and_completes() {
        let (listener, url, uploader) = cap_listener().await;
        let (seen, server) = serve_cap(
            listener,
            vec![
                offer_reply(&uploader),
                http_reply(
                    "200 OK",
                    b"<llsd><map><key>state</key><string>complete</string><key>new_asset</key><string>00000000-0000-0000-0000-00000000000b</string><key>new_inventory_item</key><string>00000000-0000-0000-0000-00000000000c</string></map></llsd>",
                ),
            ],
        );
        let http = crate::login::http_client().unwrap();
        let upload = exchange(&http, POSTED_BYTES, &url, FOLDER, true)
            .await
            .expect("the mesh completes");
        server.abort();
        assert!(
            upload.complete.is_some(),
            "the second hop is the completion"
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2, "a mesh upload is two POSTs and no more");
        let first = String::from_utf8_lossy(&seen[0]);
        assert!(first.starts_with("POST /cap HTTP/1.1"), "{first}");
        assert!(
            first
                .to_ascii_lowercase()
                .contains("content-type: application/llsd+xml"),
            "{first}"
        );
        assert!(
            first.contains("<key>asset_type</key><string>mesh</string>")
                && first.contains("<key>inventory_type</key><string>object</string>"),
            "the mesh offer names the two types the reference's map recognises: {first}"
        );
        let second = String::from_utf8_lossy(&seen[1]);
        assert!(second.starts_with("POST /bytes HTTP/1.1"), "{second}");
        assert!(
            second
                .to_ascii_lowercase()
                .contains("content-type: application/llsd+xml"),
            "the second body is LLSD XML and not the asset's bytes: {second}"
        );
        assert!(
            !seen[1].ends_with(POSTED_BYTES),
            "the texture's bytes are not the mesh's second body"
        );
        // The three keys the handler reads at 762-764, the `metric` the cost model
        // reads beside them, and the face list 910 casts unguardedly -- once, because
        // the walk offers one instance and not a model.
        for key in [
            "instance_list",
            "mesh_list",
            "texture_list",
            "metric",
            "face_list",
        ] {
            assert_eq!(
                second.matches(&format!("<key>{key}</key>")).count(),
                1,
                "the second body carried {key} neither once nor more than once"
            );
        }
        // And the two hops are read as one exchange, so the row's note names the
        // asset and the item the completion gave.
        let note = offer_read(&upload, true)
            .answer
            .expect("a completed mesh is an answer");
        assert!(note.contains("00000000000b"), "{note}");
        assert!(note.contains("00000000000c"), "{note}");
    }

    /// The step table's two upload rows say what this module does and not what the
    /// legacy UDP route did: the door is the capability this file posts to and the
    /// transport is `http`, the value that column already allows for a capability.
    /// They read `AssetUploadRequest, RequestXfer` on `udp`, and the reason that was
    /// wrong is not the one this comment used to give.
    /// [docs/found/Q852-recv.md](../../../docs/found/Q852-recv.md) line 104 cites
    /// `LLClientView.cs` 10334 as the packet's *reference* handler, which exists and
    /// is wired at 8589; its dash is in Ferroan's column, and the row records that
    /// Ferroan drops it. What is true, and what made the old door wrong, is that
    /// these two uploads do not go through that packet -- the pin serves them from
    /// the capability's own uploader (`BunchOfCaps.cs` 641-655) -- while
    /// `edit-shirt-save`, the third row this module handles, does go through it and
    /// is MISSING on a server with no arm for it. Nothing else in the crate reads
    /// either column beyond a test that the transport is one of three words, so this
    /// is the only thing that ties the table to the module. The count at the end is
    /// what keeps the loop from being vacuous: a table with neither row would pass
    /// every assertion above it.
    #[test]
    fn the_step_table_names_the_capability_the_uploads_actually_post_to() {
        let mut found = 0;
        for step in crate::first_hour::STEPS {
            if step.id != "upload-texture" && step.id != "upload-mesh" {
                continue;
            }
            found += 1;
            assert!(
                handled(step.id),
                "{} is knocked on here and not handled",
                step.id
            );
            assert_eq!(step.door, UPLOAD_CAP, "{}", step.id);
            assert_eq!(step.transport, "http", "{}", step.id);
        }
        assert_eq!(found, 2, "both upload rows are in the step table");
    }

    /// A login reply whose skeleton carries one folder named `Textures`, which is
    /// the only thing [`Context::new`] reads out of it. Every other field is a value
    /// the context never looks at, and the folder is [`FOLDER`], the same id the
    /// upload tests post into, so a reader meets one folder and not two.
    fn login_with_textures() -> LoginResponse {
        let mut folder = Llsd::new_map();
        folder.insert("name", Llsd::String("Textures".to_owned()));
        folder.insert("folder_id", Llsd::Uuid(FOLDER));
        let mut skeleton = Llsd::new_array();
        skeleton.push(folder);
        let mut raw = Llsd::new_map();
        raw.insert("inventory-skeleton", skeleton);
        LoginResponse {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            secure_session_id: Uuid::from_u128(3),
            first_name: "Walk".to_owned(),
            last_name: "Resident".to_owned(),
            sim_ip: std::net::Ipv4Addr::LOCALHOST,
            sim_port: 50401,
            circuit_code: 0,
            region_x: 1024,
            region_y: 1024,
            region_size_x: 256,
            region_size_y: 256,
            seed_capability: String::new(),
            look_at: [0.0; 3],
            message: String::new(),
            inventory_root: Uuid::from_u128(4),
            raw,
        }
    }

    /// **The capability name is the seed's own, and nothing else in the crate checks
    /// that it arrives.** [`Context::new`] answers `None` for a name the seed's map
    /// does not hold, all four steps then return [`Knock::Unready`] on
    /// [`NO_TEXTURES_FOLDER`] or [`NO_UPLOAD_CAP`], and a run spends its whole wait
    /// to report a FAIL against a region for what is a typo in this file: the note
    /// names a capability the seed was never asked for. The map here is keyed by the
    /// literal and not by the constant, so a value that drifts misses and reddens
    /// here rather than in a live run; the literal is the name
    /// [`crate::caps::SEED_CAPS`] carries, and the seed assertion at the end of this
    /// test is the other half of the same claim, catching the drift before a run is
    /// spent on it. [`crate::caps::SEED_CAPS`] is the list
    /// [`crate::caps::request_seed`] posts and its own doc at `caps.rs` 80-81 says
    /// the seed returns whichever of them the region has, so a name the list does not
    /// carry is a name no run is ever given a URL for. The folder is asserted in the
    /// same breath because `Context::new` reads it from the same call, and a `None`
    /// there sends all four steps down the same silent path.
    #[test]
    fn the_context_finds_the_capability_the_seed_named() {
        let mut caps = HashMap::new();
        caps.insert(
            "NewFileAgentInventory".to_owned(),
            "http://127.0.0.1:50401/caps/NewFileAgentInventory".to_owned(),
        );
        // `EventQueueGet` is deliberately **not** in the map: no step here reads it
        // any more, the shirt step's answer being a 267 on the circuit and not a
        // bulk update on the queue.
        let context = Context::new(reqwest::Client::new(), &login_with_textures(), &caps);
        assert_eq!(
            context.upload_cap.as_deref(),
            Some("http://127.0.0.1:50401/caps/NewFileAgentInventory"),
            "{UPLOAD_CAP} is the name the seed answers and the door both uploads post to"
        );
        assert_eq!(context.textures, Some(FOLDER), "{NO_TEXTURES_FOLDER}");
        assert!(
            crate::caps::SEED_CAPS.contains(&UPLOAD_CAP),
            "the seed is never asked for {UPLOAD_CAP}, so both uploads can only ever record Unready on it"
        );
    }
}
