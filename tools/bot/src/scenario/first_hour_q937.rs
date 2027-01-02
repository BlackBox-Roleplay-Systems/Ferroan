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
//!   (`SendAppearanceToAllOtherAgents`, two seconds after the edit). It also puts an
//!   item on **first** and asks what the region has stored as worn **after**, because
//!   the rebroadcast alone says nothing about wearing: a bake is stored and
//!   rebroadcast whether or not anything was worn, so the row used to say PASS for a
//!   step that had put nothing on. `AgentIsNowWearing` (383) is the packet that says
//!   an item went on and its handler writes nothing on the circuit
//!   (`AvatarFactoryModule.cs` 1311-1350), so the only reply that reports a stored
//!   set is `AgentWearablesUpdate` (382) to an `AgentWearablesRequest` (381). Ferroan
//!   has no arm for the 383 at this commit — no mention of it in
//!   `crates/ferroan-client/src/circuit.rs` or anywhere else in the workspace — so its
//!   answer is the set it seated at login and the row is expected to PASS on the pin
//!   and **FAIL** on Ferroan. That is a wrong answer and not a silence, so no gaps
//!   line can list it; Q917 is the item that closes the door and the report of this
//!   round says so. Since Q937 FIX 3 the item it puts on is not one this module
//!   uploads at all: the grid harness seeds a real second shirt before any region
//!   starts -- the pin's own `LLWearable` document stored as a clothing asset, and
//!   that asset added as a wearable-type item into the Clothing folder the
//!   inventory service was asked for, both under ids of the run's own -- and the
//!   step wears that. The review's reason is that the pin copies an item's asset id
//!   without reading its type (`AvatarFactoryModule.cs` 966-970), so a texture item
//!   let a region answer the exact expected pair while the shirt slot pointed at an
//!   image; the seeded asset is clothing type 5, so the pair the second probe
//!   compares is a pair of wearable ids and not of an id and a texture.
//!   [`Uploaded`] says why the item has to be real in both directions.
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
//! empty face maps, because `:963` sizes the texture entry to `face_list.Count`, six is
//! the count a box has, and every key inside a face is optional — `:936` to `:961`
//! reads all eight through `TryGet*` — so an empty map is a valid face. Once the
//! instance names a mesh the six are the texture entry's and not the geometry's:
//! 918-919 prefers `meshesSides[meshindx]`, which `MeshCost.cs` 222 fills with the
//! submesh count of the stored asset. [`MESH_FACES`] carries that reasoning.
//!
//! On Ferroan that second hop is a **refusal**: `fetch_caps.rs` 1133-1134 answers
//! `upload_error("mesh upload is not stored")`, so the row reads PASS on the pin and
//! FAIL on Ferroan. That is what walking the hop is for — before it the table showed
//! a closed door as open. A gaps line excuses a MISSING and not a FAIL, so the row
//! carries no gaps entry and the refusal belongs to the rest of Q919, which
//! `docs/found/Q919.md` already records.
//!
//! The model information is one instance naming one mesh and no texture:
//! `MeshCost.MeshModelCost` (139-153 at Pin10 `7dbaf74dd6`) refuses an offer whose
//! `instance_list` is empty or missing with `"missing model information."`, so an
//! empty list would have measured the walk's own request and not the region. The
//! `mesh` index is what makes the stored asset matter. `:913` reads it, 916 checks the
//! index against the assets the handler stored from `mesh_list`, and 925 falls back to
//! `PrimitiveBaseShape.CreateBox()` when that lookup yields no shape — so with an empty
//! `mesh_list` and no index, a server that stored no asset at all still built a prim,
//! serialised it at 1085 and could hand back the inventory item this step asks for.
//! One binary element in `mesh_list` and `0` on the instance is what puts the bytes
//! under the row's PASS.
//!
//! Naming the mesh moves the **fee block** from the arm at 280-285 that needs no
//! geometry to the one at 273-278 that reads the asset's own. `physics_cost` becomes
//! `curCost.physicsCost` (278), which is `0.04f` times the bounding vertex count plus
//! one (`MeshCost.cs` 551-552, over the count 674 divides `BoundingVerts` by six): for
//! this cube, **0.36**, measured through the pinned `ModelCost.MeshCost` rather than
//! computed here. `model_streaming_cost` becomes `streamingCost` of that asset at the
//! instance's squared scale (271-277, 698) and not the flat 0.5 at 283.
//! `simulation_cost` 0.5 (288) sits outside the branch and is unchanged, and
//! `resource_cost` is the largest of the three (332-338).
//!
//! The price is `(int)meshsfee` alone (352, and `BunchOfCaps.cs` 634) — and
//! `meshsfee` is `primCreationCost` 0.002 (63, 290) scaled by
//! `ModelMeshCostFactor`, clamped to `ModelMinCostFactor`, scaled by the base cost
//! and then rounded by `+0.5f` (342-350). The shipped economy config leaves both
//! factors at `0.0f` (57, 59, whose own comment carries the `0.5f` it replaced), so
//! the product is 0 and the rounding is truncated away: **the pin prices a mesh
//! upload at 0**, and the same run through the pinned pricer with the mesh named still
//! leaves `costFee` at 0. The live run measured 0 on both servers, and Ferroan answers
//! 0 for a different reason and says so (`fetch_caps.rs` 976-978: the mesh cost is a
//! stub it does not compute), so the two columns agreeing on a price of 0 is not
//! evidence that the pricing is ported. `docs/found/Q937.md` records the figures and
//! the probe that measured them.
//!
//! # What the shirt step's subject is
//!
//! An uploaded texture, relabelled as a wearable by the update block itself, and
//! not a clothing item. `fetch_caps::upload_kind` (2207) has no wearable branch,
//! so Ferroan refuses `inventory_type: "wearable"` at the offer with `"this upload
//! type is not served by this capability"` while the pin serves it
//! (`BunchOfCaps.cs` 720-732 maps `wearable` + `clothing` to `InventoryType
//! .Wearable` and `AssetType.Clothing`). Uploading clothing would therefore have
//! made the two columns incomparable — one region handing the step an item and the
//! other never knocking on its door. The refusal is recorded here and in
//! `docs/found/Q937.md` as a gap this walk found and could not knock on, and it
//! wants a row of its own: the lane found it and this review did not put it in
//! scope.
//!
//! Q937 FIX 3 took this road away from the **clothes** step and left it to the
//! shirt step: the clothes step now wears a shirt the grid seeded through the
//! inventory service's `ADDITEM`, which is no upload at all and so needs no wearable
//! branch in `upload_kind`. Q976 owns the shirt step's item and its wearable bytes,
//! which is why the shirt step still uploads and the clothes step no longer does.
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
//! **And the 267 has to name the asset this transaction's own 333 stored, and not
//! merely an asset.** The item the step saves is one the set-up upload already
//! created, so it already carries that upload's asset id, and a region that stored
//! nothing and still answered the create sends a 267 for the right transaction,
//! naming the right item under the right name with the *old* id on it. What makes the
//! two ids different witnesses is `AssetXferUploader.cs` 434-437:
//! `CompleteItemUpdate` assigns `item.AssetID = m_asset.FullID` only on the path that
//! stored an asset, and `SendInventoryItemCreateUpdate` writes the item's `AssetID`
//! at `LLClientView.cs` 2883-2884. So [`upload_read`] carries the completion's id out
//! of the first wait in an [`AnswerRead<Uuid>`] and [`created_read`] refuses a 267 naming
//! anything else. A check for a nonzero asset -- all this step asked before --
//! recorded PASS for a shirt that was never stored, and its end-to-end fixture could
//! not tell the two apart because it seeded the set-up completion and the 334 with
//! the same id, which made the two answers byte-identical.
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
//! helpers, every size this file sends is a compile-time constant but the shirt
//! step's asset, which the third paragraph below names and [`shirt_asset_request`]
//! bounds at `MAX_DATAGRAM`'s 4096, and the one new bound is a **time** one:
//! `crate::login`'s HTTP client waits 90 s for a reply, which is six times
//! [`first_hour::STEP_WAIT`], so an exchange that posts over HTTP is wrapped in a
//! timeout of the walk's own wait. An exchange that overruns it records MISSING —
//! the request went out and nothing came back inside the wait, which is the one
//! verdict a gaps line can excuse — and an HTTP failure is not a silence and is
//! recorded as one.
//!
//! A step that waits on circuits is bounded by its own waits' deadlines and not by
//! that wrapper: [`wait_on`] runs to [`first_hour::STEP_WAIT`] and `change-clothes`
//! runs two of them, the look and then the stored set, so its whole exchange is two
//! waits of fifteen seconds and not one of them wrapped. The three upload steps each
//! have one.
//!
//! The shirt step's asset is the one size in this module that is not a compile-time
//! constant: the step posts `Harness.texture`, the JPEG 2000 codestream the run was
//! given -- the same bytes `upload-texture` already posts and the same ones
//! `scenario.rs` 223-225 checks start with the codestream marker. It goes out
//! through [`crate::session::Session::send`] like every other packet here, and the
//! two packets the step reads are region replies decoded by the same
//! `IncomingPacket::decode` every other reader in the walk uses, so no new bound is
//! added for either. What this module adds is the two deadlines of its own waits,
//! each [`first_hour::STEP_WAIT`] like every other step's. The shirt step's item is
//! still made by an upload, so that paragraph is about the shirt step and not about
//! the clothes step: Q937 FIX 3 took the clothes step's item out of this module and
//! gave it to the grid.
//!
//! **What the grid seeds, and the two bounds it adds.** The clothes step's item now
//! comes from `xtask/src/grid.rs`, which seeds it after the two accounts exist and
//! before any region starts: the pin's `newshirt.dat` read out of the reference
//! checkout, its name line and one parameter value changed, posted to `/assets`
//! under an id of the run's own, and then `ADDITEM`'d into the Clothing folder the
//! inventory service was asked for under another id of the run's own. Both are
//! outside input on the **harness** side and not on this one, so the two bounds
//! they add live with the harness: `live.shirt-document-bytes` on the pin file
//! read, and `live.provision-reply-bytes` on every provisioning reply the harness
//! reads -- the latter closing a `read_to_end` that had no bound at all -- and each
//! has its own file under `docs/limits/`. Nothing in this module grew: the step
//! reads `Harness.shirt`, which is two uuids, and posts and decodes exactly what it
//! posted and decoded before.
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
    AgentIsNowWearing, AgentSetAppearance, AgentWearablesRequest, AgentWearablesUpdate,
    AssetUploadComplete, AssetUploadRequest, AvatarAppearance, UpdateCreateInventoryItem,
    UpdateInventoryItem, agent_is_now_wearing, agent_set_appearance, agent_wearables_request,
    asset_upload_request, avatar_appearance, update_inventory_item,
};
use ferroan_protocol::{IncomingPacket, Msg, MsgId};
use uuid::Uuid;

use super::super::{Harness, SeededShirt, post_bytes_llsd, post_llsd, textures_folder};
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
/// folder an upload goes into, the one capability the uploads read through, and
/// the second shirt the grid seeded (Q937 FIX 3).
///
/// Built once in [`super::run`], from the owner's own login reply, the seed
/// capabilities that `Session::run_until_ready` collected while logging in, and
/// [`Harness::shirt`] the grid harness filled in before any region started.
pub(super) struct Context {
    http: reqwest::Client,
    /// The agent's `Textures` folder, from the login reply's inventory skeleton.
    textures: Option<Uuid>,
    /// The `NewFileAgentInventory` capability the seed named, absolute.
    upload_cap: Option<String>,
    /// The seeded second shirt: the inventory item `change-clothes` wears and
    /// the asset the region must resolve it to. `None` when the run seeded no
    /// shirt, which only a test does.
    shirt: Option<Uploaded>,
}

impl Context {
    /// Read the two things a run can only learn from its own login — the folder
    /// and the capability — and carry the third the grid seeded for it.
    pub(super) fn new(
        http: reqwest::Client,
        login: &LoginResponse,
        caps: &HashMap<String, String>,
        shirt: Option<&SeededShirt>,
    ) -> Self {
        Self {
            http,
            textures: textures_folder(login),
            upload_cap: caps.get(UPLOAD_CAP).cloned(),
            shirt: shirt.map(|seeded| Uploaded {
                item: seeded.item,
                asset: seeded.asset,
            }),
        }
    }

    /// A context with neither a folder nor a capability and no seeded shirt.
    ///
    /// For [`super`]'s own tests, which knock on `copy-object` and never on one of
    /// the four and so only need the argument [`super::knock`] takes. Every step
    /// here then records [`Knock::Unready`] rather than knocking on a door it has
    /// nothing to work with, which is what a real run does when the login reply
    /// names no Textures folder, the seed names no capability, or the grid seeded
    /// no second shirt.
    ///
    /// Test-only, and reached as `q937::Context::unready`: a module path names a
    /// free item, so the associated form is the one that resolves.
    #[cfg(test)]
    pub(super) fn unready(http: reqwest::Client) -> Self {
        Self {
            http,
            textures: None,
            upload_cap: None,
            shirt: None,
        }
    }

    /// A context with the two things a login can say and one seeded shirt.
    ///
    /// For this module's own tests, which knock on one of the four steps and so
    /// need a seeded shirt but not a login reply to read the folder and the
    /// capability out of.
    #[cfg(test)]
    pub(super) fn seeded(http: reqwest::Client, shirt: SeededShirt) -> Self {
        Self {
            http,
            textures: None,
            upload_cap: None,
            shirt: Some(Uploaded {
                item: shirt.item,
                asset: shirt.asset,
            }),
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
        "change-clothes" => {
            // The item is the shirt the grid seeded before the walk began and not
            // one this step uploads (Q937 FIX 3). The upload this arm used to make
            // posted the harness image and declared both the inventory type and the
            // asset type as texture, and the pin copies an item's asset id without
            // reading the type (`AvatarFactoryModule.cs` 966-970), so a region
            // could answer the exact pair this step checks while the shirt slot
            // pointed at an image. The seeded asset is clothing type 5 and is built
            // from the pin's own `LLWearable` document, so the pair being compared
            // is a pair of wearable ids and not of an id and a texture.
            // `Unready` is the one verdict a run with no seed can get, and a live
            // first-hour run always seeds one: `grid.rs` seeds before any region
            // starts and fails the run rather than leaving the step to find out.
            let Some(worn) = context.shirt.as_ref() else {
                return Knock::Unready(NO_SEEDED_SHIRT);
            };
            clothes(owner, chat, built, worn).await
        }
        "upload-texture" => upload(harness, context, false).await,
        "upload-mesh" => upload(harness, context, true).await,
        "edit-shirt-save" => shirt(harness, owner, chat, built, context).await,
        _ => Knock::Untried(NO_REASON),
    }
}

// ---------------------------------------------------------------------------
// change clothes
// ---------------------------------------------------------------------------

/// Why the clothes step could not knock on its door: the grid seeded no second
/// shirt, which is a fact about the run and not about the region, so like the two
/// upload reasons below it is a [`Knock::Unready`] and not a MISSING the gaps list
/// could excuse. A live first-hour run cannot reach it, because `grid.rs` seeds the
/// shirt after the accounts exist and before any region starts, and a seed that
/// failed stops the run with its own reason rather than becoming a row.
const NO_SEEDED_SHIRT: &str = "the grid harness seeded no second shirt for this walk to wear";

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
/// `pub(super)` and not private, because Q970's relogin step at 39 compares the look
/// the **new** session is sent on arrival against the one this step's rebroadcast
/// proved the region kept, and [`clothes`] hands it to [`Built::look`] from here. The
/// bytes are the fixture's and the comparison is against what the region observed, not
/// against this constant twice.
pub(super) const VISUAL_PARAMS: [u8; 3] = [9, 8, 7];

/// Put on a different item, post the viewer's bake pass, wait for the region to
/// store the look and send it back to the **other** viewer, and then ask the region
/// **twice** what it has stored as worn: once for the item, and once more for the
/// pair.
///
/// The three posts are in the viewer's order and the middle one is not the last word.
/// `AgentIsNowWearing` (383) is what says an item went on, and without it the step
/// changed no clothes: the bake alone is an `AgentSetAppearance`, which the region
/// stores and rebroadcasts whether or not anything was worn, so the row used to say
/// PASS for a step that had put nothing on. The wearing is silent on the circuit --
/// [`now_wearing`] cites the handler -- so what follows it is the question the region
/// can only answer from the set it stored: [`wearables_request`] and, twice,
/// [`worn_read`] and [`resolved_read`].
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
///   circuit out of the read while still driving it -- and leaves its inbox for the
///   two probes below, which are the waits that do read it.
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
///
/// # Why the wearables are asked twice
///
/// Both 381s go to the wearer and only the wearer, on [`AnswerOn::Owner`], because
/// `Client_OnRequestWearables` sends the reply to the `client` it was handed and to
/// nobody else (`AvatarFactoryModule.cs` 1275-1288, `SendWearables` at 1284).
///
/// The first asks for the item and the second for the asset stored on it, and the
/// split is the region's own timing and not this bot's. The 383 lands an item in the
/// slot with `UUID.Zero` beside it (`MergeNowWearing` 1402-1405), the asset is
/// resolved from inventory only when the deferred save runs (`SaveAppearance` 884,
/// `SetAppearanceAssets` 921 and 966-970), and the save is queued five seconds out
/// (`m_savetime`, `:51`, queued at 1347) while a 382 goes out four seconds after its
/// request (`:1279`). The first 382 therefore lands **around** the save and cannot be
/// asked to carry a resolved asset; the second is sent when the first is answered, so
/// its reply is four seconds later still and the save has had the whole of that
/// margin. [`resolved_read`] says what each of the three outcomes means, and
/// [`worn_read`] why the first probe asks no such question.
///
/// The look is a precondition and not the answer, so a wait that heard nothing leaves
/// the step with nothing and not with the appearance's own name: the claim this step
/// makes is that the region **kept** what was worn, and the only packet on either
/// circuit that reports what a region has stored as worn is the one waited for here.
/// Handing the appearance's [`Heard`] back instead is what this step did before it
/// sent a 383 at all, and it recorded PASS for a region that rebroadcast a conversion
/// and never heard of the item.
///
/// The waits' words are not merged, because [`Heard`] has three fields and
/// [`super::resolve`] reads them as a rank: a wrong reply or a circuit failure is
/// already the row's note, and silence is, and that the look came first is recorded
/// in [`Built`], which every wait noted every packet into. The second probe's row is
/// the step's row and the first's is dropped once it has answered, which is the one
/// thing it was sent to establish.
async fn clothes(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    worn: &Uploaded,
) -> Knock {
    let agent = owner.agent();
    // Copied out before the post, so the reader below can compare a sender against
    // the walker's id while `owner` is still borrowed mutably by the wait.
    let (walker, session_id) = (agent.agent_id, agent.session_id);
    // The item is one the walk uploaded and the region holds, for the reason
    // [`Uploaded`] gives: a drawn id is an item the region cannot resolve, and the
    // second probe has nothing to compare against when it cannot. The step's claim is
    // that the region keeps what the viewer says it is wearing, so the item has to be
    // one the slot did not already hold -- `MergeNowWearing` replaces a listed slot
    // with exactly the listed items (`AvatarFactoryModule.cs` 1400-1405 at Pin10
    // `7dbaf74dd6`), and a slot handed the item it already holds changes nothing and
    // persists nothing (`changed = !SameItemIds(...)` at 1408 is what decides it). It
    // is a parameter and not made here so that a test can hand the region the replies
    // that name it.
    let wearing = now_wearing(walker, session_id, worn.item);
    if let Err(error) = owner.send(&wearing, true).await {
        return Knock::Refused(error.to_string());
    }
    let message = appearance_post(walker, session_id);
    if let Err(error) = owner.send(&message, true).await {
        return Knock::Refused(error.to_string());
    }
    let appearance = wait_on(
        owner,
        chat,
        built,
        AvatarAppearance::ID,
        &|packet| lifted(appearance_read(walker, packet)),
        AnswerOn::Observer,
    )
    .await
    .into_heard();
    if appearance.answer.is_none() {
        // The rebroadcast did not come, so there is no stored look to ask about and
        // the step ends on the appearance's own words. Asking what is worn after a
        // region that never stored the appearance would report the second fault as
        // the first, and the two are different: one is a look the region dropped and
        // the other an item it never heard of.
        return Knock::Heard(appearance);
    }
    // The region kept the posted look, and [`Built::look`] is how Q970's relogin step
    // at 39 knows what to compare the new session's arrival look against. The two are
    // thirty-four steps apart, and the distance is harmless because this is the only
    // step of the thirty-nine that posts an appearance: nothing walked between the two
    // replaces what the region stored here. Recorded here and not read back out of the
    // reader, because [`params_read`] answers on the posted conversion carrying
    // [`VISUAL_PARAMS`] and on nothing else, so the parameters it answered on are
    // these; and recorded only on this branch, because a step that ended above left
    // the region holding a look nobody on either circuit ever saw.
    built.look = Some(VISUAL_PARAMS.to_vec());
    let first = match probe(owner, chat, built, walker, session_id, worn, worn_read).await {
        Ok(heard) => heard,
        Err(error) => return Knock::Refused(error),
    };
    if first.answer.is_none() {
        // The region did not name the item, so there is no resolved pair to compare
        // and a second request would only ask the same question again. The step ends
        // on the probe's own words.
        return Knock::Heard(first);
    }
    // The region named the item in [`WORN_SLOT`], and [`Built::worn`] is how Q970's
    // relogin step at 39 knows what to compare the new session's (382) against. The
    // pair is recorded here and not beside [`Built::look`] above, because that field
    // covers the visual parameters and Pin10 keeps the wearable list apart from them:
    // `AvatarFactoryModule.cs` 1344 assigns `sp.Appearance.Wearables` out of the merge
    // and `LLClientView.SendWearables` (4552-4586) writes that array out one block per
    // layer, so a region can keep every byte of the look and lose the shirt. Recording
    // it after the probe and not before it makes what the relogin step requires a pair
    // the region **proved** it holds and not a pair the step merely asked for -- the
    // same distinction [`Built::look`] draws by waiting for the rebroadcast above.
    built.worn = Some((WORN_SLOT, worn.item));
    match probe(owner, chat, built, walker, session_id, worn, resolved_read).await {
        Ok(heard) => Knock::Heard(heard),
        Err(error) => Knock::Refused(error),
    }
}

/// One `AgentWearablesRequest` (381) and the `AgentWearablesUpdate` (382) it earns,
/// on the wearer's own circuit.
///
/// `read` is the question this probe asks: [`worn_read`] for the item,
/// [`resolved_read`] for the asset beside it. Both are called with the same
/// [`Uploaded`], so the two probes differ in what they compare and in nothing else,
/// and a region that answers the second differently from the first has changed the
/// pair between them -- which is the save resolving it, and the only change the
/// second probe is looking for.
///
/// The `Err` is a post that never went out, which is a [`Knock::Refused`] and not a
/// [`Heard`]: the circuit refused the send, so there is no row's worth of what the
/// region said.
async fn probe(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    walker: Uuid,
    session_id: Uuid,
    worn: &Uploaded,
    read: fn(Uuid, &Uploaded, &IncomingPacket) -> Read,
) -> Result<Heard, String> {
    let request = wearables_request(walker, session_id);
    owner
        .send(&request, true)
        .await
        .map_err(|error| error.to_string())?;
    Ok(wait_on(
        owner,
        chat,
        built,
        AgentWearablesUpdate::ID,
        &|packet| lifted(read(walker, worn, packet)),
        AnswerOn::Owner,
    )
    .await
    .into_heard())
}

/// The slot this step puts the item into: `AvatarWearable.SHIRT`, 4.
///
/// The number is the pin's and is witnessed three ways at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and not taken from the order
/// this repository's own bake snapshot happens to fill
/// (`BakeSnapshot::constructor`, `crates/ferroan-client/src/viewer_bakes.rs`;
/// not a doc link, because `ferroan-bot` does not depend on `ferroan-client`):
///
/// - `AvatarWearable.cs` 50-55 declares the legacy slots and puts `SHIRT` at 4:
///   `BODY = 0`, `SKIN = 1`, `HAIR = 2`, `EYES = 3`, `SHIRT = 4`, `PANTS = 5`.
///   Those six are not the whole list -- it runs on to `SHOES = 6` (56) and
///   `UNIVERSAL = 16` (74), with `MAX_BASICWEARABLES = 13` (64) and
///   `LEGACY_VERSION_MAX_WEARABLES = 15` (68) -- but `BODY = 0` is the lowest number
///   in it, so no index sits before the first slot for a "none" or a "shape".
/// - `UserAccountService.cs` 966-972 builds a new account's
///   `AvatarWearable[6]` -- the six-wide array -- indexed by those constants,
///   `wearables[AvatarWearable.SHIRT]` at 971, and `SendWearables` (declared 4552)
///   writes the array index out as the wire's `WearableType` (`LLClientView.cs`
///   4573, `WearableType = (byte)i`, over the outer loop's `i` across
///   `wearables.Length` at 4567), so the slot byte a shirt travels in **is** the
///   constant. The other direction carries it unmapped too:
///   `HandlerAgentIsNowWearing` (9364) passes `WearableData[i].WearableType` through
///   to the module as it arrives (9374-9375).
/// - The capture is a C# region's own reply and its slot-4 layer carries
///   `00000000-38f9-1111-024e-222222111110`, the literal `DEFAULT_SHIRT_ASSET`
///   declares at `AvatarWearable.cs` 91 (`fixtures/bakes/bakes.json`, whose
///   README 15 leaves the asset ids alone and rewrites only the account, the
///   session and the item ids).
///
/// `the_capture_puts_the_pin_s_shirt_asset_in_the_slot_this_step_asks_about`
/// ties the three together, so a wrong index here reddens instead of making the
/// step vacuous. That matters because [`worn_read`] asks for whatever slot this
/// constant names: a region that stored the item anywhere else still answers
/// `Read::Answer`, and the assertion the byte-for-byte test closes with -- that
/// the capture carries *a* layer in `WORN_SLOT` -- holds at every index from 0
/// to 5, the capture having a layer in each.
///
/// `pub(super)` and not private, for one reason and one caller: [`clothes`] records
/// `(WORN_SLOT, worn.item)` in [`Built::worn`] and [`super::teleports`]'s relogin step
/// compares that pair against the (382) the new session answers, so its tests build
/// both sides of the comparison out of this constant rather than out of a second copy
/// of the pin's `AvatarWearable.SHIRT`.
pub(super) const WORN_SLOT: u8 = 4;

/// How many of the asked-about slot's layers a wrong reply's note lists before it
/// stops. Three, because the row's note is cut to [`first_hour::NOTE_BYTES`], 240
/// bytes, and a listing of every layer would be cut inside the first uuid and carry
/// nothing; the total layer count is written beside them so the cut is visible rather
/// than silent.
const WORN_NOTE_LAYERS: usize = 3;

/// The `AgentIsNowWearing` (383) that says what the walker is now wearing.
///
/// This is the packet the step used not to send, and without it the step changed no
/// clothes: it posted a look and asked the region to rebroadcast it, which is what
/// `AgentSetAppearance` does on its own. `LLClientView.cs` 8556 wires the packet and
/// 9364-9381 handles it, reading `WearableData[].ItemID` and `.WearableType` and
/// invoking `OnAvatarNowWearing`; `AvatarFactoryModule.cs` 183 subscribes and
/// `Client_OnAvatarNowWearing` (1311-1350) merges the list into the presence's
/// stored wearables and, when anything moved, assigns the merged set and calls
/// `QueueAppearanceSave` (1347).
///
/// Nothing of it goes out on the circuit, which is why the step cannot stop here.
/// The handler's own comment says so (`AvatarFactoryModule.cs` 1343-1345: the
/// appearance is not sent because the wearing triggers a new set of visual param and
/// baked texture changes, and "when those complete, the new appearance will be
/// sent") -- and those changes are the bake the step posts next.
///
/// The packet carries no asset id (`message_template.msg` 8333-8341: `ItemID` and
/// `WearableType`, and nothing else), so the id the region stores for a newly
/// listed item is a zero until a save resolves it; [`worn_read`] says what follows
/// from that.
fn now_wearing(agent_id: Uuid, session_id: Uuid, item: Uuid) -> AgentIsNowWearing {
    AgentIsNowWearing {
        agent_data: agent_is_now_wearing::AgentData {
            agent_id,
            session_id,
        },
        wearable_data: vec![agent_is_now_wearing::WearableData {
            item_id: item,
            wearable_type: WORN_SLOT,
        }],
        ..Default::default()
    }
}

/// The `AgentWearablesRequest` (381) that asks the region to say what it has stored
/// as worn, and the only probe that can: the wearing itself is silent on both
/// circuits.
///
/// `AvatarFactoryModule.cs` 1275-1288 `Client_OnRequestWearables` fires a background
/// task, sleeps 4000 ms, and then calls `client.SendWearables(sp.Appearance.Wearables,
/// sp.Appearance.Serial)` -- the presence's stored set, which is the set
/// [`now_wearing`] just changed. `SendWearables` (`LLClientView.cs` 4552-4582) writes
/// one block per worn layer with `WearableType = (byte)i`, the layer's `AssetID` and
/// its `ItemID`, and the reply goes to the agent that asked, on its own circuit -- so
/// [`AnswerOn::Owner`] is the right exclusion here, and [`AnswerOn::Observer`] is the
/// opposite of it: the appearance rebroadcast travels the other way.
///
/// The 4-second sleep is also what makes the request a probe the step can send twice
/// and read twice, which [`clothes`] does and [`resolved_read`] says why.
///
/// Four seconds is inside [`first_hour::STEP_WAIT`]'s fifteen on both servers: the
/// pin's `Thread.Sleep(4000)` at 1279, and Ferroan's `WEARABLES_DELAY`
/// (`crates/ferroan-client/src/viewer_bakes.rs`), which `note_wearables`
/// (`crates/ferroan-client/src/circuit.rs` 6151-6166) arms on the same packet. The only
/// other step of the walk that sends this request is the relogin at 39, thirty-four steps
/// later and on a session of its own, so the first reply this step sees is the reply to
/// this one and cannot be another question's traffic -- and [`super::teleports`] reads
/// that reply against a session id as well as an agent id, so the two cannot reach each
/// other from either side.
fn wearables_request(agent_id: Uuid, session_id: Uuid) -> AgentWearablesRequest {
    AgentWearablesRequest {
        agent_data: agent_wearables_request::AgentData {
            agent_id,
            session_id,
        },
    }
}

/// What an arriving `AgentWearablesUpdate` says about the item this step put on, read
/// at the **first** of the step's two probes.
///
/// The step's claim is that the region **keeps** a change of clothes, and this is the
/// only packet on either circuit that reports what a region has stored as worn, so
/// the claim is read off it rather than off the rebroadcast. An update naming the
/// item in the slot the step asked for answers; one naming it in another slot is a
/// region that stored the item and put it in the wrong place; one not naming it at
/// all is a region that did not store it.
///
/// **The asset is not read here, and the reason is the region's timing and not
/// leniency.** The 383 carries none, `MergeNowWearing` gives a newly listed item
/// `UUID.Zero` unless the slot already held it (`AvatarFactoryModule.cs` 1402-1405),
/// and the id is resolved from the inventory by `SetAppearanceAssets` (966-970) when
/// the deferred save runs -- `m_savetime`, 5 seconds (`:51`, queued at 1347 and 387)
/// -- while a 382 goes out 4 seconds after the request that earned it (`:1279`). The
/// first probe's reply therefore lands *around* the save and cannot be asked to carry
/// a resolved asset: on one run of the walk it may already have one and on the next it
/// may not, and a reader that required it would refuse the reference region's own
/// answer on whichever run it arrived first. [`resolved_read`] asks the question at
/// the second probe instead, where the margin is the save's whole 4 seconds.
///
/// What both servers give is written into the wrong reply's note instead, which is
/// where a reader can compare it: [`Read::Answer`] carries no words, so the side that
/// stored the item records only the packet's name and the side that did not records
/// what it listed in its place. That is the machinery's shape and not this reader's,
/// and it means the comparison lands on the row that is red.
fn worn_read(walker: Uuid, worn: &Uploaded, packet: &IncomingPacket) -> Read {
    let Ok(reply) = packet.decode::<AgentWearablesUpdate>() else {
        return Read::Wrong("an update the bot could not decode".to_owned());
    };
    if reply.agent_data.agent_id != walker {
        // Another agent's worn set. Traffic in flight, and the walk drives both
        // circuits while this one waits.
        return Read::Other;
    }
    let listed = reply
        .wearable_data
        .iter()
        .map(|layer| (layer.wearable_type, layer.item_id, layer.asset_id))
        .collect::<Vec<_>>();
    if listed
        .iter()
        .any(|(kind, item, _)| *kind == WORN_SLOT && *item == worn.item)
    {
        return Read::Answer;
    }
    not_stored(&listed, worn)
}

/// What a **second** `AgentWearablesUpdate` says about the same item, once the
/// region has had the whole of the save's margin to resolve the asset beside it.
///
/// [`clothes`] sends this probe only after [`worn_read`] has answered, so the 382 it
/// waits for is 4 seconds behind the first one and the save -- queued five seconds out
/// at `AvatarFactoryModule.cs` 1347, `m_savetime` at `:51`, fired on a 500 ms timer
/// (`:54`) -- has run and resolved the item at 921 and 966-970. That is the margin the
/// review's FIX 3 asks the pair to be compared in, and it is a margin and not a
/// guarantee: the save pulls inventory on a thread pool (`WorkManager.RunInThreadPool`
/// at 866-873) and the code that fires it says of its own delay that it exists "so
/// that there is a sufficient delay for any upload of new body part/shape assets and
/// item asset id changes to complete" (916-919).
///
/// Three answers and one silence:
///
/// * The item in [`WORN_SLOT`] carrying the asset the walk was given -- the seeded
///   shirt's own, since Q937 FIX 3: [`Read::Answer`]. The pair matches, and this is
///   the only case that answers.
/// * The item in [`WORN_SLOT`] carrying **no** asset: [`Read::Other`], and so a wait
///   that runs out and a row that is MISSING and not FAIL. `MergeNowWearing` writes
///   `UUID.Zero` for an item the slot did not already hold (1402-1405), so a nil asset
///   is what a region that has not resolved it reports, and calling that a wrong reply
///   would be calling the pin's own two-second delay a defect.
/// * The item in [`WORN_SLOT`] carrying some **other** asset: [`Read::Wrong`], naming
///   both. The region resolved and not to the asset it was given -- its inventory
///   lookup named a different item, or the slot kept a wearable from before, which is
///   what `SetAppearanceAssets` does when `GetItem` returns null (972-996).
/// * The item not in the slot: whatever [`worn_read`] says about it. The first probe
///   already asked that question and the answer has not changed, so it is not asked
///   twice in two different words.
fn resolved_read(walker: Uuid, worn: &Uploaded, packet: &IncomingPacket) -> Read {
    let Ok(reply) = packet.decode::<AgentWearablesUpdate>() else {
        return worn_read(walker, worn, packet);
    };
    if reply.agent_data.agent_id != walker {
        return Read::Other;
    }
    let Some(layer) = reply
        .wearable_data
        .iter()
        .find(|layer| layer.item_id == worn.item)
    else {
        return worn_read(walker, worn, packet);
    };
    if layer.wearable_type != WORN_SLOT {
        return worn_read(walker, worn, packet);
    }
    if layer.asset_id == worn.asset {
        return Read::Answer;
    }
    if layer.asset_id.is_nil() {
        return Read::Other;
    }
    Read::Wrong(format!(
        "the region stored the item and resolved it to the asset {} and not to {}, which is the \
         one the item's own inventory row carries",
        layer.asset_id, worn.asset
    ))
}

/// The wrong reply for an update that does not carry the item in [`WORN_SLOT`], in
/// either probe's words.
///
/// Both readers hand their listing here, so the two probes cannot drift into
/// describing the same absence two ways: the region that put the item in the wrong
/// slot is told so in the same sentence whichever probe heard it.
///
/// Bounded, because [`first_hour::NOTE_BYTES`] cuts the row's note to 240 bytes
/// and a listing of every layer would be cut inside the first uuid and carry
/// nothing. The slot the step asked about is listed whole up to
/// [`WORN_NOTE_LAYERS`], with the total said beside it so a reader knows what was
/// left out; `AvatarWearable.Add` keeps at most five layers per slot, so three is
/// most of one and the count is the rest.
///
/// The "not in it" branch names the item the step was looking for as well as the
/// listing, which costs one more uuid against the 240 above. It is worth it on both
/// sides of the compare: a row from the reference region and a row from a Rust region
/// can then be read against each other without the reader having to know which item
/// either step asked for, and a listing of a slot holding nothing says only that the
/// region answered and not that it answered about the wrong wearable.
fn not_stored(listed: &[(u8, Uuid, Uuid)], worn: &Uploaded) -> Read {
    let in_wrong_slot = listed
        .iter()
        .find(|(_, item, _)| *item == worn.item)
        .map(|(kind, _, _)| *kind);
    let slot_layers = listed
        .iter()
        .filter(|(kind, _, _)| *kind == WORN_SLOT)
        .take(WORN_NOTE_LAYERS)
        .map(|(_, item, asset)| format!("{item} asset {asset}"))
        .collect::<Vec<_>>();
    Read::Wrong(match in_wrong_slot {
        Some(kind) => format!(
            "the region stored the item in wearable type {kind} and not in the {} it was told to \
             put it in",
            WORN_SLOT
        ),
        None => format!(
            "the region answered what it has stored as worn and the item {} is not in it: {} \
             layers, the {} slot holding [{}]",
            worn.item,
            listed.len(),
            WORN_SLOT,
            slot_layers.join(", ")
        ),
    })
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
    let offered = post_llsd(http, url, &offer(folder, mesh)?).await?;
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
        post_llsd(http, &uploader, &resources()?).await?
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
/// adds `asset_resources` with one instance naming one mesh, because
/// `MeshModelCost` refuses an empty `instance_list` (`MeshCost.cs` 147-153) and,
/// with a mesh named, prices the instance through the arm at 273-278 that reads
/// the asset's own cost instead of the arm at 280-285 that needs no geometry.
/// `inventory_type` is `object` for a mesh and `texture` for a texture: those are
/// the two the reference's own type map recognises (`BunchOfCaps.cs` 699-739) and
/// the two `upload_kind` in `fetch_caps.rs` 2207 reads.
fn offer(folder: Uuid, mesh: bool) -> Result<Llsd, String> {
    let mut request = Llsd::new_map();
    if mesh {
        request.insert("asset_type", "mesh");
        request.insert("inventory_type", "object");
        request.insert("asset_resources", resources()?);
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
    Ok(request)
}

/// The sides of the shape the upload builds: the six faces of the cube the blob
/// in [`resources`]'s `mesh_list` holds.
///
/// `BunchOfCaps.cs` 910 casts `face_list` with no guard and 930 walks it, so an
/// instance without one throws out of the handler; 963 then sizes the texture entry
/// to `face_list.Count`. Six is the count that describes the geometry, and it is the
/// count the box fallback at 925 would have had too, so the two agree on the number
/// and differ only on whether the shape behind it is stored.
///
/// The count that reaches `PrimitiveBaseShape.CreateMesh` is **not** this one once a
/// mesh is named: 918-919 prefers `meshesSides[meshindx]`, which `MeshCost.cs` 222
/// fills with the submesh count of the asset, and one submesh gives one. The six
/// faces are the texture entry's, and 963 sizes that to `face_list.Count`.
const MESH_FACES: usize = 6;

/// The mesh asset format's own ceiling on one compressed block.
///
/// A stored deflate block carries its payload length as an unsigned 16-bit pair, so
/// a block cannot hold more than this. The cube's two blocks are a small fraction of
/// it; the check exists so that a future geometry cannot silently wrap the length and
/// emit a block neither reader can inflate.
const MESH_BLOCK_MAX: usize = u16::MAX as usize;

/// One corner of the cube the upload stores, quantised.
///
/// A mesh asset stores a position as three unsigned 16-bit integers and maps them
/// through the submesh's `PositionDomain` (`Meshmerizer.cs` 266-279). Both ends of
/// the domain are written as `0` and `u16::MAX`, and `MeshCost.cs` 90 fixes the
/// width at six bytes a point, so the quantised value spans the whole domain: the
/// reference's own fixtures pack `0` and `65535` for the same purpose
/// (`tools/jolt-config-oracle/MeshOracle.cs` `Triangle`), and Ferroan's decoder
/// divides by `u16::MAX` rather than by 65536 (`crates/ferroan-physics/src/mesh.rs`
/// 471-480), which is what makes `u16::MAX` land on the domain's upper bound and not
/// short of it.
const MESH_CORNERS: [[u16; 3]; 8] = [
    [0, 0, 0],
    [u16::MAX, 0, 0],
    [u16::MAX, u16::MAX, 0],
    [0, u16::MAX, 0],
    [0, 0, u16::MAX],
    [u16::MAX, 0, u16::MAX],
    [u16::MAX, u16::MAX, u16::MAX],
    [0, u16::MAX, u16::MAX],
];

/// The cube's twelve triangles, wound outward.
///
/// Every face's normal is checked against the cube's centre by
/// `every_face_of_the_uploaded_cube_points_away_from_its_centre`, which decodes the
/// corners out of the packed bytes rather than reading this table, so the winding is
/// witnessed and not asserted. A mesh whose faces point inward is stored, priced and
/// rezzed exactly as happily as one that does not, which is why the check has to be
/// here and not in a viewer.
const MESH_TRIANGLES: [[u16; 3]; 12] = [
    [0, 2, 1],
    [0, 3, 2],
    [4, 5, 6],
    [4, 6, 7],
    [0, 1, 5],
    [0, 5, 4],
    [3, 7, 6],
    [3, 6, 2],
    [1, 2, 6],
    [1, 6, 5],
    [0, 4, 7],
    [0, 7, 3],
];

/// The submesh's `PositionDomain`, as the lower and upper bound.
///
/// The mesher casts both through with no guard (`Meshmerizer.cs` 262-263), so a
/// submesh without them throws, and the convex block's reader falls back to ±0.5 when
/// they are missing (`crates/ferroan-physics/src/mesh.rs` 282-289). Writing the same
/// unit cube into both blocks keeps the geometry and the collision bounds in one
/// space instead of leaving the bounds to a default.
const MESH_DOMAIN: [[f64; 3]; 2] = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];

/// Quantised points as the mesh asset stores them: three little-endian `u16` per
/// point, six bytes per point.
///
/// Little-endian is the reference's own packing (`MeshOracle.cs` `Pack` writes the low
/// byte first) and the width both readers divide by: `MeshCost.cs` 621 and 674 count
/// points as `Length / bytesPerCoord` and `Meshmerizer.cs` 267 and 282 step by six.
fn pack(points: &[[u16; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(points.len() * 6);
    for point in points {
        for axis in point {
            out.extend_from_slice(&axis.to_le_bytes());
        }
    }
    out
}

fn mesh_reals(axis: [f64; 3]) -> Llsd {
    let mut out = Llsd::new_array();
    for value in axis {
        out.push(Llsd::Real(value));
    }
    out
}

/// One block of a mesh asset: the two bytes every reader skips, then the payload as a
/// stored deflate block.
///
/// Both readers open the block past a two-byte header before they inflate:
/// `MeshCost.cs` 588 starts the stream at `offset + 2` for a LOD and 648 reads and
/// discards two bytes for the convex block, and the reference's own fixtures write
/// `0x78 0x9C` there (`MeshOracle.cs` `Compress`, and
/// `crates/ferroan-physics/src/mesh.rs` `zlib_wrap`). The value is never read, so the
/// two bytes are the same here.
///
/// What follows is a deflate stream of one block, type `00` (stored) with `BFINAL`
/// set: the block header byte, the payload length, its complement, and the payload.
/// A stored block is the whole of the stream, so no compression library is needed to
/// write one and the bytes are deterministic — a real deflate output would depend on
/// the encoder's level and version and could not be asserted exactly. What the pinned
/// assembly makes of them is measured and not assumed: `DeflateStream` inflates each
/// block to its payload, and `ModelCost.MeshCost` accepts the asset whole.
/// `docs/found/Q937.md` records those figures and the probe that produced them. The
/// tests beside this file check the shape against `MeshCost.cs`'s own reads and not
/// against the assembly, because the assembly is not a build input.
fn mesh_block(raw: &[u8]) -> Result<Vec<u8>, String> {
    let len = u16::try_from(raw.len()).map_err(|_| {
        format!(
            "the mesh block's {} bytes do not fit the {} a stored deflate block can carry",
            raw.len(),
            MESH_BLOCK_MAX
        )
    })?;
    let mut out = Vec::with_capacity(raw.len() + 7);
    out.extend_from_slice(&[0x78, 0x9C]);
    out.push(0x01);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(raw);
    Ok(out)
}

/// The mesh asset the walk uploads: a unit cube, as the two blocks the reference's
/// pricer requires and nothing else.
///
/// `MeshCost.cs` 433-446 refuses an asset with no `physics_convex` block or a zero
/// sized one, and 459-482 refuses one with no `high_lod` block or a non-positive one,
/// so those two are the whole of what is mandatory. The header is the LLSD binary form
/// of a map from each block's name to its `offset` and `size`, and `:401` takes
/// `start` as the length of the deserialised header, so every offset in it is relative
/// to the end of the header and not to the start of the asset.
///
/// Each block is the reference's own shape: `high_lod` inflates to an **array** of
/// submeshes (`:606` casts it with no guard) and each submesh carries `PositionDomain`,
/// `Position` and `TriangleList` (`:615-624` returns false without the last two);
/// `physics_convex` inflates to a **map** (`:664`) carrying `BoundingVerts`, without
/// which `:671-677` returns false. `HullList` and `Positions` are left out because
/// `:679-692` has that read commented out and nothing on the upload path asks for a
/// hull: the bounding verts are the eight corners, and the convex block's own domain
/// is the same unit cube.
///
/// Two casts in this file's favour sit outside their `try`/`catch` — `:606` and `:664`
/// cast the inflated LLSD and `LLSDStreamHandler.cs` 48-67 has no handler of its own —
/// so a block that inflates to the wrong LLSD shape throws out of the pricer rather
/// than being refused. Getting the array and the map the right way round is therefore
/// not a style point.
fn mesh_asset() -> Result<Vec<u8>, String> {
    let mut domain = Llsd::new_map();
    domain.insert("Min", mesh_reals(MESH_DOMAIN[0]));
    domain.insert("Max", mesh_reals(MESH_DOMAIN[1]));
    let mut submesh = Llsd::new_map();
    submesh.insert("PositionDomain", domain);
    submesh.insert("Position", Llsd::Binary(pack(&MESH_CORNERS)));
    submesh.insert("TriangleList", Llsd::Binary(pack(&MESH_TRIANGLES)));
    let mut submeshes = Llsd::new_array();
    submeshes.push(submesh);
    let high = mesh_block(&ferroan_llsd::to_binary(&submeshes))?;

    let mut convex = Llsd::new_map();
    convex.insert("Min", mesh_reals(MESH_DOMAIN[0]));
    convex.insert("Max", mesh_reals(MESH_DOMAIN[1]));
    convex.insert("BoundingVerts", Llsd::Binary(pack(&MESH_CORNERS)));
    let hull = mesh_block(&ferroan_llsd::to_binary(&convex))?;

    let mut header = Llsd::new_map();
    let mut cursor = 0_i32;
    for (key, payload) in [("high_lod", &high), ("physics_convex", &hull)] {
        let mut block = Llsd::new_map();
        block.insert("offset", cursor);
        let size = i32::try_from(payload.len())
            .map_err(|_| format!("the {key} block is too long to name"))?;
        block.insert("size", size);
        header.insert(key, block);
        cursor = cursor
            .checked_add(size)
            .ok_or_else(|| format!("the {key} block's offset overflowed"))?;
    }
    let mut asset = ferroan_llsd::to_binary(&header);
    asset.extend_from_slice(&high);
    asset.extend_from_slice(&hull);
    Ok(asset)
}

/// One instance naming one mesh and no texture: the model information
/// `MeshModelCost` will price, and the body the pin's upload handler will build from
/// it.
///
/// The six empty faces are not decoration and the offer cannot do without them.
/// `BunchOfCaps.cs` `:910` casts `inner_instance_list["face_list"]` to an `OSDArray`
/// with no guard, so an instance without the key throws out of the handler; `:965-967`
/// read `position` and `rotation` the same unguarded way; and every key *inside* a face
/// goes through `TryGet*` (`:936` to `:961`), so an empty map is a face the handler
/// accepts.
///
/// The `mesh` key is what the instance was missing. `:913` reads it, 916 checks the
/// index against the assets the handler stored from `mesh_list`, and 925 falls back to
/// `PrimitiveBaseShape.CreateBox()` when that lookup yields no shape — so with an empty
/// `mesh_list` and no index a server that stored nothing at all still produced a prim,
/// serialised it at 1085 and could produce the inventory item the step asks for. One
/// binary element in `mesh_list` and `0` on the instance is what makes the stored asset
/// something the step's PASS depends on.
fn resources() -> Result<Llsd, String> {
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
    instance.insert("mesh", Llsd::Integer(0));
    instance.insert("mesh_name", MESH_NAME);
    let mut faces = Llsd::new_array();
    for _ in 0..MESH_FACES {
        faces.push(Llsd::new_map());
    }
    instance.insert("face_list", faces);
    let mut instances = Llsd::new_array();
    instances.push(instance);
    let mut meshes = Llsd::new_array();
    meshes.push(Llsd::Binary(mesh_asset()?));
    let mut block = Llsd::new_map();
    block.insert("instance_list", instances);
    block.insert("texture_list", Llsd::new_array());
    block.insert("mesh_list", meshes);
    block.insert("metric", "m");
    Ok(block)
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
    // (`fetch_caps.rs` 977-984), and the reference answers a fee breakdown where the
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

/// An inventory item the walk wears, beside the asset the region stored on it.
///
/// Two sources, and since Q937 FIX 3 the clothes step has the second one. The
/// shirt step uploads its own and relabels it a wearable, which is why the pair is
/// this shape at all; the clothes step takes the pair the grid seeded before the
/// walk began -- an item the account's own inventory already holds, in the
/// Clothing folder, and an asset built from the pin's own `LLWearable` document.
///
/// Both ids are the region's and neither is drawn, and that is the whole point of the
/// pair. A step that invents an item id asks the region to wear something it has never
/// heard of; the region then has nothing to resolve the asset from --
/// `SetAppearanceAssets` looks the id up at `AvatarFactoryModule.cs` 966 and, when
/// `GetItem` returns null, keeps the wearable already in the slot and leaves the id
/// out of the save's resolution (972-996) -- so no server could ever name back the
/// asset a drawn item would have. A comparison against the resolved pair is only a
/// comparison when the item is real.
///
/// **What the item is, and why the clothes step stopped uploading one.** Its item
/// is a **texture**: [`setup_upload`] posts the harness image and [`exchange`]
/// declares both the inventory and the asset type as texture. No line of the pin
/// this pair feeds reads the type -- `SetAppearanceAssets` takes `baseItem.AssetID`
/// (970) without looking at `AssetType` or `InvType`, `MergeNowWearing` copies the
/// item id and the asset it is given (1402-1405) and `AvatarWearable.Add` stores
/// both, so what the slot makes worn is the slot -- and the region could therefore
/// answer the exact expected pair while the shirt slot pointed at an image. That is
/// the asset half a texture item cannot witness, and it is why the clothes step
/// wears a seeded shirt instead: the pair it compares is a pair of wearable ids.
/// The other route -- offering `inventory_type: "wearable"` and
/// `asset_type: "clothing"` to the capability, which `BunchOfCaps.cs` 720-732 does
/// serve -- is refused by Ferroan at `crates/ferroan-region/src/fetch_caps.rs`
/// 962-965, which would end the step at the offer hop and destroy the measurement
/// the row exists to make. `ADDITEM` through the inventory service needs neither,
/// and the shirt step keeps the upload route because Q976 owns its item.
struct Uploaded {
    /// The inventory item's id, which the region resolves against its own inventory
    /// at `AvatarFactoryModule.cs` 966 and which the 383 names.
    item: Uuid,
    /// The asset id stored on that item, which the same call writes into the slot at
    /// 970 and which the region's own 382 has to name back at the second probe.
    asset: Uuid,
}

/// The set-up [`shirt`] does before its own packet: put the harness's texture through
/// the CAPS the seed named, and hand back the folder it went into and the two LLSD
/// maps the capability answered with. [`knock`]'s clothes step used to make this
/// set-up too, for the item it wore; Q937 FIX 3 gave that step a seeded shirt
/// instead, and this is now the shirt step's alone.
///
/// `what` is the step's own words for the failure, because the shape of the failure is
/// the same in every step that does one and only its subject differs: a capability the
/// seed did not name, a post that errored, and the walk's own wait running out.
///
/// The timeout is [`first_hour::STEP_WAIT`] and its expiry is a [`Knock::Heard`]
/// carrying nothing, which [`super::resolve`] reads as MISSING -- the reason
/// [`upload`] gives, and the set-up is the same two posts the upload steps make.
async fn setup_upload(
    harness: &Harness,
    context: &Context,
    what: &str,
) -> Result<(Uuid, Upload), Knock> {
    let Some(folder) = context.textures else {
        return Err(Knock::Unready(NO_TEXTURES_FOLDER));
    };
    let Some(url) = context.upload_cap.as_deref() else {
        return Err(Knock::Unready(NO_UPLOAD_CAP));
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
            return Err(Knock::Heard(Heard {
                error: Some(format!("{what}: {error}")),
                ..Default::default()
            }));
        }
        Err(_) => {
            // The walk's own wait ran out, and that is MISSING and not a FAIL for
            // the reason [`upload`] gives.
            return Err(Knock::Heard(Heard::default()));
        }
    };
    Ok((folder, upload))
}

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
    let (folder, upload) = match setup_upload(
        harness,
        context,
        "the shirt step could not get an item to edit",
    )
    .await
    {
        Ok(pair) => pair,
        Err(knock) => return knock,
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
    // Both replies come back on the uploading client's own circuit
    // (`AssetXferUploader.cs` 216, 273, 439), so these waits read the walker's alone.
    let uploaded = wait_on(
        owner,
        chat,
        built,
        AssetUploadComplete::ID,
        &upload_read,
        AnswerOn::Owner,
    )
    .await;
    // The id the completion named is carried out of this wait and handed to the 267
    // reader below, which is the only thing that can tell a region that stored the
    // shirt from one that answered the save with the item as the set-up upload left
    // it. A check that the item names *some* asset -- all this step asked until now --
    // passes for the old one.
    let asset = match uploaded.payload {
        Some(asset) => asset,
        None => {
            // The asset did not upload, so the update below would name a transaction
            // whose upload never completed and the pin would hold it rather than
            // answer it (`AssetXferUploader.cs` 366-383). The step ends on the
            // upload's own words, and the row claims no 267 was owed.
            return Knock::Heard(uploaded.heard);
        }
    };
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
            &|packet| created_read(transaction, item, asset, packet),
            AnswerOn::Owner,
        )
        .await
        .into_heard(),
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
/// A refusal is [`AnswerRead::Wrong`] and not [`AnswerRead::Other`]: the region answered this
/// step's own upload, and `CompleteItemUpdate`'s failure path (`AssetXferUploader.cs`
/// 421-433) sends an alert and a bulk update **instead of** a 267, so a wrong answer
/// here is the whole of what the region said.
///
/// The value carried out is the asset's own derived id. This is the reader that
/// makes [`AnswerRead`] exist: the id is on no later packet except the 267 the step waits
/// for next, and [`created_read`] refuses a 267 naming anything else. It cannot be
/// recomputed here -- `LLClientView.cs` 10340 derives it from the packet and the
/// session's secure half -- so a step that dropped it, as this one did until
/// [`AnswerRead`] carried it, had nothing left to compare the 267 against and could only
/// ask that the item name *some* asset.
fn upload_read(packet: &IncomingPacket) -> AnswerRead<Uuid> {
    let Ok(reply) = packet.decode::<AssetUploadComplete>() else {
        return AnswerRead::Wrong("an upload completion the bot could not decode".to_owned());
    };
    let block = &reply.asset_block;
    if !block.success {
        return AnswerRead::Wrong(format!(
            "the region refused the clothing asset of type {} and answered the upload a success \
             of false",
            block.type_
        ));
    }
    if block.uuid.is_nil() {
        return AnswerRead::Wrong(
            "the region completed the asset upload and named no asset".to_owned(),
        );
    }
    if block.type_ != ASSET_TYPE_CLOTHING {
        return AnswerRead::Wrong(format!(
            "the region completed the upload as asset type {} and not the {} it was sent",
            block.type_, ASSET_TYPE_CLOTHING
        ));
    }
    AnswerRead::Answer(block.uuid)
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
/// A 267 under **another** transaction id is [`AnswerRead::Other`] and not a wrong answer:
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
///
/// The asset is matched **exactly** against `uploaded`, the id this transaction's own
/// 334 named, and not merely against nil. The item the step saves is an item the
/// set-up upload already created, and that upload stored its own asset on it; a
/// region that answered a 266 with the item unchanged -- no new asset stored, no
/// `item.AssetID` assigned -- still sends a 267 for the right transaction, naming the
/// right item under the right name with the *old* asset id on it
/// (`CompleteItemUpdate` at `AssetXferUploader.cs` 426-429 takes exactly that path
/// when `ValidateAssets` returns 0, and it does send a bulk update rather than a 267,
/// but a region that stored nothing and still answered the create is the case a
/// nonzero check cannot tell from a save). Only the id the completion carried says
/// which of the two happened, and that id is why [`AnswerRead`] carries a value.
fn created_read(
    transaction: Uuid,
    item: Uuid,
    uploaded: Uuid,
    packet: &IncomingPacket,
) -> AnswerRead {
    let Ok(reply) = packet.decode::<UpdateCreateInventoryItem>() else {
        return AnswerRead::Wrong("an item create the bot could not decode".to_owned());
    };
    if reply.agent_data.transaction_id != transaction {
        return AnswerRead::Other;
    }
    let Some(block) = reply
        .inventory_data
        .iter()
        .find(|block| block.item_id == item)
    else {
        return AnswerRead::Wrong(format!(
            "the region answered the save of {item} under the transaction it named with an item \
             create for none of its items"
        ));
    };
    if block.asset_id.is_nil() {
        return AnswerRead::Wrong(format!(
            "the region answered the save of {item} and named no asset for it"
        ));
    }
    if block.asset_id != uploaded {
        return AnswerRead::Wrong(format!(
            "the region answered the save of {item} and named the asset {} and not {uploaded}, \
             which is the one this transaction's upload completed",
            block.asset_id
        ));
    }
    let name = String::from_utf8_lossy(&block.name);
    let name = name.trim_end_matches('\0');
    if name != SHIRT_NAME_TEXT {
        return AnswerRead::Wrong(format!(
            "the region saved the item under the name {name:?} and not {:?}",
            SHIRT_NAME_TEXT
        ));
    }
    AnswerRead::Answer(())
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

/// One packet's verdict on a wait, with the value it may carry out.
///
/// [`Read`] is the walk's own -- `first_hour.rs` 471-482 -- and three files match on
/// it, so it does not change here. This is the same three-way verdict with a payload
/// attached, for the one reader in the walk that has to hand a value out of a wait
/// and into a later one. The shirt step's 334 names the asset its transaction stored
/// and the 267 it then waits for has to name **that** asset: the pin copies
/// `m_asset.FullID` onto the item (`AssetXferUploader.cs` 434-437) and
/// `SendInventoryItemCreateUpdate` writes the item's `AssetID` into the reply
/// (`LLClientView.cs` 2883-2884), so the completion's id is the only thing tying the
/// two packets to one another and nothing else in either packet carries it.
///
/// [`lifted`] is the way back down: a wait that carries nothing keeps reading a
/// plain [`Read`] and says so at its call site.
#[derive(Debug, PartialEq)]
enum AnswerRead<T = ()> {
    /// The packet answered this step's own question, carrying `T`.
    Answer(T),
    /// The region answered, and answered wrongly. The reason becomes the row's note.
    Wrong(String),
    /// Not this step's business: traffic naming an identity the step is not about.
    Other,
}

/// A plain [`Read`] as an [`AnswerRead`] carrying no value.
fn lifted(read: Read) -> AnswerRead {
    match read {
        Read::Answer => AnswerRead::Answer(()),
        Read::Wrong(reason) => AnswerRead::Wrong(reason),
        Read::Other => AnswerRead::Other,
    }
}

/// A reader as the two waits below take one: a packet in, a verdict out, and `T` the
/// value it may carry. An alias and not decoration -- [`poll_one`] takes it inside an
/// `Option`, which puts the whole `Option<&dyn Fn(&IncomingPacket) -> AnswerRead<T>>`
/// over clippy's `type_complexity` line, and [`wait_on`] spells the same thing once.
///
/// The lifetime is a parameter and not left to the alias's own default. A bare
/// `dyn Fn(..)` through a type alias carries `+ 'static`, which every closure the four
/// call sites pass refuses: they borrow the walker's id, the item, the transaction and
/// the asset id out of the step's own locals, and the wait holds the reader while it
/// holds those borrows. Spelling the lifetime out at each use keeps the elision the
/// anonymous `&dyn Fn(..)` in a parameter position gets anyway.
type Reader<'a, T> = dyn Fn(&IncomingPacket) -> AnswerRead<T> + 'a;

/// What a wait heard: the row's three fields, and the value its reader carried out
/// of the packet that answered.
///
/// [`super::taken_item`] works around [`Heard`] carrying no value with a drive loop
/// of its own; [`wait_on`] is this module's and not the walk's, so it is generic
/// instead and the loop stays one loop. `payload` is `Some` exactly when
/// `heard.answer` is `Some`, which is what lets a caller treat one `match` on it as
/// both "did anything answer" and "what did it name".
struct Waited<T = ()> {
    /// The row, in the shape [`Knock::Heard`] takes.
    heard: Heard,
    /// What the answering packet carried.
    payload: Option<T>,
}

impl<T> Waited<T> {
    /// The row this wait recorded, and any value dropped with it.
    fn into_heard(self) -> Heard {
        self.heard
    }
}

/// Which of the two circuits an answer may arrive on.
///
/// The walker's circuit and the observer's are both driven on every slice either
/// way, and both keep noting their packets into [`Built`]; what this decides is
/// only which circuit's packets the reader is allowed to call an answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AnswerOn {
    /// Only the observer's. A rebroadcast the pin sends to every *other* open
    /// viewer (`SendAppearanceToAllOtherAgents`, `ScenePresence.cs` 4553-4556) is
    /// not a reply on the setter's own circuit, so an appearance arriving there is
    /// not this step's answer and must not be recorded as one.
    Observer,
    /// Only the walker's. `Client_OnRequestWearables` answers the 381 on the
    /// circuit that asked for it — `SendWearables(agentID, sessionID, ...)` at
    /// `AvatarFactoryModule.cs` 1284, with no group send and no all-others call
    /// beside it — so a 382 the region sends to some *other* agent is traffic this
    /// step did not earn and must not be recorded as its answer.
    ///
    /// The shirt step's two waits ride the same rule for a different pair. The pin's
    /// asset uploader answers the client that uploaded, on that client's own circuit:
    /// `AssetXferUploader.StartUpload` sets `ourClient = remoteClient` at
    /// `AssetXferUploader.cs` 216 and writes the 334 to it at 273 and the 267 at 439.
    /// A 267 the region puts on another viewer's circuit is therefore not this save's
    /// answer, however correct its fields.
    ///
    /// This is the mirror image of [`AnswerOn::Observer`], and both directions exist
    /// because the pin's two appearance packets travel the other way: the
    /// rebroadcast goes out to everyone else, the wearables reply comes back to the
    /// agent that asked.
    Owner,
}

/// Drive both circuits for [`first_hour::STEP_WAIT`] and return what they heard.
///
/// [`super::wait_for_answer`] is the walk's own and it reads through
/// [`super::Seek`] and [`super::read_of`], both of which are the circuit answer
/// table's; these steps have a reader each and no entry in that table, so the
/// wait is the shape of [`super::built_local`] — one drive slice at a time, every
/// packet noted into [`Built`] after it is read and never before — over both
/// circuits instead of one.
///
/// `T` is what the reader carries out of the answering packet, and [`AnswerRead`] says
/// how: [`AnswerRead<()>`] through [`lifted`] for a wait whose packet has no value for
/// the caller, [`AnswerRead<Uuid>`] for the shirt step's 334, whose asset id the 267
/// that follows has to name.
async fn wait_on<T>(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    id: MsgId,
    read: &Reader<'_, T>,
    answer_on: AnswerOn,
) -> Waited<T> {
    let deadline = Instant::now() + first_hour::STEP_WAIT;
    let mut waited = Waited {
        heard: Heard::default(),
        payload: None,
    };
    while Instant::now() < deadline {
        // `None` on a circuit `answer_on` excludes drives it and leaves its inbox
        // for the next wait on that circuit, for the reason [`poll_one`] gives.
        let (on_owner, on_chat) = match answer_on {
            AnswerOn::Observer => (None, Some(read)),
            AnswerOn::Owner => (Some(read), None),
        };
        if poll_one(owner, built, id, on_owner, &mut waited).await {
            return waited;
        }
        if poll_one(chat, built, id, on_chat, &mut waited).await {
            return waited;
        }
    }
    waited
}

/// Drive one circuit for one slice and fold what arrived into `waited`. `true` ends
/// the wait: an answer arrived, or the circuit failed. A wrong reply does not end
/// it, so a region that sends a stray packet before the real one still records the
/// real one.
///
/// `read` is `None` on a circuit that [`AnswerOn`] excludes, which is the walker's
/// under [`AnswerOn::Observer`] and the chat circuit's under [`AnswerOn::Owner`].
/// Such a circuit is **driven and then left alone**: its acks, pings and resends
/// run, because a session that is not driven stops being a session, and its inbox
/// is not read, so none of its packets can end the wait as an answer or as a wrong
/// reply.
///
/// Leaving the inbox alone is not the same as dropping it, and the difference is
/// what makes a step with two waits on one circuit testable. A packet drained here
/// is noted and gone, so a wait that follows on this circuit would be waiting for
/// something the wait before it already ate; left here, it is the next wait's. The
/// packet is noted into [`Built`] by that wait, which in [`clothes`] is the same
/// step's next probe and not a later one, and on a circuit no later wait reads the
/// packet simply stays until the session ends.
///
/// `T` is [`wait_on`]'s payload type; a packet that answers stores its value beside
/// the row and nothing else about it is kept.
async fn poll_one<T>(
    session: &mut Session,
    built: &mut Built,
    id: MsgId,
    read: Option<&Reader<'_, T>>,
    waited: &mut Waited<T>,
) -> bool {
    if let Err(error) = session.drive(SLICE).await {
        waited.heard.error.get_or_insert_with(|| error.to_string());
        return true;
    }
    let Some(read) = read else {
        return false;
    };
    while let Some(packet) = session.poll_inbox() {
        built.walker.note(&packet, built.walker.who);
        let found = if packet.id == id {
            read(&packet)
        } else {
            AnswerRead::Other
        };
        // After the read and never before it, for the reason [`super::slice`]
        // gives: filling the set with this packet first would refuse the one thing
        // a later step is waiting for.
        note_known(built, &packet);
        match found {
            AnswerRead::Answer(payload) => {
                waited.heard.answer = Some(name_of(&packet));
                waited.payload = Some(payload);
                return true;
            }
            AnswerRead::Wrong(reason) => {
                waited.heard.wrong.get_or_insert(reason);
            }
            AnswerRead::Other => {}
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
    use ferroan_protocol::msgs::{
        agent_wearables_update, asset_upload_complete, update_create_inventory_item,
    };
    use ferroan_protocol::{build_packet, parse_packet};

    /// One worn layer as the wire names it: the slot, the item id and the asset id.
    /// An alias and not a bare tuple because [`clippy::type_complexity`] refuses the
    /// five-field return it would otherwise appear in.
    type Layer = (u8, Uuid, Uuid);

    /// A document read out of a capture: the bytes a region put on the wire, and the
    /// two ids and the layers those bytes name.
    struct Captured {
        body: Vec<u8>,
        agent: Uuid,
        session: Uuid,
        serial: u32,
        layers: Vec<Layer>,
    }
    use std::net::SocketAddr;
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
    fn wire<M: Msg>(message: &M) -> Vec<u8> {
        wire_at(message, 1)
    }

    /// [`wire`] at a sequence of its own.
    ///
    /// Numbering every packet 1 is right for one and wrong for two. A circuit rejects
    /// a reliable packet whose sequence it has already accepted, as a retransmission
    /// (`circuit.rs` 274-281), and `receive_datagram` drops the datagram then without
    /// a word -- no error, no inbox entry, nothing for a test to see (`session.rs`
    /// 552-558). So two packets built alike cannot both arrive and the second is
    /// silently lost. A region numbers what it sends with the circuit's next sequence
    /// and so does this; the tests that seed one packet per circuit go on using the
    /// default.
    fn wire_at<M: Msg>(message: &M, sequence: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        build_packet(message, sequence, true, false, &[], &mut bytes).unwrap();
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

    /// Hand one message to one circuit before the step runs, so that the datagram is
    /// already waiting in that session's socket when [`wait_on`] drives it and there
    /// is no race between the region and the post.
    ///
    /// Two may be handed to one circuit in the order the step reads them, because
    /// [`poll_one`] returns at the packet that answers and whatever was seeded after
    /// it is still in that session's inbox for the step's second wait. They must be
    /// numbered differently: [`wire_at`] is the reason, and seeding two alike loses
    /// the second one at the circuit's deduplication rather than anywhere the step can
    /// see.
    async fn to_circuit<M: Msg>(sim: &UdpSocket, who: &Session, message: &M) {
        to_circuit_at(sim, who, message, 1).await;
    }

    /// [`to_circuit`] for a step that reads more than one packet off the same circuit,
    /// where `sequence` says which packet in the region's numbering it is.
    async fn to_circuit_at<M: Msg>(sim: &UdpSocket, who: &Session, message: &M, sequence: u32) {
        sim.send_to(&wire_at(message, sequence), who.local_addr().unwrap())
            .await
            .unwrap();
    }

    /// The `AgentWearablesUpdate` a region puts on the wire for one worn set: the
    /// agent it is answering, that agent's session, a serial, and one block per
    /// layer -- item id, asset id and slot, in that order
    /// (`LLClientView.cs` 4552-4582 at Pin10 `7dbaf74dd6`, which writes
    /// `WearableType = (byte)i` from the slot index). The order is the capture's and
    /// not this helper's: [`the_captured_wearables_update_is_reproduced_byte_for_byte`]
    /// compares what it builds against the bytes a reference region sent.
    fn worn_update(
        agent: Uuid,
        session: Uuid,
        serial: u32,
        layers: &[Layer],
    ) -> AgentWearablesUpdate {
        AgentWearablesUpdate {
            agent_data: agent_wearables_update::AgentData {
                agent_id: agent,
                session_id: session,
                serial_num: serial,
            },
            wearable_data: layers
                .iter()
                .map(|(kind, item, asset)| agent_wearables_update::WearableData {
                    item_id: *item,
                    asset_id: *asset,
                    wearable_type: *kind,
                })
                .collect(),
            ..Default::default()
        }
    }

    /// The item the step's tests put on. Not one of the pin's defaults:
    /// `MergeNowWearing` replaces a listed slot with exactly the listed items, so a
    /// slot handed the item it already holds changes nothing and persists nothing
    /// (`AvatarFactoryModule.cs` 1400-1405 and 1408 at Pin10 `7dbaf74dd6`).
    const WORN_ITEM: Uuid = Uuid::from_u128(0x0d0d_0d0d_0000_4000_8000_0000_0000_0001);
    /// The asset the region stores on [`WORN_ITEM`], and the two must stay different
    /// ids, because [`resolved_read`] compares the pair and an item whose asset is
    /// itself would pass a comparison that meant nothing -- the same reason
    /// [`SETUP_ASSET`] and [`SHIRT_ASSET`] were split apart in the shirt step's
    /// fixture.
    const WORN_ASSET: Uuid = Uuid::from_u128(0x0d0d_0d0d_0000_4000_8000_0000_0000_0002);
    /// No asset at all, which is what the reference region reports **before** the
    /// deferred save resolves one: `MergeNowWearing` gives a newly listed item
    /// `UUID.Zero` (`AvatarFactoryModule.cs` 1402-1405 at Pin10 `7dbaf74dd6`) and
    /// `SetAppearanceAssets` replaces it from the inventory when the save runs (921,
    /// 966-970), `m_savetime` five seconds out (`:51`, queued at 1347) against a
    /// 382 that goes out four seconds after its request (`:1279`).
    const NIL_ASSET: Uuid = Uuid::nil();

    /// The wearable the step's tests put on: [`WORN_ITEM`] with [`WORN_ASSET`] stored
    /// on it, which is the shape a real set-up upload leaves the region holding.
    fn worn() -> Uploaded {
        Uploaded {
            item: WORN_ITEM,
            asset: WORN_ASSET,
        }
    }

    /// The pin's six legacy default wearable assets, each beside the slot the pin's
    /// own constant puts it in and the constant's name, transcribed from
    /// `AvatarWearable.cs` at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: the
    /// `DEFAULT_*_ASSET` literals at 79, 82, 85, 88, 91 and 94, paired with `BODY =
    /// 0`, `SKIN = 1`, `HAIR = 2`, `EYES = 3`, `SHIRT = 4`, `PANTS = 5` from 50-55 in
    /// the same file. Listed in slot order, which is not the order the file writes
    /// them in -- it declares body, hair, skin, eyes.
    ///
    /// The assets and not the item ids, because `fixtures/bakes/README.md` 15
    /// rewrites "the account … the session … and each wearable item id `…1000` plus
    /// its order of first appearance" per run and says of the assets that "the asset
    /// ids are the library defaults and stay". A table of item ids, or one that
    /// pinned the layer count, would be pinning the one run the README names and not
    /// the protocol; the asset ids and the slots are what that README leaves alone,
    /// and what `LLClientView.SendWearables` writes on the wire (`LLClientView.cs`
    /// 4573-4575, `WearableType` from the array index and `AssetID` beside it).
    const PIN_DEFAULT_WEARABLES: [(u8, &str, &str); 6] = [
        (0, "BODY", "66c41e39-38f9-f75a-024e-585989bfab73"),
        (1, "SKIN", "77c41e39-38f9-f75a-024e-585989bbabbb"),
        (2, "HAIR", "d342e6c0-b9d2-11dc-95ff-0800200c9a66"),
        (3, "EYES", "4bb6fa4d-1cd2-498a-a84c-95c1a0e745a7"),
        (4, "SHIRT", "00000000-38f9-1111-024e-222222111110"),
        (5, "PANTS", "00000000-38f9-1111-024e-222222111120"),
    ];

    /// The `AgentWearablesUpdate` a C# region at Pin10 put on the wire for an
    /// `AgentWearablesRequest`, read out of a capture and not typed in: one run of
    /// `cargo xtask live run bakes grid` against a reference region at Pin10
    /// `7dbaf74dd6`, whose README records the reply as "the six default wearables
    /// Robust gave the new account, serial 0, reliable and zero-coded".
    const WEARABLES_CAPTURE: &str = include_str!("../../../../fixtures/bakes/bakes.json");

    /// The two lengths a capture's reply has to carry before the offsets the readers
    /// below index are safe to read: [`WORN_HEADER`] bytes of fixed part -- the
    /// agent, the session, the serial and the layer count -- and [`WORN_LAYER`] for
    /// each layer that count names. They are named here and not left as the literals
    /// inside the two functions so that the bound a capture is checked against and
    /// the offset it is read at cannot drift apart.
    const WORN_HEADER: usize = 37;
    const WORN_LAYER: usize = 33;

    /// One captured body, checked against `needed` before any offset is indexed.
    ///
    /// A capture is another scenario's fixture and `fixtures/bakes/README.md`
    /// rewrites its item ids per run, so a later capture can be shorter than the
    /// offsets this module reads. Missing, not hex and short each redden with the key
    /// that carries them, and none of the three reaches an index that reports itself
    /// as out of bounds three frames from the file that caused it.
    fn capture_body(document: &serde_json::Value, key: &str, needed: usize) -> Vec<u8> {
        let text = document
            .get(key)
            .and_then(|entry| entry.get("body"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("the capture carries no {key} body"));
        let body = unhex(text).unwrap_or_else(|error| panic!("the capture's {key} body: {error}"));
        assert!(
            body.len() >= needed,
            "the capture's {key} body carries {} bytes and this module indexes up to {needed}",
            body.len()
        );
        body
    }

    /// The capture's reply: its body bytes and the agent, session, serial and layers
    /// those bytes name, parsed out of the hex rather than assumed.
    ///
    /// The layer count and the slot indices are **not** asserted against literals
    /// here. The capture is another scenario's fixture, its item ids are rewritten
    /// per run (`fixtures/bakes/README.md`: account creation copies the default
    /// outfit into new inventory items), and a test that pinned six would be
    /// pinning that run and not the protocol. What *is* bounded is the capture's own
    /// length: [`capture_body`] takes the fixed part, and the assert inside the loop
    /// takes the rest, so a count byte naming more layers than the body holds
    /// reddens on the layer it runs out at rather than past the end of it.
    fn captured_worn() -> Captured {
        let document: serde_json::Value = serde_json::from_str(WEARABLES_CAPTURE).unwrap();
        let body = capture_body(&document, "wearables", WORN_HEADER);
        let count = usize::from(body[36]);
        let layers = (0..count)
            .map(|index| {
                let at = WORN_HEADER + index * WORN_LAYER;
                assert!(
                    body.len() >= at + WORN_LAYER,
                    "the capture's reply names {count} worn layers and carries {} bytes, \
                     which runs out at layer {index}",
                    body.len()
                );
                (
                    body[at + 32],
                    Uuid::from_bytes(body[at..at + 16].try_into().unwrap()),
                    Uuid::from_bytes(body[at + 16..at + 32].try_into().unwrap()),
                )
            })
            .collect();
        Captured {
            agent: Uuid::from_bytes(body[0..16].try_into().unwrap()),
            session: Uuid::from_bytes(body[16..32].try_into().unwrap()),
            serial: u32::from_be_bytes(body[32..36].try_into().unwrap()),
            layers,
            body,
        }
    }

    /// The capture's request: its body bytes and the two ids they carry. The
    /// [`Captured`] shape is borrowed and not meant -- a request has no serial and no
    /// layers, and both fields are empty here because nothing reads them. Thirty-two
    /// bytes are indexed, the agent and the session, and [`capture_body`] takes that
    /// bound on the way in.
    fn captured_request() -> Captured {
        let document: serde_json::Value = serde_json::from_str(WEARABLES_CAPTURE).unwrap();
        let body = capture_body(&document, "wearables_request", 32);
        Captured {
            agent: Uuid::from_bytes(body[0..16].try_into().unwrap()),
            session: Uuid::from_bytes(body[16..32].try_into().unwrap()),
            serial: 0,
            layers: Vec::new(),
            body,
        }
    }

    /// Take the [`Knock`] of a step that ran its own wait, and panic on any of the
    /// four that mean it did not.
    fn unwrap_heard(knock: Knock) -> Heard {
        match knock {
            Knock::Heard(heard) | Knock::Fetched(heard) => heard,
            // `Knock` derives no `Debug`, so the other four arms are named together
            // rather than printed. Every one of them is a post that did not go out or
            // a step that did not run, and neither can come from a session that
            // connected and was answered by nothing.
            Knock::Sent(_) | Knock::Untried(_) | Knock::Unready(_) | Knock::Refused(_) => {
                panic!("the step did not run its own wait")
            }
        }
    }

    /// The four ways [`clothes`] can fail to be answered on its first hop, and the
    /// one way it must be.
    ///
    /// Each negative is a region that did send an `AvatarAppearance` and would have
    /// been recorded as PASS before the three conditions were checked: one on the
    /// setter's own circuit, which the pin never sends to (`ScenePresence.cs`
    /// 4553-4554); one from an agent that is not the walker; one carrying the stored
    /// conversion without the parameters that were posted; and the same last one again
    /// on the setter's own circuit, which is the sub-case that witnesses
    /// [`AnswerOn::Observer`] and says why below. All four return at the first wait, so
    /// the two probes leave every one of them alone, and the positive control is the
    /// only sub-case that carries all three hops.
    ///
    /// Every negative waits [`first_hour::STEP_WAIT`] out, because a wrong reply
    /// and traffic in flight both leave the wait running by design, and the
    /// assertions therefore read `answer` as well as `error`: a circuit that failed
    /// would end a wait early and could otherwise pass a negative for the wrong
    /// reason.
    #[tokio::test]
    async fn clothes_reads_only_the_observers_rebroadcast_of_the_walker() {
        // The positive control, all three hops. The pin's rebroadcast on the other
        // viewer's circuit, from the walker, with the posted parameters; and then the
        // region's two answers to the two wearables requests -- the first naming the
        // item with no asset beside it, which is what `MergeNowWearing` leaves there
        // (`AvatarFactoryModule.cs` 1402-1405 at Pin10 `7dbaf74dd6`), and the second
        // naming the item with the asset the walk's own upload stored, which is what
        // `SetAppearanceAssets` writes at 970 when the deferred save runs.
        //
        // Each packet is on the circuit the step reads it on and in the order the step
        // reads them: [`poll_one`] returns at the packet that answers, so whatever was
        // seeded after it is still in that session's inbox for the wait that follows.
        // The two updates are on the walker's circuit, which the appearance wait does
        // not read -- and which that wait therefore drives and leaves alone rather
        // than drains, which is what lets them reach the probe that asks for them, for
        // the reason [`poll_one`] gives.
        //
        // They are numbered 1 and 2 because a circuit deduplicates a reliable
        // packet's sequence and drops the datagram it has already seen, which for two
        // alike would lose this control's second hop at the socket and leave it
        // reading as a step the region never answered.
        let (mut owner, mut chat, sim_owner, sim_chat) = two_viewers().await;
        to_circuit_at(
            &sim_chat,
            &chat,
            &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS),
            1,
        )
        .await;
        to_circuit_at(
            &sim_owner,
            &owner,
            &worn_update(
                ORACLE_AGENT,
                ORACLE_SESSION,
                1,
                &[(WORN_SLOT, WORN_ITEM, NIL_ASSET)],
            ),
            1,
        )
        .await;
        to_circuit_at(
            &sim_owner,
            &owner,
            &worn_update(
                ORACLE_AGENT,
                ORACLE_SESSION,
                2,
                &[(WORN_SLOT, WORN_ITEM, WORN_ASSET)],
            ),
            2,
        )
        .await;
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &worn()).await);
        assert_eq!(
            heard.answer.as_deref(),
            Some("AgentWearablesUpdate"),
            "the region's stored set did not answer the step"
        );
        assert_eq!(heard.error, None, "the positive control's circuit failed");
        // That the look came first is witnessed by the assertion above and not by a
        // second one: the step returns the appearance's own words when the
        // rebroadcast does not come, and those name `AvatarAppearance`.
        //
        // That the **second** probe is what answered is not witnessed here, and cannot
        // be: both probes answer with the same packet name, and a step that asked once
        // would pass this control on the first update alone. What witnesses it is
        // `the_second_probe_is_the_one_that_compares_the_pair` below, which seeds a
        // first update the lenient reader answers and a second one the strict reader
        // refuses.

        // An appearance on the setter's own circuit is not an answer, however right
        // its entry, sender and parameters are. The review's own case, and it stays;
        // it is no longer what witnesses [`AnswerOn::Observer`], which is the sub-case
        // below.
        let (mut owner, mut chat, sim_owner, _sim_chat) = two_viewers().await;
        to_circuit(
            &sim_owner,
            &owner,
            &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS),
        )
        .await;
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &worn()).await);
        assert_eq!(
            heard.answer, None,
            "an appearance on the setter's own circuit was recorded as the answer"
        );
        assert_eq!(heard.error, None);

        // The same circuit carrying an appearance that **would** be a wrong reply if it
        // were read, and this is the sub-case that witnesses [`AnswerOn::Observer`].
        // The one above cannot, and the mutation battery of 31 December 2026 measured
        // it: a first wait that read both circuits left that sub-case green. A **right**
        // appearance on the setter's circuit ends the first wait with an answer, and an
        // answer is not `None`, so the step goes on to the second wait and returns
        // *its* words -- which hear nothing on a circuit nothing was seeded on, and are
        // all `None` exactly as the guarded path's are. A **wrong** one does not end the
        // wait, so `answer` stays `None`, the step takes its early exit and returns the
        // first wait's own [`Heard`] -- which carries the `wrong`. A wrong reply is
        // therefore the one thing on a circuit this step must not read that a reader of
        // the returned words can see.
        let (mut owner, mut chat, sim_owner, _sim_chat) = two_viewers().await;
        to_circuit(&sim_owner, &owner, &rebroadcast(ORACLE_AGENT, &[])).await;
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &worn()).await);
        assert_eq!(
            heard.answer, None,
            "an appearance on the setter's own circuit was recorded as the answer"
        );
        assert_eq!(
            heard.wrong, None,
            "the setter's own circuit was read, and an appearance arriving there is not \
             this step's answer however wrong it is"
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
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &worn()).await);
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
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &worn()).await);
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

    /// Q970's relogin step at 39 compares the look the **new** session is sent on
    /// arrival against the look the `change-clothes` step proved the region kept, and
    /// [`Built::look`] is how it is handed over.
    ///
    /// Two sub-cases and they are [`clothes`]'s two branches: the rebroadcast answers,
    /// so the step runs on to the wearables and hands the parameters over; and the
    /// rebroadcast does not answer, so the step ends on the appearance wait's own words
    /// and hands nothing over, because a region that never rebroadcast never proved it
    /// stored anything. Both directions matter and neither is visible from the relogin
    /// side: a step that set the field on both branches would leave that step comparing
    /// the new session's arrival look against parameters nobody on either circuit ever
    /// saw, and a step that set it on neither would leave every comparison skipped --
    /// silently, which is why this is a test and not a comment.
    ///
    /// The expectation is [`VISUAL_PARAMS`] and not a literal spelled out again, because
    /// [`params_read`] answers on the posted conversion carrying that constant and on
    /// nothing else: the parameters the region answered with **are** the constant, and a
    /// second copy of `[9, 8, 7]` here would be a fixture rather than a witness of the
    /// hand-over.
    #[tokio::test]
    async fn the_clothes_step_hands_q970_the_look_the_region_kept() {
        // Seeded the way the positive control above seeds its three hops, because the
        // step has to reach the branch that hands the look over and that branch is
        // reached only by an answered rebroadcast followed by an answered first probe.
        let (mut owner, mut chat, sim_owner, sim_chat) = two_viewers().await;
        to_circuit_at(
            &sim_chat,
            &chat,
            &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS),
            1,
        )
        .await;
        to_circuit_at(
            &sim_owner,
            &owner,
            &worn_update(
                ORACLE_AGENT,
                ORACLE_SESSION,
                1,
                &[(WORN_SLOT, WORN_ITEM, NIL_ASSET)],
            ),
            1,
        )
        .await;
        to_circuit_at(
            &sim_owner,
            &owner,
            &worn_update(
                ORACLE_AGENT,
                ORACLE_SESSION,
                2,
                &[(WORN_SLOT, WORN_ITEM, WORN_ASSET)],
            ),
            2,
        )
        .await;
        let mut built = Built::default();
        let heard = unwrap_heard(clothes(&mut owner, &mut chat, &mut built, &worn()).await);
        assert_eq!(
            heard.answer.as_deref(),
            Some("AgentWearablesUpdate"),
            "the step did not reach the branch that hands the look over"
        );
        assert_eq!(
            built.look.as_deref(),
            Some(VISUAL_PARAMS.as_slice()),
            "the region proved it stored the posted look and [`Built::look`] was left empty, so \
             the relogin step's comparison of looks is skipped on every run"
        );

        // No rebroadcast at all, so the step ends above the assignment. This sub-case
        // costs [`first_hour::STEP_WAIT`] like the other negatives in this file do.
        let (mut owner, mut chat, _sim_owner, _sim_chat) = two_viewers().await;
        let mut built = Built::default();
        let heard = unwrap_heard(clothes(&mut owner, &mut chat, &mut built, &worn()).await);
        assert_eq!(
            heard.answer, None,
            "a region that never rebroadcast answered the step"
        );
        assert_eq!(
            built.look, None,
            "a step whose rebroadcast never answered handed over a look nobody on either \
             circuit ever saw"
        );
    }

    /// A rebroadcast on its own is a look the region stored and nothing more, and
    /// the step no longer records it as its answer.
    ///
    /// This is the review's complaint against the row as it stood. The step posted a
    /// bake, waited for the region to send the conversion back, and said PASS -- on a
    /// region that had put nothing on, because a bake is stored and rebroadcast
    /// whether or not anything was worn. The 383 goes out first now and the region's
    /// stored set is what answers, so a region that rebroadcast the look and then
    /// left the wearables request unanswered has answered neither half of the
    /// step's claim, and [`super::resolve`] turns that into MISSING rather than
    /// PASS.
    ///
    /// MISSING and not FAIL, and all three of [`Heard`]'s fields are asserted
    /// because the other two would be a different fact about the server: a wrong
    /// reply says the region answered and not with what was asked for, and a circuit
    /// failure says the bot broke.
    #[tokio::test]
    async fn a_rebroadcast_alone_is_not_an_answer_to_the_step() {
        let (mut owner, mut chat, _sim_owner, sim_chat) = two_viewers().await;
        to_circuit(&sim_chat, &chat, &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS)).await;
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &worn()).await);
        assert_eq!(
            heard.answer, None,
            "the rebroadcast was recorded as the step's answer"
        );
        assert_eq!(
            heard.wrong, None,
            "a stored look is not a wrong reply to the wearables query"
        );
        assert_eq!(heard.error, None);
    }

    /// [`resolved_read`]'s four outcomes, and the one that is not a verdict.
    ///
    /// The strict reader is the substance of the review's FIX 3, and it is cheap to
    /// test directly: every end-to-end sub-case that reaches one costs
    /// [`first_hour::STEP_WAIT`], because a wrong reply does not end a wait by design,
    /// and this test costs nothing and names the case each of them would otherwise
    /// have to be built to reach.
    #[test]
    fn the_resolved_read_answers_only_the_pair_the_walk_uploaded() {
        let read = |layers: &[Layer]| {
            let packet = datagram(&worn_update(ORACLE_AGENT, ORACLE_SESSION, 1, layers));
            resolved_read(ORACLE_AGENT, &worn(), &packet)
        };
        // The pair matches: the region stored the item and resolved it to the asset
        // the walk's own upload stored. This is the only case that answers.
        assert!(matches!(
            read(&[(WORN_SLOT, WORN_ITEM, WORN_ASSET)]),
            Read::Answer
        ));
        // The item is there and the asset is not, which is what `MergeNowWearing`
        // leaves behind at `AvatarFactoryModule.cs` 1402-1405 and what a region whose
        // save has not run yet reports. A silence rather than a fault: the wait runs
        // out and the row is MISSING.
        assert!(matches!(
            read(&[(WORN_SLOT, WORN_ITEM, NIL_ASSET)]),
            Read::Other
        ));
        // The item is there and the asset is somebody else's: the region resolved, and
        // not to what it was given. Both ids go into the note, because a reader
        // comparing the two servers has to see which asset each named.
        let other = Uuid::from_u128(77);
        assert_ne!(other, WORN_ASSET, "this case proves nothing");
        let Read::Wrong(reason) = read(&[(WORN_SLOT, WORN_ITEM, other)]) else {
            panic!("a reply that resolved to a different asset was not a wrong reply");
        };
        assert!(
            reason.contains(&other.to_string()) && reason.contains(&WORN_ASSET.to_string()),
            "the reason does not name both assets: {reason}"
        );
        // The item in another slot, and the item not in the slot at all: both are the
        // first probe's question, so both get the first probe's words rather than a
        // second wording of the same absence.
        for layers in [
            [(0u8, WORN_ITEM, WORN_ASSET)],
            [(WORN_SLOT, Uuid::from_u128(5), WORN_ASSET)],
        ] {
            let strict = read(&layers);
            let packet = datagram(&worn_update(ORACLE_AGENT, ORACLE_SESSION, 1, &layers));
            let lenient = worn_read(ORACLE_AGENT, &worn(), &packet);
            let (Read::Wrong(strict), Read::Wrong(lenient)) = (strict, lenient) else {
                panic!(
                    "the item not in {} was not described the same way by both probes",
                    WORN_SLOT
                );
            };
            assert_eq!(
                strict, lenient,
                "the two probes describe one absence in two words"
            );
        }
        // Somebody else's set, the right item and all, is traffic in flight.
        let packet = datagram(&worn_update(
            Uuid::from_u128(9),
            ORACLE_SESSION,
            1,
            &[(WORN_SLOT, WORN_ITEM, WORN_ASSET)],
        ));
        assert!(matches!(
            resolved_read(ORACLE_AGENT, &worn(), &packet),
            Read::Other
        ));
    }

    /// The second probe is the one that compares the pair, and the first one is the
    /// one that has to be answered on the wearer's own circuit.
    ///
    /// Three sub-cases, each a region the step used to pass or could not tell apart,
    /// and each seeded the way the positive control seeds its three hops: the
    /// rebroadcast on the observer's circuit at sequence 1, and the wearables updates
    /// behind it. The first two put both updates on the walker's circuit, which is
    /// where the pin sends them (`AvatarFactoryModule.cs` 1284, `SendWearables` to the
    /// requesting `client` and nobody else); the third puts the update on the
    /// **observer's** circuit, correctly addressed to the walker, which is the reply
    /// the pin would never send there.
    ///
    /// Every sub-case waits [`first_hour::STEP_WAIT`] out at its last probe, because a
    /// wrong reply and a silence both leave a wait running by design, so `answer` is
    /// asserted beside `wrong` and `error`.
    #[tokio::test]
    async fn the_second_probe_is_the_one_that_compares_the_pair() {
        // A region that answered the item and never resolved the asset beside it. The
        // first probe passes on the item alone, so a step that asked once would record
        // PASS here; the second probe hears the same nil asset and keeps waiting, and
        // the row is MISSING and not a wrong answer.
        let (mut owner, mut chat, sim_owner, sim_chat) = two_viewers().await;
        to_circuit_at(
            &sim_chat,
            &chat,
            &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS),
            1,
        )
        .await;
        for sequence in [1, 2] {
            to_circuit_at(
                &sim_owner,
                &owner,
                &worn_update(
                    ORACLE_AGENT,
                    ORACLE_SESSION,
                    sequence,
                    &[(WORN_SLOT, WORN_ITEM, NIL_ASSET)],
                ),
                sequence,
            )
            .await;
        }
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &worn()).await);
        assert_eq!(
            heard.answer, None,
            "a region that never resolved the asset answered the step"
        );
        assert_eq!(
            heard.wrong, None,
            "an unresolved asset is the region's own two-second delay and not a wrong reply"
        );
        assert_eq!(heard.error, None);

        // A region that resolved the item to a different asset. The pair does not
        // match, and the note has to carry both ids or the comparison cannot be read.
        let (mut owner, mut chat, sim_owner, sim_chat) = two_viewers().await;
        to_circuit_at(
            &sim_chat,
            &chat,
            &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS),
            1,
        )
        .await;
        to_circuit_at(
            &sim_owner,
            &owner,
            &worn_update(
                ORACLE_AGENT,
                ORACLE_SESSION,
                1,
                &[(WORN_SLOT, WORN_ITEM, NIL_ASSET)],
            ),
            1,
        )
        .await;
        to_circuit_at(
            &sim_owner,
            &owner,
            &worn_update(
                ORACLE_AGENT,
                ORACLE_SESSION,
                2,
                &[(WORN_SLOT, WORN_ITEM, Uuid::from_u128(77))],
            ),
            2,
        )
        .await;
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &worn()).await);
        assert_eq!(
            heard.answer, None,
            "a region that resolved the item to another asset answered the step"
        );
        let wrong = heard.wrong.unwrap_or_else(|| {
            panic!("a region that resolved the item to another asset was not told so")
        });
        assert!(
            wrong.contains(&Uuid::from_u128(77).to_string())
                && wrong.contains(&WORN_ASSET.to_string()),
            "the note does not name both assets: {wrong}"
        );
        assert_eq!(heard.error, None);

        // A wearables reply the pin would not send: addressed to the walker and
        // delivered to the **observer**. [`AnswerOn::Owner`] keeps the observer's
        // circuit out of both probes, so the step hears nothing and is MISSING. With
        // the probes reading either circuit -- which is what they did before -- this
        // sub-case answers PASS on a packet the reference region never puts there.
        let (mut owner, mut chat, _sim_owner, sim_chat) = two_viewers().await;
        to_circuit_at(
            &sim_chat,
            &chat,
            &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS),
            1,
        )
        .await;
        to_circuit_at(
            &sim_chat,
            &chat,
            &worn_update(
                ORACLE_AGENT,
                ORACLE_SESSION,
                2,
                &[(WORN_SLOT, WORN_ITEM, WORN_ASSET)],
            ),
            2,
        )
        .await;
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &worn()).await);
        assert_eq!(
            heard.answer, None,
            "a wearables reply on a circuit the region does not send it on answered the step"
        );
        assert_eq!(heard.wrong, None);
        assert_eq!(heard.error, None);
    }

    /// The captured `AgentWearablesUpdate` is a reply to a wearables request, and
    /// the bytes this module builds for the same document are those bytes.
    ///
    /// AGENTS.md §6 asks for a wire format to be checked against bytes captured from
    /// the C# server and not against a round trip of this crate's own encoder and
    /// decoder, so the capture's body is parsed out of `fixtures/bakes/bakes.json`
    /// and the message is built back from what was parsed. The comparison is on the
    /// **decoded** body and not on the datagram: the capture stores the raw document
    /// a region sent, and [`wire`] frames it zero-coded, so the two agree only after
    /// [`parse_packet`] has decoded the datagram back. What the equality witnesses is
    /// the block order the pin writes at `LLClientView.cs` 4552-4582 -- item, asset,
    /// slot -- the serial's width and the slot indices in non-decreasing order, none
    /// of which a struct built here could say about itself.
    #[test]
    fn the_captured_wearables_update_is_reproduced_byte_for_byte() {
        let captured = captured_worn();
        assert!(
            !captured.layers.is_empty(),
            "the capture names no worn layer, so nothing is witnessed by the test below"
        );
        let packet = parse_packet(&wire(&worn_update(
            captured.agent,
            captured.session,
            captured.serial,
            &captured.layers,
        )))
        .unwrap();
        assert_eq!(packet.id, AgentWearablesUpdate::ID);
        assert!(
            packet.body == captured.body,
            "the encoder did not reproduce the captured reply: {} bytes decoded, {} captured",
            packet.body.len(),
            captured.body.len()
        );
        let slots = captured
            .layers
            .iter()
            .map(|(slot, _, _)| *slot)
            .collect::<Vec<u8>>();
        assert!(
            slots.windows(2).all(|pair| pair[0] <= pair[1]),
            "the capture's slots are out of order: {slots:?}"
        );
        assert!(
            captured
                .layers
                .iter()
                .any(|(slot, _, _)| *slot == WORN_SLOT),
            "the capture names no layer in the slot the step asks about"
        );
    }

    /// [`WORN_SLOT`] is the pin's shirt slot and not this module's own figure.
    ///
    /// The step's whole new claim is that the region kept the item in the shirt
    /// slot, and [`worn_read`] asks for the slot the step named, so a region that
    /// stored the item anywhere else still answers `Read::Answer` and the
    /// comparison the row reports never happens. The assertion the byte-for-byte
    /// test above closes with cannot see that: the capture carries a layer in
    /// every slot from 0 to 5, so "some layer sits in `WORN_SLOT`" holds at any
    /// of them and reddens at none. What does see it is the capture's own
    /// labelled shirt layer.
    ///
    /// Each of the pin's six default asset literals sits in the capture at
    /// exactly the slot the pin's enumeration names for it, and the one the pin
    /// calls `DEFAULT_SHIRT_ASSET` is the layer at `WORN_SLOT` and the only layer
    /// carrying it. Expected values come from the C# reference at the pin -- the
    /// six literals and their six slot constants, `AvatarWearable.cs` 50-55, 79,
    /// 82, 85, 88, 91 and 94, transcribed into [`PIN_DEFAULT_WEARABLES`] -- and
    /// the actual bytes from the captured file, a C# region's own
    /// `AgentWearablesUpdate` at Pin10 (`fixtures/bakes/README.md` 3, 7 and 15).
    /// Set `WORN_SLOT` to 5 and this reddens on the shirt's own asset, which is
    /// the hole the review named.
    #[test]
    fn the_capture_puts_the_pin_s_shirt_asset_in_the_slot_this_step_asks_about() {
        let captured = captured_worn();
        let held_at = |slot: u8| captured.layers.iter().find(|(own, _, _)| *own == slot);
        for (slot, name, asset) in PIN_DEFAULT_WEARABLES {
            let expected = Uuid::parse_str(asset)
                .unwrap_or_else(|error| panic!("the pin's {name} asset: {error}"));
            let (_, item, own_asset) = held_at(slot)
                .unwrap_or_else(|| panic!("the capture carries no layer in slot {slot}"));
            assert_eq!(
                *own_asset, expected,
                "the capture holds {own_asset} in slot {slot}, the pin's {name} default is \
                 {asset}, and the item the region seated there is {item}"
            );
        }
        let shirt = PIN_DEFAULT_WEARABLES
            .iter()
            .find(|(_, name, _)| *name == "SHIRT")
            .unwrap_or_else(|| panic!("the table carries no SHIRT row"))
            .2;
        let holders = captured
            .layers
            .iter()
            .filter(|(_, _, asset)| asset.to_string() == shirt)
            .count();
        assert_eq!(
            holders, 1,
            "the pin's DEFAULT_SHIRT_ASSET, {shirt}, appears in {holders} of the capture's layers"
        );
        let held = held_at(WORN_SLOT)
            .unwrap_or_else(|| panic!("the capture carries no layer in slot {WORN_SLOT}"));
        assert_eq!(
            held.2.to_string(),
            shirt.to_string(),
            "WORN_SLOT is {WORN_SLOT} and the layer there holds asset {}, but the pin's \
             DEFAULT_SHIRT_ASSET is {shirt}: the step would post into another slot and \
             still record the comparison it claims",
            held.2
        );
    }

    /// [`worn_read`] against the captured document: the login set is a wrong reply,
    /// the same document with the asked-about slot's item rewritten answers, and
    /// neither of those depends on the asset id.
    ///
    /// The one edit made to the capture is the edit the pin makes.
    /// `MergeNowWearing` replaces a listed slot with exactly the listed items and
    /// leaves every other slot alone (`AvatarFactoryModule.cs` 1400-1405 at Pin10
    /// `7dbaf74dd6`), so the document a region answers with after a change of clothes
    /// is the capture's with one block's item id rewritten. That is the answer this
    /// step is looking for, and the capture unedited is the answer Ferroan gives at
    /// this commit -- the set it seated at login -- which is why the row is a FAIL and
    /// not a MISSING and why no `gaps.txt` line can list it.
    #[test]
    fn the_worn_read_answers_the_captured_set_only_once_it_names_the_item() {
        let captured = captured_worn();
        let Captured {
            agent,
            session,
            serial,
            layers,
            ..
        } = captured;
        let read = |layers: &[Layer], worn: &Uploaded| {
            let packet = datagram(&worn_update(agent, session, serial, layers));
            worn_read(agent, worn, &packet)
        };
        // As captured: the region answered, and what it answered with is the set it
        // seated at login.
        let Read::Wrong(reason) = read(&layers, &worn()) else {
            panic!("the captured login set was not a wrong reply");
        };
        // The reason carries the set the region listed, because [`Read::Answer`]
        // carries no words and the stored ids have to land on the red row: this is
        // the half of Q922's comparison a single walk reaches.
        let held = layers
            .iter()
            .find(|(slot, _, _)| *slot == WORN_SLOT)
            .unwrap();
        assert!(
            reason.contains(&held.1.to_string()),
            "the reason does not name the item the region stored in the asked-about slot: {reason}"
        );
        assert!(
            reason.contains(&held.2.to_string()),
            "the reason does not name the asset the region stored with it: {reason}"
        );
        assert!(
            reason.contains(&format!("{} layers", layers.len())),
            "the reason does not say how many layers the region listed: {reason}"
        );

        // The same document with the asked-about slot's item rewritten, which is what
        // the pin's merge leaves behind.
        let merged = |item: Uuid, asset: Uuid| {
            layers
                .iter()
                .map(|(slot, own, own_asset)| {
                    if *slot == WORN_SLOT {
                        (WORN_SLOT, item, asset)
                    } else {
                        (*slot, *own, *own_asset)
                    }
                })
                .collect::<Vec<Layer>>()
        };
        assert!(matches!(
            read(&merged(WORN_ITEM, held.2), &worn()),
            Read::Answer
        ));
        // And with no asset at all, which is what the region reports at the
        // four-second reply: `MergeNowWearing` gives a newly listed item `UUID.Zero`
        // and `SetAppearanceAssets` resolves it from the inventory at the deferred
        // save, one second later. A reader that required an asset would refuse the
        // reference region's own answer.
        assert!(matches!(
            read(&merged(WORN_ITEM, NIL_ASSET), &worn()),
            Read::Answer
        ));
        // Somebody else's set, the right item and all, is traffic in flight: the walk
        // drives both circuits while this one waits.
        let packet = datagram(&worn_update(Uuid::from_u128(9), session, serial, &layers));
        assert!(matches!(worn_read(agent, &worn(), &packet), Read::Other));
    }

    /// Four layers in the asked-about slot, so that [`WORN_NOTE_LAYERS`] is
    /// exercised: a note listing all of them would be cut by
    /// [`first_hour::NOTE_BYTES`] inside the first uuid and carry nothing.
    const CROWDED_SLOT: [Layer; 4] = [
        (WORN_SLOT, Uuid::from_u128(11), Uuid::from_u128(12)),
        (WORN_SLOT, Uuid::from_u128(13), Uuid::from_u128(14)),
        (WORN_SLOT, Uuid::from_u128(15), Uuid::from_u128(16)),
        (WORN_SLOT, Uuid::from_u128(17), Uuid::from_u128(18)),
    ];

    /// The two wrong replies a region can give, and the bound on what the second one
    /// lists.
    #[test]
    fn the_worn_read_bounds_what_a_wrong_reply_lists() {
        let read = |layers: &[Layer]| {
            let packet = datagram(&worn_update(ORACLE_AGENT, ORACLE_SESSION, 1, layers));
            worn_read(ORACLE_AGENT, &worn(), &packet)
        };
        // The region stored the item and put it in another slot, which is a different
        // fault from not storing it and says so by naming the slot.
        let Read::Wrong(reason) = read(&[(0, WORN_ITEM, Uuid::from_u128(11))]) else {
            panic!("an item stored in another slot was not a wrong reply");
        };
        assert!(
            reason.contains("wearable type 0"),
            "the reason does not name the slot the item went into: {reason}"
        );
        // Four layers in the asked-about slot: the first
        // [`WORN_NOTE_LAYERS`] are listed and the count says how many there were, so
        // the cut is visible rather than silent.
        let Read::Wrong(reason) = read(&CROWDED_SLOT) else {
            panic!("a crowded slot was not a wrong reply");
        };
        assert!(
            reason.contains(&Uuid::from_u128(11).to_string())
                && reason.contains(&Uuid::from_u128(15).to_string()),
            "the reason did not list the layers up to the bound: {reason}"
        );
        assert!(
            !reason.contains(&Uuid::from_u128(17).to_string()),
            "the reason listed a layer past the bound: {reason}"
        );
        assert!(
            reason.contains(&format!("{} layers", CROWDED_SLOT.len())),
            "the reason does not say how many layers there were: {reason}"
        );
    }

    /// The 383 and the 381 this step posts, against the oracle's own recorded
    /// datagrams and against the capture.
    ///
    /// Every comparison here is on a **decoded** body, for the reason the capture
    /// test gives: [`wire`] frames zero-coded and a datagram's coded length says
    /// nothing about the document inside it. The 383 has no capture -- it is
    /// viewer-to-sim and the bakes run sends no wearing -- so the witness for its
    /// shape is `fixtures/oracle/packet/AgentIsNowWearing.bin`, the datagram the
    /// script oracle records for this message, and the fact it witnesses is the one
    /// [`worn_read`] is built around: the body is thirty-two bytes of ids, a count,
    /// an item id and a slot, **and no asset id**. The pin's template has no such
    /// field (`message_template.msg` 8333-8341) and `LLClientView.cs` 9364-9381 reads
    /// `WearableData[i].ItemID` and `.WearableType` and nothing else.
    ///
    /// The 381 is unencoded (`message_template.msg` 8293-8305) and is compared
    /// byte for byte against the `AgentWearablesRequest` a viewer really sent in the
    /// bakes capture.
    #[test]
    fn the_two_probes_are_the_protocol_fixtures_shape() {
        let wearing = include_bytes!("../../../../fixtures/oracle/packet/AgentIsNowWearing.bin");
        let fixture = parse_packet(wearing).unwrap();
        assert_eq!(fixture.id, AgentIsNowWearing::ID);

        let post = datagram(&now_wearing(ORACLE_AGENT, ORACLE_SESSION, WORN_ITEM));
        // The oracle's recording and this module's, of the same message: the same
        // decoded length, and that length is the shape. An asset id in the block
        // would make it thirty-four bytes past the ids and the count.
        assert_eq!(post.body.len(), fixture.body.len());
        assert_eq!(post.body.len(), 32 + 1 + 16 + 1);
        assert_eq!(
            post.body[32], 1,
            "the 383 does not name exactly one worn layer"
        );
        assert_eq!(
            Uuid::from_bytes(post.body[33..49].try_into().unwrap()),
            WORN_ITEM,
            "the 383 does not carry the item the step put on"
        );
        assert_eq!(
            post.body[49], WORN_SLOT,
            "the 383 does not carry the asked-about slot"
        );
        // The two id blocks are the oracle's placeholders and this module's own ids,
        // and neither is compared: the length is what the shape rests on.

        let captured = captured_request();
        let request = datagram(&wearables_request(captured.agent, captured.session));
        assert_eq!(request.id, AgentWearablesRequest::ID);
        assert_eq!(
            request.body, captured.body,
            "the 381 is not the bytes the bakes capture recorded a viewer sending"
        );
        assert_eq!(
            captured.body.len(),
            32,
            "the captured request is not two ids and nothing else"
        );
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
        let request = offer(Uuid::from_u128(4), false).expect("the offer builds");
        assert_eq!(request.get("next_owner_mask").as_i32(), 0x0008_e000);
        // The two zeros are matched on the variant and not read through `as_i32`, and
        // the reason is a hole in every `as_*` accessor: `Llsd::get` answers a missing
        // key with `Llsd::Undef` (`crates/ferroan-llsd/src/lib.rs` 461-465) and `as_i32`
        // reads Undef as `0` (480-495, whose doc says "Everything else is 0"). So
        // `request.get("group_mask").as_i32() == 0` is equally true of an offer that
        // never inserted the key, and measured that way -- deleting either insert left
        // this module green. A variant pattern is not reachable that way, because
        // `Llsd::Undef` matches neither arm.
        assert!(
            matches!(request.get("group_mask"), Llsd::Integer(0)),
            "the group mask is the integer zero and the offer carries it"
        );
        assert!(
            matches!(request.get("everyone_mask"), Llsd::Integer(0)),
            "the everyone mask is the integer zero and the offer carries it"
        );
        // The constant the offer reads is the value asserted above, so a change to
        // it cannot leave the request asserting a number nothing sends.
        assert_eq!(NEXT_OWNER_MASK, 0x0008_e000);
    }

    /// The upload the shirt step sends after its set-up item exists: a fresh
    /// transaction, the clothing type, and the asset. Every figure below is written
    /// out and not read off the constant the builder reads, for the reason
    /// `the_mesh_offer_carries_one_instance_naming_one_mesh` gives.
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
            AnswerRead::Answer(_)
        ));
        // And the id it carried out is the completion's own, which is the whole
        // reason this reader returns a value: the 267 the step waits for next has to
        // name it and nothing else ties the two packets together.
        assert_eq!(
            read(complete(asset, ASSET_TYPE_CLOTHING, true)),
            AnswerRead::Answer(asset),
            "the completion's own id is the one handed to `created_read`"
        );
        // The region refused it. `AssetXferUploader.cs` 421-433 sends an alert and
        // a bulk update **instead of** a 267, so this is the whole of what it said
        // and the step ends on these words; a refusal is a wrong answer and not
        // traffic in flight.
        let refused = read(complete(asset, ASSET_TYPE_CLOTHING, false));
        assert!(
            matches!(refused, AnswerRead::Wrong(_)),
            "a refusal is the region answering this step's own upload"
        );
        // A success naming no asset: `CompleteItemUpdate` sets `item.AssetID` from
        // `m_asset.FullID` (`AssetXferUploader.cs` 434-437), so a nil there is an
        // item pointing at nothing.
        assert!(matches!(
            read(complete(Uuid::nil(), ASSET_TYPE_CLOTHING, true)),
            AnswerRead::Wrong(_)
        ));
        // A success of another type: the region stored something other than the
        // clothing this step sent.
        assert!(matches!(
            read(complete(asset, 1, true)),
            AnswerRead::Wrong(_)
        ));
        // Not a completion at all.
        let request = shirt_asset_request(Uuid::from_u128(0x5151), b"q937");
        assert!(matches!(
            upload_read(&datagram(&request)),
            AnswerRead::Wrong(_)
        ));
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

    /// `created_read` asks for this step's own transaction, item and the asset its
    /// own upload completed, and keeps out every 267 that is not it. The transaction
    /// is what separates an answer from traffic: the walk's own set-up upload and the
    /// steps behind it both move inventory, and a 267 under another id is somebody
    /// else's. The asset is what separates a save from a region that answered the
    /// save with the item as it stood.
    #[test]
    fn the_create_read_asks_for_the_transaction_the_item_and_the_uploaded_asset() {
        let transaction = Uuid::from_u128(0x5151);
        let item = Uuid::from_u128(7);
        // The asset this transaction's 334 named, and the asset the item already
        // carried before it -- the one a region that stored nothing still answers
        // with. They have to differ for the case below to mean anything.
        let uploaded = Uuid::from_u128(11);
        let old = Uuid::from_u128(12);
        assert_ne!(uploaded, old, "the old-asset case below proves nothing");
        let read = |message: UpdateCreateInventoryItem| {
            created_read(transaction, item, uploaded, &datagram(&message))
        };
        // The save: the region stored the asset, set the item's asset id to it and
        // answered under the transaction the 266 named.
        assert!(matches!(
            read(created(transaction, item, uploaded, SHIRT_NAME)),
            AnswerRead::Answer(())
        ));
        // The terminator is stripped rather than required, because
        // `Util.StringToBytes256` writes one and `Util.FieldToString` reads one
        // back without it (`LLClientView.cs` 2887, `Util.cs` 2880-2883).
        let without = SHIRT_NAME.strip_suffix(b"\0").unwrap().to_vec();
        assert!(matches!(
            read(created(transaction, item, uploaded, &without)),
            AnswerRead::Answer(())
        ));
        // Another transaction's 267 is traffic in flight and not a wrong answer.
        assert!(matches!(
            read(created(Uuid::from_u128(0x5152), item, uploaded, SHIRT_NAME)),
            AnswerRead::Other
        ));
        // This transaction, but the item it named is not in the reply.
        assert!(matches!(
            read(created(
                transaction,
                Uuid::from_u128(8),
                uploaded,
                SHIRT_NAME
            )),
            AnswerRead::Wrong(_)
        ));
        // The item is there and names no asset.
        assert!(matches!(
            read(created(transaction, item, Uuid::nil(), SHIRT_NAME)),
            AnswerRead::Wrong(_)
        ));
        // **The case a nonzero check passes.** The item is real, the name is right,
        // the transaction is right, and the asset is the one the set-up upload left
        // on the item: nothing was stored and the item was not moved. A reader that
        // asked only for a nonzero asset id answered `AnswerRead::Answer` here, and
        // that is the false pass this rule exists to refuse.
        let stored_nothing = read(created(transaction, item, old, SHIRT_NAME));
        assert!(
            matches!(stored_nothing, AnswerRead::Wrong(_)),
            "a 267 naming the item's old asset is a region that stored nothing, and it \
             was answered with {stored_nothing:?}"
        );
        // The item is there, has an asset, and is not the shirt.
        assert!(matches!(
            read(created(transaction, item, uploaded, b"Q937 other\0")),
            AnswerRead::Wrong(_)
        ));
        // Not a 267 at all.
        let not_a_create = datagram(&AssetUploadComplete {
            asset_block: asset_upload_complete::AssetBlock {
                uuid: uploaded,
                type_: ASSET_TYPE_CLOTHING,
                success: true,
            },
        });
        assert!(matches!(
            created_read(transaction, item, uploaded, &not_a_create),
            AnswerRead::Wrong(_)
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

    // -----------------------------------------------------------------------
    // the shirt step, end to end
    // -----------------------------------------------------------------------

    /// The item the set-up upload made, the asset that upload stored on it, and the
    /// asset the step's own 333 stores for the clothing.
    ///
    /// Fixed ids and not [`Uuid::new_v4`], because the completion the CAPS
    /// stand-in answers with is built before the step runs and the 267 the region
    /// answers with has to name the item the step read off that completion: a 267
    /// for any other item is [`AnswerRead::Wrong`] by [`created_read`]'s own rule, and
    /// the step would then record a wrong answer the test had asked for.
    ///
    /// The two assets are **different ids** and have to stay so. [`SETUP_ASSET`] is
    /// what the item already carries when the step posts its 333, and
    /// [`SHIRT_ASSET`] is what that 333's completion names; a fixture that gave the
    /// set-up upload and the clothing upload the same asset id could not tell a
    /// region that stored the shirt from one that answered the save with the item as
    /// it stood, because the two answers would be byte-identical. That is the false
    /// pass [`created_read`]'s exact-asset rule refuses, and it is why
    /// `the_shirt_step_sends_no_row_when_the_save_named_the_old_asset` exists.
    const SHIRT_ITEM: Uuid = Uuid::from_u128(0x5151);
    const SETUP_ASSET: Uuid = Uuid::from_u128(0x5153);
    const SHIRT_ASSET: Uuid = Uuid::from_u128(0x5152);

    /// The smallest [`Harness`] [`shirt`] can be called with. It reads one field of
    /// it, `texture`, and posts those bytes as the clothing asset.
    ///
    /// A copy of the `first_hour.rs` helper and not a reuse: that one sits inside
    /// its own module's private test module, which a sibling cannot name.
    /// [`Harness`] has no `Default`, so every field is written out, and that is
    /// also what keeps the copy honest -- a field added to `Harness` reddens here.
    fn shirt_harness() -> Harness {
        let account = |first_name: &str, principal: u128| crate::scenario::Account {
            first_name: first_name.to_string(),
            last_name: "Resident".to_string(),
            password: "fixture-password".to_string(),
            principal_id: Uuid::from_u128(principal),
        };
        Harness {
            login_uri: String::new(),
            region_id: Uuid::from_u128(0x922),
            owner: account("First", 0xA1),
            chat: account("Chat", 0xB5),
            texture: POSTED_BYTES.to_vec(),
            library_texture: Uuid::from_u128(2),
            http_trace: crate::trace::HttpTrace::new(),
            region_log: std::path::PathBuf::from("region.log"),
            require_logout_reply: false,
            neighbour: None,
            service_probe: String::new(),
            before_login: std::sync::Arc::new(|_principal| {
                Box::pin(async { Ok::<(), String>(()) })
            }),
            after_login: None,
            metrics: None,
            stored_visual_params: None,
            home_ferroan: false,
            home_console: None,
            login_sessions: std::sync::Arc::new(crate::session_ledger::SessionLedger::new()),
            scripted_witnesses: Vec::new(),
            shirt: None,
        }
    }

    /// The completion `BunchOfCaps` answers the second hop with: a state, the item
    /// the set-up upload made, the asset it stored, and the three masks the update
    /// block echoes back.
    ///
    /// Written with the crate's own LLSD writer and not typed as XML, so the
    /// `<uuid>` form the parser reads at `xml_llsd.rs` 1221-1223 is the writer's
    /// and not a guess at it. A document that parsed as a string instead would
    /// leave `as_uuid` nil and [`shirt`] would return at 1140-1142 having posted
    /// nothing, which is the second negative below and not this case.
    fn completion_reply(item: Uuid, asset: Uuid) -> Vec<u8> {
        let mut map = Llsd::new_map();
        map.insert("state", Llsd::String("complete".to_owned()));
        map.insert("new_asset", Llsd::Uuid(asset));
        map.insert("new_inventory_item", Llsd::Uuid(item));
        map.insert("new_group_mask", Llsd::Integer(0));
        map.insert("new_everyone_mask", Llsd::Integer(0));
        map.insert("new_next_owner_mask", Llsd::Integer(0));
        http_reply("200 OK", &ferroan_llsd::to_xml(&map))
    }

    /// The refusal `BunchOfCaps` answers an offer with when it will not serve it: a
    /// state of `error` and a message, which is the shape the existing refusal test
    /// serves and the shape [`Upload::refusal`] reads.
    fn refusal_reply() -> Vec<u8> {
        http_reply(
            "200 OK",
            b"<llsd><map><key>state</key><string>error</string><key>error</key><map><key>message</key><string>the clothing model is not stored.</string></map></map></llsd>",
        )
    }

    /// What a [`shirt_region`] hand back: everything its socket read, in arrival
    /// order, and the task reading it. A name, for the reason [`serve_cap`]'s
    /// `Served` is one.
    type Region = (Arc<Mutex<Vec<IncomingPacket>>>, tokio::task::JoinHandle<()>);

    /// A region on the socket the walker's circuit is connected to, answering the
    /// shirt step's two posts the way the pin does and recording what it was asked.
    ///
    /// The transaction is read off the wire and not typed in, because [`shirt`]
    /// mints it with [`Uuid::new_v4`] and nothing outside the step can know it. A
    /// 267 seeded under a guessed id is [`AnswerRead::Other`] by [`created_read`]'s rule
    /// -- traffic naming an identity this step is not about -- so the step would
    /// wait [`first_hour::STEP_WAIT`] out, record nothing, and the test would pass
    /// or fail for a reason that is not the step's.
    ///
    /// Answering from the socket is also what makes the order a witness rather than
    /// an intention: the record is of what arrived, in the order it arrived. The
    /// pin's uploader is keyed on the transaction (`AgentAssetsTransactions.cs`
    /// 68-90) and `StartUpload` ends in `SendCompleteMessage` (248-274), so a 266
    /// that arrives after the 334 finds the state `Complete` and short-circuits at
    /// 361-363, while one that arrives first finds it `New`, takes the hold at
    /// 366-383 and is answered by nothing.
    ///
    /// `complete` is what the region says about the asset, and the two negatives
    /// below differ in it alone. A packet that is neither post is recorded and not
    /// answered: the session's own `UseCircuitCode` and the circuit's resends of it
    /// (`session.rs` 169-171) are nobody's business here.
    ///
    /// Each reply takes the region's **next** sequence and not a number chosen per
    /// kind, because a circuit rejects a reliable packet whose sequence it has
    /// already accepted (`circuit.rs` 274-281) and `receive_datagram` drops the
    /// datagram then without a word (`session.rs` 552-558). Numbering the two
    /// replies one each would work only for as long as one of each was ever sent,
    /// and a retransmitted 333 answered with another first-numbered 334 would be
    /// swallowed where a real region would not swallow it.
    fn shirt_region(
        sim: UdpSocket,
        complete: AssetUploadComplete,
        item: Uuid,
        asset: Uuid,
    ) -> Region {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&seen);
        let task = tokio::spawn(async move {
            let mut buffer = [0_u8; ferroan_protocol::packet::MAX_DATAGRAM];
            let mut sequence = 0_u32;
            loop {
                let Ok((length, peer)) = sim.recv_from(&mut buffer).await else {
                    break;
                };
                let Ok(packet) = parse_packet(&buffer[..length]) else {
                    continue;
                };
                let answer = if packet.decode::<AssetUploadRequest>().is_ok() {
                    sequence += 1;
                    Some(wire_at(&complete, sequence))
                } else if let Ok(update) = packet.decode::<UpdateInventoryItem>() {
                    sequence += 1;
                    let create = created(update.agent_data.transaction_id, item, asset, SHIRT_NAME);
                    Some(wire_at(&create, sequence))
                } else {
                    None
                };
                recorded.lock().unwrap().push(packet);
                if let Some(bytes) = answer {
                    let _ = sim.send_to(&bytes, peer).await;
                }
            }
        });
        (seen, task)
    }

    /// A region that answers the save on the **observer's** circuit and on no other:
    /// the 334 goes back to the client that uploaded it, and the 267 -- correct in
    /// every field, under the transaction the 266 carried and the asset the 334
    /// stored -- goes to the other viewer instead of to the walker.
    ///
    /// This is the negative FIX 2's [`AnswerOn::Owner`] turns on. The pin sends both
    /// replies to the uploading client: `AssetXferUploader.StartUpload` sets
    /// `ourClient = remoteClient` at `AssetXferUploader.cs` 216, writes the 334 to it
    /// at 273 and the 267 at 439. A 267 on some other circuit is therefore not the
    /// save's answer and [`shirt`]'s second wait must not record it; a wait that read
    /// either circuit recorded it, and the step passed for a save its own circuit
    /// never answered. The 267 is handed back so the negative is witnessed against
    /// vacuity: the save was answered in full, on the other viewer's circuit, and
    /// the step still left with no row.
    fn shirt_region_answers_the_observer(
        sim: UdpSocket,
        chat_sim: UdpSocket,
        observer: SocketAddr,
        complete: AssetUploadComplete,
        item: Uuid,
        asset: Uuid,
    ) -> (Region, Arc<Mutex<Vec<UpdateCreateInventoryItem>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sent = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&seen);
        let sends = Arc::clone(&sent);
        let task = tokio::spawn(async move {
            let mut buffer = [0_u8; ferroan_protocol::packet::MAX_DATAGRAM];
            let mut sequence = 0_u32;
            loop {
                let Ok((length, peer)) = sim.recv_from(&mut buffer).await else {
                    break;
                };
                let Ok(packet) = parse_packet(&buffer[..length]) else {
                    continue;
                };
                if packet.decode::<AssetUploadRequest>().is_ok() {
                    sequence += 1;
                    let _ = sim.send_to(&wire_at(&complete, sequence), peer).await;
                } else if let Ok(update) = packet.decode::<UpdateInventoryItem>() {
                    sequence += 1;
                    let create = created(update.agent_data.transaction_id, item, asset, SHIRT_NAME);
                    if chat_sim
                        .send_to(&wire_at(&create, sequence), observer)
                        .await
                        .is_ok()
                    {
                        sends.lock().unwrap().push(create);
                    }
                }
                recorded.lock().unwrap().push(packet);
            }
        });
        ((seen, task), sent)
    }

    /// What the region has read, waited for until it has read something.
    ///
    /// A negative -- the step posted nothing -- is only a witness if the region was
    /// reading when it would have posted, and the one packet guaranteed to be on
    /// the socket is the `UseCircuitCode` [`Session::connect`] sends before it
    /// returns. A task the runtime had not scheduled yet would turn the negatives
    /// below into vacuous ones, so this waits up to a second for that first read
    /// and returns whatever arrived either way, the deadline spent included.
    async fn region_read(region: Arc<Mutex<Vec<IncomingPacket>>>) -> Vec<IncomingPacket> {
        let deadline = Instant::now() + std::time::Duration::from_secs(1);
        loop {
            let arrived = region.lock().unwrap().clone();
            if !arrived.is_empty() || Instant::now() >= deadline {
                return arrived;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    /// The posts of one kind the region received, in order. Decoding happens here
    /// and not in the task, so the record stays whole: a packet is evidence of
    /// what arrived whatever the test is asking of it.
    fn posts_of<M: Msg>(arrived: &[IncomingPacket]) -> Vec<M> {
        arrived
            .iter()
            .filter_map(|packet| packet.decode::<M>().ok())
            .collect()
    }

    /// The shirt step end to end: the two CAPS hops, the 333 and then the 266 on
    /// the circuit, and the row recording the 267.
    ///
    /// FIX 2 rewrote this step and nothing drove it. Every other test of the two
    /// posts reads a reader or a builder against bytes it built itself, which is
    /// the round trip AGENTS says proves nothing about a wire format, and the
    /// step's one structural witness went out with the event-queue poll it used to
    /// wait on. What is left for a test to check is the part no reader reaches:
    /// that the two posts go out in the order the pin's uploader needs, that the
    /// update names the transaction the upload carried rather than one of the
    /// step's choosing, and that the row records the 267 and not the set-up
    /// upload's own answer.
    #[tokio::test]
    async fn the_shirt_step_uploads_then_saves_under_one_transaction() {
        let (listener, url, uploader) = cap_listener().await;
        let (hops, server) = serve_cap(
            listener,
            vec![
                offer_reply(&uploader),
                completion_reply(SHIRT_ITEM, SETUP_ASSET),
            ],
        );
        let (mut owner, mut chat, sim_owner, _sim_chat) = two_viewers().await;
        let (region, region_task) = shirt_region(
            sim_owner,
            AssetUploadComplete {
                asset_block: asset_upload_complete::AssetBlock {
                    uuid: SHIRT_ASSET,
                    type_: ASSET_TYPE_CLOTHING,
                    success: true,
                },
            },
            SHIRT_ITEM,
            SHIRT_ASSET,
        );
        let mut caps = HashMap::new();
        caps.insert(UPLOAD_CAP.to_owned(), url);
        let context = Context::new(reqwest::Client::new(), &login_with_textures(), &caps, None);
        let harness = shirt_harness();
        let mut built = Built::default();
        let heard =
            unwrap_heard(shirt(&harness, &mut owner, &mut chat, &mut built, &context).await);
        region_task.abort();
        server.abort();

        // The row is the 267's. The set-up upload answered too, and its answer is
        // not what the row records.
        assert_eq!(
            heard.answer.as_deref(),
            Some("UpdateCreateInventoryItem"),
            "the row records the answer {:?} and the wrong {:?}",
            heard.answer,
            heard.wrong
        );
        assert_eq!(
            heard.wrong, None,
            "the region answered this step's own save"
        );
        assert_eq!(
            heard.error, None,
            "a circuit failed and ended the wait early"
        );

        // The set-up is the two hops `BunchOfCaps` serves, and no more.
        assert_eq!(hops.lock().unwrap().len(), 2, "an offer and a body");

        let arrived = region.lock().unwrap();
        let uploads = posts_of::<AssetUploadRequest>(&arrived);
        let updates = posts_of::<UpdateInventoryItem>(&arrived);
        // One transaction, and however many datagrams carried it. The circuit
        // retransmits a reliable packet that has not been acked every
        // `RESEND_FLOOR`, 4000 ms (`circuit.rs` 102, 316-328), and this stand-in
        // acks nothing, so a step whose wait ran a while is recorded more than once
        // and a count of datagrams is not a count of posts. What the step owes is
        // one transaction for one shirt, and that is the claim made here.
        assert!(!uploads.is_empty(), "the shirt was never uploaded");
        assert!(!updates.is_empty(), "the save never went out");
        let upload = &uploads[0];
        let update = &updates[0];
        let transaction = upload.asset_block.transaction_id;
        assert_ne!(
            transaction,
            Uuid::nil(),
            "the step mints a fresh id per run"
        );
        assert!(
            uploads
                .iter()
                .all(|post| post.asset_block.transaction_id == transaction),
            "the step posted {transaction} and more under other ids for one shirt"
        );
        assert!(
            updates
                .iter()
                .all(|post| post.agent_data.transaction_id == transaction),
            "the update names a transaction the upload never carried"
        );
        assert_eq!(
            update.inventory_data[0].transaction_id, transaction,
            "the block carries the id the reference routes on (LLClientView.cs 10505-10507)"
        );
        assert_eq!(upload.asset_block.type_, ASSET_TYPE_CLOTHING);
        assert_eq!(
            upload.asset_block.asset_data.as_slice(),
            POSTED_BYTES,
            "the asset is the harness's own texture and not a re-encoding of it"
        );
        assert_eq!(
            update.inventory_data[0].item_id, SHIRT_ITEM,
            "the save is of the item the completion named and not another one"
        );
        assert_eq!(update.inventory_data[0].folder_id, FOLDER);
        assert_eq!(update.inventory_data[0].inv_type, INV_TYPE_WEARABLE);
        // The order on the wire, which is the pin's and not the step's: the first
        // 333 ahead of the first 266. A retransmission of either leaves the
        // question alone, so the positions are of the firsts and not of the only
        // ones, which the counts above do not claim.
        let upload_at = arrived
            .iter()
            .position(|packet| packet.id == AssetUploadRequest::ID)
            .expect("no upload went out");
        let update_at = arrived
            .iter()
            .position(|packet| packet.id == UpdateInventoryItem::ID)
            .expect("no update went out");
        assert!(
            upload_at < update_at,
            "the update went out at {update_at}, ahead of the upload it names at {upload_at}"
        );
    }

    /// A region that answers the save with the item as the set-up upload left it --
    /// the 334 stored the clothing, the item never moved, and the 267 still names the
    /// texture the set-up upload put on it -- records a wrong answer and no row.
    ///
    /// This is the case FIX 2 named and the one a nonzero check passes. Everything
    /// else about the 267 is right: the transaction is the one the step minted, the
    /// item is [`SHIRT_ITEM`], the name is [`SHIRT_NAME`]. Only the asset id differs,
    /// and it differs by exactly the amount that matters -- [`SETUP_ASSET`], what the
    /// item already carried, instead of [`SHIRT_ASSET`], the one this transaction's
    /// own 334 named. A reader that asked only for a nonzero asset id answered
    /// [`AnswerRead::Answer`] here, and the step recorded PASS for a shirt that was never
    /// stored. The end-to-end test above could not have caught that while it seeded
    /// the set-up completion and the 334 with the same id: the two answers were
    /// byte-identical, so the fixture could not tell a save from no save.
    ///
    /// The second wait runs [`first_hour::STEP_WAIT`] out, which is the cost of this
    /// test and not of the step: [`poll_one`] keeps driving on a wrong reply so that
    /// a region which sent something else first is still answered.
    #[tokio::test]
    async fn the_shirt_step_sends_no_row_when_the_save_named_the_old_asset() {
        let (listener, url, uploader) = cap_listener().await;
        let (_hops, server) = serve_cap(
            listener,
            vec![
                offer_reply(&uploader),
                completion_reply(SHIRT_ITEM, SETUP_ASSET),
            ],
        );
        let (mut owner, mut chat, sim_owner, _sim_chat) = two_viewers().await;
        // The 334 says the clothing stored under `SHIRT_ASSET`; the 267 says the item
        // still carries `SETUP_ASSET`. One step, two ids, and only one of them is the
        // asset this transaction's upload completed.
        let (region, region_task) = shirt_region(
            sim_owner,
            AssetUploadComplete {
                asset_block: asset_upload_complete::AssetBlock {
                    uuid: SHIRT_ASSET,
                    type_: ASSET_TYPE_CLOTHING,
                    success: true,
                },
            },
            SHIRT_ITEM,
            SETUP_ASSET,
        );
        let mut caps = HashMap::new();
        caps.insert(UPLOAD_CAP.to_owned(), url);
        let context = Context::new(reqwest::Client::new(), &login_with_textures(), &caps, None);
        let harness = shirt_harness();
        let mut built = Built::default();
        let heard =
            unwrap_heard(shirt(&harness, &mut owner, &mut chat, &mut built, &context).await);
        region_task.abort();
        server.abort();

        assert_eq!(
            heard.answer, None,
            "the row claims a save the region never made; the answer recorded was {:?}",
            heard.answer
        );
        let wrong = heard
            .wrong
            .as_deref()
            .expect("the region answered the save");
        assert!(
            wrong.contains(&SHIRT_ASSET.to_string()) && wrong.contains(&SETUP_ASSET.to_string()),
            "the note has to name both ids or it does not say which of the two the mismatch is; \
             it said {wrong:?}"
        );
        assert_eq!(
            heard.error, None,
            "a circuit failed and ended the wait early"
        );

        // Both posts went out. What the region said back is the whole of the row, and
        // the step does not withhold a post because an earlier answer was wrong.
        let arrived = region_read(region).await;
        assert!(
            !posts_of::<AssetUploadRequest>(&arrived).is_empty(),
            "the clothing was never uploaded, so the save below named nothing"
        );
        assert!(
            !posts_of::<UpdateInventoryItem>(&arrived).is_empty(),
            "the save never went out, so there was no 267 to answer it wrongly"
        );
    }

    /// A save the region answers on the **observer's** circuit records no row. The 334
    /// still goes to the client that uploaded it, but the matching 267 -- correct in
    /// every field, under the transaction the 266 carried and the asset the 334 stored
    /// -- lands on the other viewer's circuit instead of the walker's.
    ///
    /// This is the negative FIX 2 turns on. The pin sends both replies to the uploading
    /// client: `AssetXferUploader.StartUpload` sets `ourClient = remoteClient` at
    /// `AssetXferUploader.cs` 216, writes the 334 to it at 273 and the 267 at 439. A 267
    /// on any other circuit is therefore not this step's answer, and [`shirt`]'s second
    /// wait records it only while it accepts either circuit. Under [`AnswerOn::Owner`] the
    /// observer's circuit is driven and not read, so a save its own circuit never
    /// answered leaves the step with no row.
    ///
    /// The region hands back the 267 it sent so the negative is witnessed against
    /// vacuity: the save was answered in full on the other viewer's circuit, and the
    /// step still recorded nothing. The second wait runs [`first_hour::STEP_WAIT`] out,
    /// which is the cost of this test and not of the step.
    #[tokio::test]
    async fn the_shirt_step_sends_no_row_when_the_save_answered_on_the_observers_circuit() {
        let (listener, url, uploader) = cap_listener().await;
        let (_hops, server) = serve_cap(
            listener,
            vec![
                offer_reply(&uploader),
                completion_reply(SHIRT_ITEM, SETUP_ASSET),
            ],
        );
        let (mut owner, mut chat, sim_owner, sim_chat) = two_viewers().await;
        let observer = chat.local_addr().unwrap();
        // The 334 goes back to the client that uploaded it; the 267 -- correct in every
        // field, under the transaction the 266 carried and the asset the 334 stored --
        // goes to the other viewer. This is the save answered where the step cannot see
        // it.
        let ((region, region_task), sent) = shirt_region_answers_the_observer(
            sim_owner,
            sim_chat,
            observer,
            AssetUploadComplete {
                asset_block: asset_upload_complete::AssetBlock {
                    uuid: SHIRT_ASSET,
                    type_: ASSET_TYPE_CLOTHING,
                    success: true,
                },
            },
            SHIRT_ITEM,
            SHIRT_ASSET,
        );
        let mut caps = HashMap::new();
        caps.insert(UPLOAD_CAP.to_owned(), url);
        let context = Context::new(reqwest::Client::new(), &login_with_textures(), &caps, None);
        let harness = shirt_harness();
        let mut built = Built::default();
        let heard =
            unwrap_heard(shirt(&harness, &mut owner, &mut chat, &mut built, &context).await);
        region_task.abort();
        server.abort();

        // The step's own circuit carried no 267, so there is no row and no wrong answer:
        // a save answered on another viewer's circuit is not this step's answer.
        assert_eq!(
            heard.answer, None,
            "the step recorded a save its own circuit never answered: {:?}",
            heard.answer
        );
        assert_eq!(
            heard.wrong, None,
            "a 267 on another circuit is not a wrong answer on this one, and the step \
             recorded {:?}",
            heard.wrong
        );
        assert_eq!(
            heard.error, None,
            "a circuit failed and ended the wait early"
        );

        // The witness against vacuity: the region did answer the save, in full, on the
        // other viewer's circuit. A wait that read either circuit would have recorded
        // this exact packet as the step's row. The guard is scoped to this block so it
        // is released before the walk's own region is read below.
        {
            let answered = sent.lock().unwrap();
            assert!(
                !answered.is_empty(),
                "the region never answered the save, so there was no observer-only 267 for \
                 the step to ignore"
            );
            assert_eq!(
                answered[0].inventory_data[0].item_id, SHIRT_ITEM,
                "the 267 the region sent is not the item this step saved"
            );
            assert_eq!(
                answered[0].inventory_data[0].asset_id, SHIRT_ASSET,
                "the 267 the region sent does not name the asset the 334 stored, so it was \
                 never a correct answer to ignore"
            );
        }

        // Both posts went out on the walker's circuit: the upload the 334 answered and
        // the save the region answered on the observer's circuit instead.
        let arrived = region_read(region).await;
        assert!(
            !posts_of::<AssetUploadRequest>(&arrived).is_empty(),
            "the clothing was never uploaded"
        );
        assert!(
            !posts_of::<UpdateInventoryItem>(&arrived).is_empty(),
            "the save never went out, so the region had no 266 to answer on the other \
             circuit"
        );
    }

    /// An offer the region refused stops the step before the circuit, so no
    /// transaction is minted for an upload that never happened.
    ///
    /// This is the one that costs no wait: the others each run
    /// [`first_hour::STEP_WAIT`] out, because a wrong reply and a silence both
    /// leave a wait running by design. What it witnesses is the step ending on the
    /// offer's own words -- [`Upload::refusal`]'s message carried into the row --
    /// and posting nothing at all, where the pin would have held a 266 naming a
    /// transaction whose 333 never went out (`AssetXferUploader.cs` 366-383).
    #[tokio::test]
    async fn the_shirt_step_sends_no_transaction_for_an_offer_the_region_refused() {
        let (listener, url, _uploader) = cap_listener().await;
        let (hops, server) = serve_cap(listener, vec![refusal_reply()]);
        let (mut owner, mut chat, sim_owner, _sim_chat) = two_viewers().await;
        let (region, region_task) = shirt_region(
            sim_owner,
            AssetUploadComplete {
                asset_block: asset_upload_complete::AssetBlock {
                    uuid: SHIRT_ASSET,
                    type_: ASSET_TYPE_CLOTHING,
                    success: true,
                },
            },
            SHIRT_ITEM,
            SHIRT_ASSET,
        );
        let mut caps = HashMap::new();
        caps.insert(UPLOAD_CAP.to_owned(), url);
        let context = Context::new(reqwest::Client::new(), &login_with_textures(), &caps, None);
        let harness = shirt_harness();
        let mut built = Built::default();
        let heard =
            unwrap_heard(shirt(&harness, &mut owner, &mut chat, &mut built, &context).await);
        region_task.abort();
        server.abort();

        assert!(
            heard.wrong.is_some(),
            "a refusal is the region answering this step's own offer, and the row must carry it; \
             the answer recorded was {:?}",
            heard.answer
        );
        assert_eq!(
            heard.answer, None,
            "the row claims an answer the region never gave"
        );
        assert_eq!(heard.error, None, "the step never drove a circuit");
        assert_eq!(
            hops.lock().unwrap().len(),
            1,
            "a refused offer buys no second hop"
        );

        let arrived = region_read(region).await;
        assert!(
            !arrived.is_empty(),
            "the region read nothing at all, so both assertions below proved nothing"
        );
        assert!(
            posts_of::<AssetUploadRequest>(&arrived).is_empty(),
            "the step posted a transaction for an upload the region refused"
        );
        assert!(
            posts_of::<UpdateInventoryItem>(&arrived).is_empty(),
            "the step saved an item whose upload never completed"
        );
    }

    /// A region that refuses the asset stops the step before the update, and the
    /// row carries the refusal rather than a transaction nothing was uploaded
    /// under.
    ///
    /// This is the branch [`shirt`] gives at 1169-1175 and the case the step's own
    /// comment is about: the 266 names a transaction the pin would hold rather than
    /// answer (`AssetXferUploader.cs` 366-383), so posting it anyway buys a silence
    /// and a row that claims nothing. The cost is the wait, which a wrong reply
    /// does not end -- [`upload_read`] says a refusal is the region answering this
    /// step's own upload and [`AnswerRead::Wrong`] keeps the wait running so that a
    /// region which sent something else first is still answered.
    #[tokio::test]
    async fn the_shirt_step_sends_no_update_when_the_asset_did_not_upload() {
        let (listener, url, uploader) = cap_listener().await;
        let (_hops, server) = serve_cap(
            listener,
            vec![
                offer_reply(&uploader),
                completion_reply(SHIRT_ITEM, SETUP_ASSET),
            ],
        );
        let (mut owner, mut chat, sim_owner, _sim_chat) = two_viewers().await;
        let (region, region_task) = shirt_region(
            sim_owner,
            AssetUploadComplete {
                asset_block: asset_upload_complete::AssetBlock {
                    uuid: SHIRT_ASSET,
                    type_: ASSET_TYPE_CLOTHING,
                    success: false,
                },
            },
            SHIRT_ITEM,
            SHIRT_ASSET,
        );
        let mut caps = HashMap::new();
        caps.insert(UPLOAD_CAP.to_owned(), url);
        let context = Context::new(reqwest::Client::new(), &login_with_textures(), &caps, None);
        let harness = shirt_harness();
        let mut built = Built::default();
        let heard =
            unwrap_heard(shirt(&harness, &mut owner, &mut chat, &mut built, &context).await);
        region_task.abort();
        server.abort();

        assert_eq!(
            heard.answer, None,
            "the row claims a 267 was owed and none was"
        );
        assert!(
            heard.wrong.is_some(),
            "the refusal of the asset is the whole of what the region said; the answer recorded \
             was {:?}",
            heard.answer
        );
        assert_eq!(
            heard.error, None,
            "a circuit failed and ended the wait early"
        );

        let arrived = region.lock().unwrap();
        let uploads = posts_of::<AssetUploadRequest>(&arrived);
        // However many datagrams carried it. The circuit retransmits an unacked
        // reliable packet every `RESEND_FLOOR`, 4000 ms (`circuit.rs` 102), and
        // this stand-in acks nothing, so a wait run out here records the same 333
        // four times over. One transaction for one refused asset is the claim.
        assert!(
            !uploads.is_empty(),
            "the upload never went out, so the absence below proved nothing"
        );
        assert!(
            uploads.iter().all(
                |post| post.asset_block.transaction_id == uploads[0].asset_block.transaction_id
            ),
            "the step posted more than one transaction for one refused asset"
        );
        assert!(
            posts_of::<UpdateInventoryItem>(&arrived).is_empty(),
            "the step saved an item whose asset the region refused"
        );
    }

    // -----------------------------------------------------------------------
    // the clothes step, end to end
    // -----------------------------------------------------------------------

    /// The item the grid seeded for this step, and the asset it stored on it.
    ///
    /// Since Q937 FIX 3 these are not an upload's product but the seed's, and the
    /// first of the two reasons [`SHIRT_ITEM`] and [`SETUP_ASSET`] give -- the
    /// completion the CAPS stand-in answers with is built before the step runs --
    /// does not apply to this step any more. What is left of it still holds: a
    /// region's replies have to name the item the seed named and not one of the
    /// test's choosing. And the item and the asset still have to be different ids,
    /// because [`resolved_read`] compares the pair and an item whose asset is itself
    /// answers a comparison that means nothing.
    const CLOTHES_ITEM: Uuid = Uuid::from_u128(0x5154);
    const CLOTHES_ASSET: Uuid = Uuid::from_u128(0x5155);

    /// The pair the account's own shirt already holds when the walk starts, and what
    /// the two negatives below hand a region instead of the seeded pair.
    ///
    /// The asset is exact. It is `DEFAULT_SHIRT_ASSET` at `AvatarWearable.cs` 91, and
    /// the same value `UserAccountService.CreateDefaultAppearanceEntries` stores on
    /// the new account's shirt item at 931 -- which is why
    /// `the_capture_puts_the_pin_s_shirt_asset_in_the_slot_this_step_asks_about` can
    /// read it off a reference region's own reply and off this constant from two
    /// directions, and `the_default_shirt_pair_is_the_pin_s_own` ties the two
    /// together.
    ///
    /// The item is `DEFAULT_SHIRT_ITEM` at 90, the id the pin pairs with that asset at
    /// 250, and it is **not** necessarily this account's shirt item: 930 builds that
    /// one with `new InventoryItemBase(UUID.Random(), principalID)` and draws its id
    /// per account. So the item-half negative witnesses that the step rejects a pair
    /// it was not given, with the pin's own default-shirt item as the id it was not
    /// given, and not that it rejects this particular account's row.
    const PIN_DEFAULT_SHIRT_ITEM: Uuid = Uuid::from_u128(0x77c4_1e39_38f9_f75a_0000_5859_89bf_0000);
    const PIN_DEFAULT_SHIRT_ASSET: Uuid =
        Uuid::from_u128(0x0000_0000_38f9_1111_024e_2222_2211_1110);

    /// The [`SeededShirt`] the harness hands this step, which is the pair
    /// [`clothes_region`] then has to resolve back.
    fn seeded_shirt() -> SeededShirt {
        SeededShirt {
            item: CLOTHES_ITEM,
            asset: CLOTHES_ASSET,
        }
    }

    /// The [`Uploaded`] the seed describes, which is what the context carries and what
    /// a region's own answers are compared against. The same two ids in two shapes,
    /// because the two sides of the step take them differently: the harness carries a
    /// `SeededShirt` and [`Context::new`] maps it onto this.
    fn uploaded() -> Uploaded {
        Uploaded {
            item: CLOTHES_ITEM,
            asset: CLOTHES_ASSET,
        }
    }

    /// The pin's default-shirt pair is transcribed correctly, and the asset is the one
    /// [`PIN_DEFAULT_WEARABLES`] already puts in the slot this step asks about.
    ///
    /// Two `from_u128` literals of thirty-two hex digits each are exactly the kind of
    /// constant a transcription test exists for: a digit slipped into either one still
    /// compiles, still parses, and is still a different wearable from the account's
    /// own, so both negatives below stay green while asserting against an id no pin
    /// carries.
    ///
    /// The asset has a second witness in this file already -- the capture test reads
    /// the same value out of a reference region's reply -- so the assertion here is
    /// against the table, and the literal is what says the table's own SHIRT row was
    /// transcribed and not copied out of the capture. The item has no second witness:
    /// `fixtures/bakes/README.md` 15 rewrites each wearable item id per run, so
    /// `AvatarWearable.cs` 90 is the only source and the literal is the whole claim.
    #[test]
    fn the_default_shirt_pair_is_the_pin_s_own() {
        assert_eq!(
            PIN_DEFAULT_SHIRT_ASSET.to_string(),
            "00000000-38f9-1111-024e-222222111110"
        );
        assert_eq!(
            PIN_DEFAULT_SHIRT_ITEM.to_string(),
            "77c41e39-38f9-f75a-0000-585989bf0000"
        );
        let (_, name, asset) = *PIN_DEFAULT_WEARABLES
            .iter()
            .find(|(_, name, _)| *name == "SHIRT")
            .unwrap_or_else(|| panic!("the table carries no SHIRT row"));
        assert_eq!(
            Uuid::parse_str(asset)
                .unwrap_or_else(|error| panic!("the table's {name} asset: {error}")),
            PIN_DEFAULT_SHIRT_ASSET,
            "the table's {name} row and the pin's DEFAULT_SHIRT_ASSET disagree"
        );
    }

    /// The posts of one kind, counted by the sequence the sender's circuit gave each
    /// and not by the number of datagrams.
    ///
    /// [`posts_of`] counts datagrams, which is right for the shirt step's claim of one
    /// transaction per shirt and wrong for a count of questions. A resend reuses the
    /// sequence it was first sent under (`circuit.rs` 5469-5472, `wire(payload, seq,
    /// true, true)` over the unacked set), and the stand-in here acks nothing, so a
    /// step that asked **once** and had its one request resent would answer `>= 2` on a
    /// count of datagrams and pass a claim about two questions. Sequences are distinct
    /// per post and identical across a post's resends, which is the distinction this
    /// test's second probe needs.
    fn distinct_posts<M: Msg>(arrived: &[IncomingPacket]) -> Vec<M> {
        let mut seen = std::collections::BTreeSet::new();
        arrived
            .iter()
            .filter(|packet| packet.id == M::ID)
            .filter(|packet| seen.insert(packet.sequence))
            .filter_map(|packet| packet.decode::<M>().ok())
            .collect()
    }

    /// A region on the walker's circuit that reads and records what [`clothes`] posts,
    /// answers the step's three waits, and puts the rebroadcast on the other circuit.
    ///
    /// [`shirt_region`] is the same shape for the same reason -- answering from the
    /// socket is what makes an order a witness rather than an intention, and the record
    /// is of what arrived and in what order it arrived -- and the three differences are
    /// the ones this step's protocol has:
    ///
    /// * Three posts and not two, all on this one circuit, so the claim is an order and
    ///   not a pair of counts: the item goes on, then the bake that shows it, then the
    ///   question the region can only answer from what it stored.
    /// * The rebroadcast goes out on the **observer's** circuit and not the one that
    ///   received the post. `SendAppearanceToAllOtherAgents` returns without sending to
    ///   the presence whose local id equals its own (`ScenePresence.cs` 4553-4554) and
    ///   sends to every other root agent (4556), so the answer to a post on the
    ///   walker's circuit is a packet on the other viewer's, and `observer` is where
    ///   this one puts it. That asymmetry is the whole of [`AnswerOn::Observer`], and a
    ///   step that read its own circuit instead would be reading a packet the pin never
    ///   sends. It has to go out of `chat_sim` and not of `sim`, because
    ///   `receive_datagram` returns without a word on a datagram whose source is not
    ///   the session's own region address (`session.rs` 527-529): a rebroadcast the
    ///   walker's socket sent to the observer is dropped at that line and nothing
    ///   records the drop. The first run of this stand-in hit exactly that: it answered
    ///   a wait that could not hear it, and the step ran [`first_hour::STEP_WAIT`] out
    ///   with no answer and no error. `two_viewers` gives each session a region socket
    ///   of its own, so a reply has to leave from the one that session named as its
    ///   region: the two sockets here are those two addresses.
    /// * The two 381s are answered **differently**, and the difference is the region's
    ///   timing rather than the test's: the first names the item with `UUID.Zero`
    ///   beside it, which is what `MergeNowWearing` leaves there
    ///   (`AvatarFactoryModule.cs` 1402-1405 at Pin10 `7dbaf74dd6`), and the second
    ///   names the asset the deferred save resolved (`SetAppearanceAssets` 966-970, the
    ///   save queued five seconds out at `:51` and 1347 against a 382 four seconds
    ///   after its request at `:1279`). A region answering both alike would let a step
    ///   that asked once pass, which is the claim this test exists to refuse.
    ///
    /// A resend of a post this region has already answered is recorded and not answered
    /// a second time, which is what a real region does and not a convenience: its own
    /// circuit rejects a reliable packet whose sequence it has already accepted
    /// (`circuit.rs` 274-281) and `receive_datagram` drops the datagram then without a
    /// word (`session.rs` 552-558). The `UseCircuitCode` [`Session::connect`] sends,
    /// and the resends of it, are recorded and not answered, as in [`shirt_region`].
    ///
    /// The record is therefore of everything the socket read and not of the step's
    /// posts alone, which is why every claim about the circuit below is made through
    /// [`distinct_posts`] or through the position of one message id, and none of them
    /// counts the record whole.
    fn clothes_region(
        sim: UdpSocket,
        chat_sim: UdpSocket,
        worn: &Uploaded,
        observer: SocketAddr,
    ) -> Region {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&seen);
        let (item, asset) = (worn.item, worn.asset);
        let task = tokio::spawn(async move {
            let mut buffer = [0_u8; ferroan_protocol::packet::MAX_DATAGRAM];
            let mut sequence = 0_u32;
            let mut asked = 0_u32;
            let mut answered = std::collections::BTreeSet::new();
            loop {
                let Ok((length, peer)) = sim.recv_from(&mut buffer).await else {
                    break;
                };
                let Ok(packet) = parse_packet(&buffer[..length]) else {
                    continue;
                };
                recorded.lock().unwrap().push(packet.clone());
                if let Ok(request) = packet.decode::<AgentWearablesRequest>() {
                    if !answered.insert(packet.sequence) {
                        continue;
                    }
                    asked += 1;
                    sequence += 1;
                    let reply = worn_update(
                        request.agent_data.agent_id,
                        request.agent_data.session_id,
                        asked,
                        &[(WORN_SLOT, item, if asked == 1 { NIL_ASSET } else { asset })],
                    );
                    let _ = sim.send_to(&wire_at(&reply, sequence), peer).await;
                } else if let Ok(post) = packet.decode::<AgentSetAppearance>() {
                    if !answered.insert(packet.sequence) {
                        continue;
                    }
                    sequence += 1;
                    // The walker as sender, which is the presence that posted and not
                    // a fixed id: `ScenePresence.cs` 4613 passes `UUID` and
                    // `LLClientView.cs` 4605-4614 writes that argument as the first
                    // sixteen bytes of the sender block, and `appearance_read`
                    // compares the sender against the walker's own id.
                    let reply = rebroadcast(post.agent_data.agent_id, &VISUAL_PARAMS);
                    let _ = chat_sim.send_to(&wire_at(&reply, sequence), observer).await;
                }
            }
        });
        (seen, task)
    }

    /// The clothes step end to end, driven through [`knock`] and not through
    /// [`clothes`]: the three posts on the circuit in the viewer's order, and the item
    /// they name coming from the grid's seed and not from an upload.
    ///
    /// FIX 3 rewrote this step and nothing drove it. Every other test of the step
    /// pre-seeds the region's replies with [`to_circuit`] and calls [`clothes`] with a
    /// hand-built [`Uploaded`], so the three sends are witnesses of nothing: `two_viewers`'
    /// sim sockets are only ever `send_to`'d and never read, and deleting the 383, or
    /// posting the bake ahead of it, or dropping the second probe, leaves all of them
    /// green. That is the hole this round closed for `shirt` with
    /// `the_shirt_step_uploads_then_saves_under_one_transaction`, whose region
    /// stand-in records what arrives; the same shape closes it here, and the order is
    /// read off the record rather than intended by the test.
    ///
    /// Driving [`knock`] and not [`clothes`] is the other half of it, and since FIX 3
    /// it is the only test that runs the arm which reads the seed. The context is built
    /// by [`Context::seeded`] and carries **no** Textures folder and **no** upload
    /// capability, so an arm that still made its item by an upload would return
    /// [`Knock::Unready`] on [`NO_TEXTURES_FOLDER`] and post none of the three; the
    /// record below is of a step that had nothing to upload with and wore the seeded
    /// pair anyway. [`Context::new`]'s own mapping of a [`SeededShirt`] onto the
    /// context is witnessed separately by `the_context_carries_the_pair_the_grid_seeded`.
    #[tokio::test]
    async fn the_clothes_step_wears_then_posts_then_asks_the_region_twice() {
        let (mut owner, mut chat, sim_owner, sim_chat) = two_viewers().await;
        // Taken before `chat` is borrowed mutably by the step, and it is the address
        // the rebroadcast has to reach: the other viewer's circuit, which the pin's
        // rebroadcast is the only traffic on.
        let observer = chat.local_addr().unwrap();
        let (region, region_task) = clothes_region(sim_owner, sim_chat, &uploaded(), observer);
        let context = Context::seeded(reqwest::Client::new(), seeded_shirt());
        let harness = shirt_harness();
        let mut built = Built::default();
        let Some(step) = Step::find("change-clothes") else {
            panic!("the walk's own table names no change-clothes step");
        };
        let heard =
            unwrap_heard(knock(&harness, &mut owner, &mut chat, step, &mut built, &context).await);
        region_task.abort();

        // The row is the second probe's, and it is a 382 and not the rebroadcast: the
        // look is a precondition and the claim is what the region **kept**.
        assert_eq!(
            heard.answer.as_deref(),
            Some("AgentWearablesUpdate"),
            "the region's stored set did not answer the step, wrong {:?} and error {:?}",
            heard.wrong,
            heard.error
        );
        assert_eq!(heard.wrong, None, "the region answered with a wrong reply");
        assert_eq!(
            heard.error, None,
            "a circuit failed and ended the wait early"
        );

        // The item came from the seed and from nothing else: the context carries the
        // pair the harness hands the walk, and no folder and no capability with it. An
        // arm that still uploaded one had nowhere to upload it to, so the three posts
        // below can only have come from the seed.
        assert_eq!(context.textures, None, "a folder came back with the seed");
        assert_eq!(
            context.upload_cap, None,
            "a capability came back with the seed"
        );
        assert_eq!(
            context.shirt.as_ref().map(|worn| (worn.item, worn.asset)),
            Some((CLOTHES_ITEM, CLOTHES_ASSET)),
            "the context did not carry the seeded pair the region resolved"
        );

        let arrived = region.lock().unwrap();
        let wearing = distinct_posts::<AgentIsNowWearing>(&arrived);
        let bakes = distinct_posts::<AgentSetAppearance>(&arrived);
        let asked = distinct_posts::<AgentWearablesRequest>(&arrived);

        // One wearing, of the one item the grid seeded, into the one slot the step's
        // readers ask about. The three are the pin's and not this test's:
        // `HandlerAgentIsNowWearing` passes `WearableData[i].WearableType` through
        // unmapped (`LLClientView.cs` 9364, 9374-9375) and `AvatarWearable.SHIRT` is 4
        // (`AvatarWearable.cs` 50-55), which
        // `the_capture_puts_the_pin_s_shirt_asset_in_the_slot_this_step_asks_about`
        // ties to a reference region's own reply.
        assert_eq!(
            wearing.len(),
            1,
            "the step wore an item {} times for one change of clothes",
            wearing.len()
        );
        assert_eq!(
            wearing[0].wearable_data.len(),
            1,
            "the step wore {} items in one 383",
            wearing[0].wearable_data.len()
        );
        assert_eq!(
            wearing[0].wearable_data[0].item_id, CLOTHES_ITEM,
            "the 383 names an item the grid never seeded"
        );
        assert_eq!(
            wearing[0].wearable_data[0].wearable_type, WORN_SLOT,
            "the 383 puts the item in a slot neither probe asks about"
        );
        assert_eq!(
            wearing[0].agent_data.agent_id, ORACLE_AGENT,
            "the 383 is for an agent that is not the walker"
        );
        assert!(!bakes.is_empty(), "the bake pass never went out");

        // The bake the post carries, which is the fixture's own entry and not a
        // re-encoding of it: the region stores the conversion the viewer baked, and a
        // step that posted anything else would still be answered by this stand-in.
        assert_eq!(
            bakes[0].object_data.texture_entry,
            unhex(INCOMING_HEX).expect("the fixture's entry unhexes"),
            "the post is not the recorded bake pass"
        );

        // The order on the wire, which is the viewer's and not this test's. The item
        // goes on before the bake that shows it -- the 383 is what says a change of
        // clothes happened, and the bake alone is an `AgentSetAppearance` the region
        // stores whether or not anything was worn -- and neither goes out after the
        // question, which the region can only answer from the set the first two changed.
        // Positions of the first datagrams of each kind, and a resend cannot move one:
        // it reuses the sequence it was sent under.
        let wearing_at = arrived
            .iter()
            .position(|packet| packet.id == AgentIsNowWearing::ID)
            .expect("no 383 went out");
        let bake_at = arrived
            .iter()
            .position(|packet| packet.id == AgentSetAppearance::ID)
            .expect("no bake post went out");
        let asked_at = arrived
            .iter()
            .position(|packet| packet.id == AgentWearablesRequest::ID)
            .expect("no 381 went out");
        assert!(
            wearing_at < bake_at,
            "the bake went out at {bake_at}, ahead of the wearing at {wearing_at}"
        );
        assert!(
            bake_at < asked_at,
            "the first question went out at {asked_at}, ahead of the bake at {bake_at}"
        );

        // Two questions, and the second is FIX 3. The region resolves the asset only
        // when the deferred save runs, which is five seconds out against a 382 that
        // goes out four seconds after its request, so the first reply lands around the
        // save and cannot be asked to carry a resolved pair. A step that asked once
        // would record the item with no asset beside it and call the step done.
        assert_eq!(
            asked.len(),
            2,
            "the step asked the region {} time(s) and the second question is the one \
             that compares the resolved pair",
            asked.len()
        );
        assert!(
            asked
                .iter()
                .all(|request| request.agent_data.agent_id == ORACLE_AGENT),
            "the step asked about another agent's worn set"
        );
    }

    /// A walk the grid seeded no second shirt for ends `Unready` in the seed's own
    /// words, and nothing goes out on the circuit.
    ///
    /// [`knock`]'s arm returns the reason before [`clothes`] is called, so the claim is
    /// an absence: no 383, no bake and no 381. The reason the branch exists is the
    /// second probe. The step compares the asset the region resolved for the item
    /// against the asset the seed stored on it, and a walk that was seeded nothing left
    /// nothing to compare against -- a row that said the clothes step ran would be a
    /// PASS for a step that never ran. [`Knock::Unready`] and not
    /// [`Knock::Untried`] is the right shape because the walk does do the step and the
    /// region would have answered it: the grid seeded the shirt, and only this run's
    /// seed is missing.
    ///
    /// A live first-hour run cannot reach this branch. `grid.rs` seeds after the two
    /// accounts exist and before any region starts, and a seed that failed stops the
    /// run with its own reason rather than becoming a row. [`Context::unready`] is the
    /// test-only door, and the brief's alternative -- a MISSING the gaps list could
    /// excuse -- is the thing it refuses.
    #[tokio::test]
    async fn the_clothes_step_is_unready_when_the_grid_seeded_no_shirt() {
        let (mut owner, mut chat, sim_owner, sim_chat) = two_viewers().await;
        let observer = chat.local_addr().unwrap();
        let (region, region_task) = clothes_region(sim_owner, sim_chat, &uploaded(), observer);
        let context = Context::unready(reqwest::Client::new());
        let harness = shirt_harness();
        let mut built = Built::default();
        let Some(step) = Step::find("change-clothes") else {
            panic!("the walk's own table names no change-clothes step");
        };
        let reason = match knock(&harness, &mut owner, &mut chat, step, &mut built, &context).await
        {
            Knock::Unready(reason) => reason,
            // `Knock` derives no `Debug`, so the other five arms are named together
            // rather than printed, as [`unwrap_heard`] does. The one that matters is
            // [`Knock::Untried`]: a walk with no builder for the door is the shape a
            // run with no seed could be mistaken for.
            Knock::Sent(_)
            | Knock::Untried(_)
            | Knock::Heard(_)
            | Knock::Fetched(_)
            | Knock::Refused(_) => {
                panic!("the step knocked on a door it had nothing to work with")
            }
        };
        // Read before the task is stopped, so that the record below is of a region
        // that was still reading when the step ended and not of one that had already
        // been told to stop.
        let arrived = region_read(region.clone()).await;
        region_task.abort();

        assert_eq!(
            reason, NO_SEEDED_SHIRT,
            "the step ended on another unready reason and not on the seed's"
        );

        // And the circuit carries none of the step's three posts. `arrived` was read
        // above, before the task was stopped, and [`region_read`] waited for the
        // `UseCircuitCode` [`Session::connect`] sends, so an empty record of them is
        // not a region the runtime had not scheduled yet.
        assert!(
            !arrived.is_empty(),
            "the region read nothing at all, so the absence below proved nothing"
        );
        for (name, count) in [
            (
                "AgentIsNowWearing",
                distinct_posts::<AgentIsNowWearing>(&arrived).len(),
            ),
            (
                "AgentSetAppearance",
                distinct_posts::<AgentSetAppearance>(&arrived).len(),
            ),
            (
                "AgentWearablesRequest",
                distinct_posts::<AgentWearablesRequest>(&arrived).len(),
            ),
        ] {
            assert_eq!(
                count, 0,
                "the step posted {count} {name} on a walk the grid seeded no shirt for"
            );
        }
    }

    /// The region answers the second probe with the asset the account already wore,
    /// and the step says so. FIX 3's **asset** half.
    ///
    /// The seeded item is real and the region stores it, so [`resolved_read`] finds the
    /// layer and reads the asset beside it -- and the asset is
    /// [`PIN_DEFAULT_SHIRT_ASSET`], the one `UserAccountService.CreateDefaultAppearanceEntries`
    /// stores on the new account's own shirt at 931 and the one a region that resolved
    /// the slot from what it already had would name back. Before FIX 3 the step could
    /// not tell the two apart: its item was a texture whose asset id the pin copies
    /// without reading its type (`AvatarFactoryModule.cs` 966-970), so a region
    /// answering with any asset at all was answering with *an* asset and the comparison
    /// had no reference. This is the half of the pair that only a real seeded asset can
    /// show, and it is the reason the grid seeds an asset and not only an item.
    ///
    /// Both ids are asserted beside `wrong`, because a note that named only the asset
    /// the region resolved to cannot be read against a note from the other server: the
    /// reader cannot tell which of the two ids is the one the seed stored.
    ///
    /// [`first_hour::STEP_WAIT`] runs out rather than the wrong reply ending the wait,
    /// because a [`Read::Wrong`] leaves a wait running by design -- the same reason
    /// `the_second_probe_is_the_one_that_compares_the_pair`'s sub-cases do -- so this
    /// costs that wait and `answer` is asserted beside `wrong` and `error`.
    #[tokio::test]
    async fn the_clothes_step_rejects_the_asset_the_account_already_wore() {
        let (mut owner, mut chat, sim_owner, sim_chat) = two_viewers().await;
        to_circuit_at(
            &sim_chat,
            &chat,
            &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS),
            1,
        )
        .await;
        // The first probe: the seeded item, with no asset beside it yet.
        to_circuit_at(
            &sim_owner,
            &owner,
            &worn_update(
                ORACLE_AGENT,
                ORACLE_SESSION,
                1,
                &[(WORN_SLOT, CLOTHES_ITEM, NIL_ASSET)],
            ),
            1,
        )
        .await;
        // The second: the same item, resolved -- to the shirt the account already wore.
        to_circuit_at(
            &sim_owner,
            &owner,
            &worn_update(
                ORACLE_AGENT,
                ORACLE_SESSION,
                2,
                &[(WORN_SLOT, CLOTHES_ITEM, PIN_DEFAULT_SHIRT_ASSET)],
            ),
            2,
        )
        .await;
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &uploaded()).await);
        assert_eq!(
            heard.answer, None,
            "the region resolved the slot to the account's old asset and the step called it the \
             seeded one, wrong {:?} and error {:?}",
            heard.wrong, heard.error
        );
        let wrong = heard
            .wrong
            .unwrap_or_else(|| panic!("the wrong reply was recorded and not named"));
        assert!(
            wrong.contains(&PIN_DEFAULT_SHIRT_ASSET.to_string()),
            "the note does not name the asset the region resolved to \
             ({PIN_DEFAULT_SHIRT_ASSET}): {wrong}"
        );
        assert!(
            wrong.contains(&CLOTHES_ASSET.to_string()),
            "the note does not name the asset the seed stored on the item \
             ({CLOTHES_ASSET}): {wrong}"
        );
        assert_eq!(
            heard.error, None,
            "a circuit failed and ended the wait early"
        );
    }

    /// The region answers both probes with the item the account already wore, and the
    /// step says so. FIX 3's **item** half.
    ///
    /// [`clothes`] asks the first probe for the seeded item and the region names the
    /// pin's default-shirt item in the slot instead, so [`worn_read`] finds no layer
    /// naming what it asked for and hands [`not_stored`] the listing. The note carries
    /// the slot's own contents -- the old item among them -- and the item the step was
    /// looking for beside them. Nothing was ever resolved, because nothing the region
    /// held was the item the viewer said it was wearing.
    ///
    /// The step ends on the **first** probe's words: [`clothes`] sends the second only
    /// after the first answers, and this one never does. Both replies are seeded
    /// anyway, because a real region answers both probes the same way here and a
    /// stand-in that answered the second differently would be answering a question the
    /// step never asks.
    ///
    /// [`PIN_DEFAULT_SHIRT_ITEM`] is the pin's `DEFAULT_SHIRT_ITEM` (`AvatarWearable.cs`
    /// 90, used at 250) and not necessarily this account's shirt item -- 930 builds
    /// that one with `new InventoryItemBase(UUID.Random(), principalID)`. What this
    /// negative witnesses is that the step rejects a pair it was not given, and not
    /// that it rejects this particular account's row.
    #[tokio::test]
    async fn the_clothes_step_rejects_the_item_the_account_already_wore() {
        let (mut owner, mut chat, sim_owner, sim_chat) = two_viewers().await;
        to_circuit_at(
            &sim_chat,
            &chat,
            &rebroadcast(ORACLE_AGENT, &VISUAL_PARAMS),
            1,
        )
        .await;
        for sequence in [1, 2] {
            to_circuit_at(
                &sim_owner,
                &owner,
                &worn_update(
                    ORACLE_AGENT,
                    ORACLE_SESSION,
                    sequence,
                    &[(WORN_SLOT, PIN_DEFAULT_SHIRT_ITEM, PIN_DEFAULT_SHIRT_ASSET)],
                ),
                sequence,
            )
            .await;
        }
        let heard =
            unwrap_heard(clothes(&mut owner, &mut chat, &mut Built::default(), &uploaded()).await);
        assert_eq!(
            heard.answer, None,
            "the region held the account's old item and the step called it the seeded one, wrong \
             {:?} and error {:?}",
            heard.wrong, heard.error
        );
        let wrong = heard
            .wrong
            .unwrap_or_else(|| panic!("the first probe's listing was not named"));
        assert!(
            wrong.contains(&PIN_DEFAULT_SHIRT_ITEM.to_string()),
            "the note does not name the item the slot holds \
             ({PIN_DEFAULT_SHIRT_ITEM}): {wrong}"
        );
        assert!(
            wrong.contains(&CLOTHES_ITEM.to_string()),
            "the note does not name the item the step asked for ({CLOTHES_ITEM}): {wrong}"
        );
        assert_eq!(
            heard.error, None,
            "a circuit failed and ended the wait early"
        );
    }

    #[test]
    fn the_mesh_offer_carries_one_instance_naming_one_mesh() {
        // Every figure below is written out and not read off the constant the offer
        // reads. `offer` and `resources` build the request *from* those constants, so
        // an assertion that names the same one on both sides is an identity: it holds
        // whatever the constant is changed to, and the change it was written to
        // refuse goes through green.
        // `the_shirt_update_carries_the_transaction_the_type_and_the_nibble` above
        // records this module having made that mistake once already, and
        // `the_offer_asks_the_masks_the_completion_echoes` is the shape the fix took
        // there -- the literal in the assertion and the constant pinned to it beside.
        let request = offer(Uuid::from_u128(3), true).expect("the offer builds");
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
        // One instance naming a mesh is priced through the arm at `MeshCost.cs`
        // 273-278 that reads the asset's own cost, and not through the arm at 280-285
        // that needs no geometry. What this assertion witnesses is that the offer
        // carries half a metre on each axis and not another figure; that half a metre
        // is inside the two bounds `MeshModelCost` applies -- a side below
        // `PrimScaleMin` is skipped at 246-251 and one above `NonPhysicalPrimScaleMax`
        // is refused at 253-257, the two defaults being 0.001 m and 256 m at
        // `MeshCost.cs` 93-94 -- is the claim `MESH_SCALE`'s own doc makes, and no
        // assertion here can redden on it. The price is 0 through either arm:
        // `meshsfee` is `primCreationCost` alone (290) and both factors ship at
        // `0.0f` (57, 59).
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
        // `position` and `rotation` are read the same unguarded way at `:965-967`. The
        // rotation is witnessed by the pattern below it, and the position is now too:
        // `as_vec3` reads a missing key as `[0.0, 0.0, 0.0]` (`lib.rs` 626-633, through
        // `at`, which answers `Llsd::Undef` for anything that is not an array), and this
        // instance's position *is* the origin, so the accessor alone cannot tell an
        // absent key from one that sits at zero. The variant check carries the presence
        // and the shape, the accessor the value.
        assert!(
            matches!(instances[0].get("position"), Llsd::Array(_)),
            "`:965` casts the position to a vector with no guard"
        );
        assert_eq!(instances[0].get("position").as_vec3(), [0.0, 0.0, 0.0]);
        let orientation = instances[0].get("rotation");
        let Llsd::Array(axes) = orientation else {
            panic!("the mesh offer's instance carried no rotation");
        };
        assert_eq!(axes.len(), 4, "a quaternion, not a vector");
        // One mesh and no texture, and the two lists are what the pin reads to build
        // the prim: `mesh_list` becomes one stored mesh asset per entry (828-852) and
        // `texture_list` one texture per entry (781-784). Neither list rezzes
        // anything. The instance names the first mesh, so the lookup at 916 finds the
        // asset 851 stored and 919 builds a mesh prim; with an empty list and no index
        // it would find nothing and 925 would fall back to a box, which is the hole
        // this assertion closes. The six empty faces keep the white texture's defaults,
        // every `TryGet*` at 936-958 missing. What is left is one part in a group
        // (1040-1047), serialised into the asset's bytes at 1085 and stored at
        // 1100-1103 with one inventory item.
        let Llsd::Array(meshes) = block.get("mesh_list") else {
            panic!("the mesh offer carried no mesh list");
        };
        assert_eq!(meshes.len(), 1, "one mesh asset, and the instance names it");
        let Llsd::Array(textures) = block.get("texture_list") else {
            panic!("the mesh offer carried no texture list");
        };
        assert!(textures.is_empty(), "the upload carries no texture");
        // Matched on the variant and not read through `as_i32`: an absent key answers
        // `Llsd::Undef` (`lib.rs` 461-465) and `as_i32` reads Undef as `0` (480-495),
        // and `0` is the very index this asserts, so the comparison was true of an
        // instance that named no mesh at all. Measured, not argued: deleting the
        // `mesh` insert left this module green.
        assert!(
            matches!(instances[0].get("mesh"), Llsd::Integer(0)),
            "the index 913 reads and 916 checks against the stored assets"
        );
        assert!(
            matches!(meshes[0], Llsd::Binary(_)),
            "848 takes the entry's bytes with AsBinary, so the entry is a binary value"
        );
        assert_eq!(block.get("metric").as_str(), "m");
        // The texture's offer carries no model information at all, and names itself
        // the way the harness's own upload does.
        let texture = offer(Uuid::from_u128(3), false).expect("the offer builds");
        assert_eq!(texture.get("asset_type").as_str(), "texture");
        assert_eq!(texture.get("inventory_type").as_str(), "texture");
        assert_eq!(texture.get("name").as_str(), "Ferroan Harness Texture");
        assert!(matches!(texture.get("asset_resources"), Llsd::Undef));
        assert_eq!(
            texture.get("next_owner_mask").as_u32(),
            0x0008_e000,
            "the mask the shirt step echoes back"
        );
        // Matched on the variant, not read through `as_u32`: zero is both what these two
        // masks assert and what a key the offer never inserted reads as.
        assert!(
            matches!(texture.get("group_mask"), Llsd::Integer(0)),
            "the texture offer carries the group mask"
        );
        assert!(
            matches!(texture.get("everyone_mask"), Llsd::Integer(0)),
            "and the everyone mask"
        );
    }

    /// One block of the asset, checked the way both readers check it: the two bytes
    /// they skip, the stored block's header byte, its length and its complement, and
    /// then the payload's own length against the length of the block.
    fn mesh_payload(asset: &[u8], head: usize, offset: i32, size: i32) -> &[u8] {
        let start = head + usize::try_from(offset).expect("a non-negative offset");
        let end = start + usize::try_from(size).expect("a non-negative size");
        let block = asset
            .get(start..end)
            .expect("the block lies inside the asset");
        assert_eq!(
            &block[..2],
            &[0x78, 0x9C],
            "the two bytes both readers skip"
        );
        assert_eq!(block[2], 0x01, "one stored block, BFINAL set and BTYPE 00");
        let len = u16::from_le_bytes([block[3], block[4]]) as usize;
        assert_eq!(
            u16::from_le_bytes([block[5], block[6]]),
            !(len as u16),
            "the length and its complement agree"
        );
        assert_eq!(
            7 + len,
            block.len(),
            "the payload is the whole of the block"
        );
        &block[7..]
    }

    /// Quantised points through a domain, which is the map `Meshmerizer.cs` 266-279
    /// applies and `crates/ferroan-physics/src/mesh.rs` 463-480 reproduces.
    fn unpack_points(bytes: &[u8], min: [f32; 3], max: [f32; 3]) -> Vec<[f32; 3]> {
        bytes
            .as_chunks::<6>()
            .0
            .iter()
            .map(|point| {
                let axis = |at: usize, low: f32, high: f32| {
                    let value = u16::from_le_bytes([point[at], point[at + 1]]);
                    low + (high - low) * f32::from(value) / f32::from(u16::MAX)
                };
                [
                    axis(0, min[0], max[0]),
                    axis(2, min[1], max[1]),
                    axis(4, min[2], max[2]),
                ]
            })
            .collect()
    }

    /// Corner indices, which are raw and carry no domain.
    fn unpack_indices(bytes: &[u8]) -> Vec<[u16; 3]> {
        bytes
            .as_chunks::<6>()
            .0
            .iter()
            .map(|face| {
                [
                    u16::from_le_bytes([face[0], face[1]]),
                    u16::from_le_bytes([face[2], face[3]]),
                    u16::from_le_bytes([face[4], face[5]]),
                ]
            })
            .collect()
    }

    /// The blob `resources` puts in `mesh_list`, read back the way the reference reads
    /// it: the header as LLSD binary, then each block's two skipped bytes, its stored
    /// deflate header and its payload.
    ///
    /// What this witnesses is the shape of the asset and the arithmetic the pricer does
    /// with it -- that the offsets are relative to the end of the header and not to the
    /// start of the asset (`MeshCost.cs` 401), that both blocks lie inside it, that
    /// `high_lod` inflates to an array and `physics_convex` to a map, and that each
    /// carries the keys whose absence the pricer turns into a refusal: 442-446 for a
    /// missing convex block, 478-482 for a missing LOD one, 615-624 for a submesh with
    /// no `Position` or no `TriangleList`, 671-677 for a convex map with no
    /// `BoundingVerts`.
    ///
    /// It does not witness that .NET's `DeflateStream` inflates a stored block, and it
    /// must not: a test that read the payload back with this crate's own decoder would
    /// be checking the encoder against itself, and the pinned assembly is not a build
    /// input for this crate, so no test here can carry that witness. It was measured
    /// once instead, by a scratch probe that loads the reference tree's prebuilt
    /// assemblies reflectively and builds nothing in it; `docs/found/Q937.md` records
    /// the figures and the two traps behind them.
    #[test]
    fn the_uploaded_mesh_asset_is_the_shape_the_pricer_reads() {
        let asset = mesh_asset().expect("the mesh asset builds");
        let (header, head) = ferroan_llsd::from_binary(&asset).expect("the header parses");
        assert_eq!(head, 110, "the length MeshCost.cs 401 takes as start");
        assert_eq!(
            asset.len(),
            562,
            "110 of header, 286 of LOD block, 166 of convex"
        );
        let entries = header.as_map().expect("the header is a map");
        assert_eq!(
            entries.len(),
            2,
            "the two blocks the pricer requires and no others"
        );
        for (key, offset, size) in [("high_lod", 0, 286), ("physics_convex", 286, 166)] {
            // Required to be there before their values are compared: `high_lod` starts
            // at 0, and a field the block never carried reads as 0 too, so the pair
            // below would hold for a header naming neither field of either block.
            assert!(
                header.get(key).has("offset") && header.get(key).has("size"),
                "{key} names a block carrying both fields MeshCost.cs 401 reads"
            );
            assert_eq!(
                header.get(key).get("offset").as_i32(),
                offset,
                "{key} starts here"
            );
            assert_eq!(
                header.get(key).get("size").as_i32(),
                size,
                "{key} is this long"
            );
        }
        // The LOD block is an array of submeshes: `:606` casts it with no guard, and a
        // block that inflates to a map throws out of the pricer rather than being
        // refused. One submesh, because `:625` counts a side per submesh and
        // `BunchOfCaps.cs` 919 hands that count to `CreateMesh`.
        let (lod, _) =
            ferroan_llsd::from_binary(mesh_payload(&asset, head, 0, 286)).expect("it parses");
        let Llsd::Array(submeshes) = lod else {
            panic!("606 casts the LOD block to an array");
        };
        assert_eq!(submeshes.len(), 1, "one submesh holds the whole cube");
        let sub = &submeshes[0];
        let domain = sub.get("PositionDomain");
        // `Min` matched on the variant and not read through `as_vec3`, which answers
        // `[0.0, 0.0, 0.0]` for a key that is not there and the origin is what this
        // corner holds. The shape is the one `MeshOracle.cs` 314-316 writes and
        // `crates/ferroan-physics/src/mesh.rs` 335-337 reads, where an absent `Min`
        // becomes the origin without a word and every corner is scaled against it.
        assert!(
            matches!(domain.get("Min"), Llsd::Array(_)),
            "the submesh names its lower corner"
        );
        assert_eq!(domain.get("Min").as_vec3(), [0.0, 0.0, 0.0]);
        assert_eq!(domain.get("Max").as_vec3(), [1.0, 1.0, 1.0], "a unit cube");
        assert_eq!(
            sub.get("Position").as_binary().len(),
            48,
            "eight corners at six bytes"
        );
        assert_eq!(
            sub.get("TriangleList").as_binary().len(),
            72,
            "twelve faces at six bytes"
        );
        // The convex block is a map: `:664` casts it with no guard and `:671-677` needs
        // `BoundingVerts` in it. Three keys and not five, so `HullList` and `Positions`
        // are absent -- `:679-692` has that read commented out and nothing on the upload
        // path asks for a hull.
        let (convex, _) =
            ferroan_llsd::from_binary(mesh_payload(&asset, head, 286, 166)).expect("it parses");
        assert!(convex.is_map(), "664 casts the convex block to a map");
        assert_eq!(
            convex.as_map().expect("a map").len(),
            3,
            "Min, Max and BoundingVerts, and no hull list"
        );
        assert_eq!(
            convex.get("BoundingVerts").as_binary().len(),
            48,
            "the eight corners"
        );
        assert!(
            matches!(convex.get("Min"), Llsd::Array(_)),
            "the convex block names its lower corner, as MeshOracle.cs 327 does"
        );
        assert_eq!(convex.get("Min").as_vec3(), [0.0, 0.0, 0.0]);
        assert_eq!(
            convex.get("Max").as_vec3(),
            [1.0, 1.0, 1.0],
            "the same cube as the LOD"
        );
    }

    /// A block is the two bytes every reader skips and then one stored deflate block,
    /// and the length field is the ceiling on what a block can carry.
    #[test]
    fn a_mesh_block_is_two_skipped_bytes_and_one_stored_block() {
        let payload = [0x62u8, 0x00, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(
            mesh_block(&payload).expect("the block builds"),
            vec![
                0x78, 0x9C, 0x01, 0x06, 0x00, 0xF9, 0xFF, 0x62, 0x00, 0x00, 0x00, 0x01, 0x00
            ],
            "the skipped bytes, BFINAL and BTYPE 00, the length, its complement, the payload"
        );
        assert!(
            mesh_block(&vec![0u8; MESH_BLOCK_MAX]).is_ok(),
            "the ceiling itself still fits"
        );
        assert!(
            mesh_block(&vec![0u8; MESH_BLOCK_MAX + 1]).is_err(),
            "one byte past the length field is refused and not wrapped"
        );
    }

    /// Every face of the uploaded cube points away from its centre.
    ///
    /// The corners are decoded out of the packed bytes and not read off `MESH_CORNERS`:
    /// three little-endian `u16` per point through the submesh's domain. A face whose
    /// normal points at the centre is stored, priced and rezzed inward, and nothing on
    /// the upload path says so -- the pricer counts triangles at `MeshCost.cs` 621 and
    /// never looks at where they point. The literal corners below are the eight ends of
    /// the unit cube written out, which is also where a byte-order slip shows: read
    /// big-endian, `u16::MAX` becomes 255 and lands at 0.0039 rather than at the
    /// domain's upper bound.
    #[test]
    fn every_face_of_the_uploaded_cube_points_away_from_its_centre() {
        let asset = mesh_asset().expect("the mesh asset builds");
        let (_, head) = ferroan_llsd::from_binary(&asset).expect("the header parses");
        let (lod, _) =
            ferroan_llsd::from_binary(mesh_payload(&asset, head, 0, 286)).expect("it parses");
        let Llsd::Array(submeshes) = lod else {
            panic!("606 casts the LOD block to an array");
        };
        let sub = &submeshes[0];
        let min = sub.get("PositionDomain").get("Min").as_vec3();
        let max = sub.get("PositionDomain").get("Max").as_vec3();
        let corners = unpack_points(sub.get("Position").as_binary(), min, max);
        let expected = [
            [0.0_f32, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        assert_eq!(
            corners.len(),
            expected.len(),
            "eight corners and no duplicates"
        );
        for corner in expected {
            assert!(
                corners
                    .iter()
                    .any(|point| (0..3).all(|axis| (point[axis] - corner[axis]).abs() < 1e-6)),
                "the asset does not carry the corner {corner:?}"
            );
        }
        let faces = unpack_indices(sub.get("TriangleList").as_binary());
        assert_eq!(faces.len(), 12, "twelve faces, two per side");
        let edge =
            |from: [f32; 3], to: [f32; 3]| [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let centre = [0.5_f32, 0.5, 0.5];
        for face in &faces {
            for corner in face {
                assert!(
                    usize::from(*corner) < corners.len(),
                    "the face {face:?} names a corner the asset does not carry"
                );
            }
            let [a, b, c] = [
                corners[usize::from(face[0])],
                corners[usize::from(face[1])],
                corners[usize::from(face[2])],
            ];
            let (u, v) = (edge(a, b), edge(a, c));
            let normal = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let middle = [
                (a[0] + b[0] + c[0]) / 3.0,
                (a[1] + b[1] + c[1]) / 3.0,
                (a[2] + b[2] + c[2]) / 3.0,
            ];
            let outward = [
                middle[0] - centre[0],
                middle[1] - centre[1],
                middle[2] - centre[2],
            ];
            let along: f32 = normal.iter().zip(outward).map(|(n, o)| n * o).sum();
            assert!(
                along > 0.0,
                "the face {face:?} points inward: {normal:?} against {outward:?}"
            );
        }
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
        // at `fetch_caps.rs` 1133-1134 — a FAIL and not a MISSING, so no gaps line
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
        // (`fetch_caps.rs` 977-984) and answers zeros.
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
        let context = Context::new(reqwest::Client::new(), &login_with_textures(), &caps, None);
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

    /// [`Context::new`] carries the pair the grid seeded, and carries nothing when the
    /// grid seeded none.
    ///
    /// This is the one test of that mapping. The live wiring -- `super::run` handing
    /// `Harness.shirt` in -- cannot be driven without a region, so the end-to-end test
    /// builds its context with [`Context::seeded`] and walks the pair through the arm
    /// beside it; what that leaves unwitnessed is this line, where a `SeededShirt`
    /// becomes an [`Uploaded`]. The two halves are deliberately built by different
    /// constructors, so a mapping that dropped the asset or swapped the two ids reddens
    /// here and `the_clothes_step_wears_then_posts_then_asks_the_region_twice` reddens
    /// on the arm, and neither can pass on the other's behalf.
    ///
    /// The `None` half is the same line read the other way, and it is the one
    /// `the_clothes_step_is_unready_when_the_grid_seeded_no_shirt` depends on: a run
    /// that seeded nothing must reach the arm with nothing in the context rather than
    /// with a shirt of zeros in it.
    #[test]
    fn the_context_carries_the_pair_the_grid_seeded() {
        let caps = HashMap::new();
        let context = Context::new(
            reqwest::Client::new(),
            &login_with_textures(),
            &caps,
            Some(&seeded_shirt()),
        );
        assert_eq!(
            context.shirt.as_ref().map(|worn| (worn.item, worn.asset)),
            Some((CLOTHES_ITEM, CLOTHES_ASSET)),
            "the grid seeded a shirt and the context did not carry the pair"
        );
        let bare = Context::new(reqwest::Client::new(), &login_with_textures(), &caps, None);
        assert!(
            bare.shirt.is_none(),
            "a run the grid seeded no shirt for got one anyway"
        );
    }
}
