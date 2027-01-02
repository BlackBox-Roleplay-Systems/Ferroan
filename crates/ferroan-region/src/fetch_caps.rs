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
//   Source/OpenSim.Capabilities.Handlers/FetchInventory/FetchInvDescHandler.cs
//   Source/OpenSim.Capabilities.Handlers/FetchInventory/FetchLibDescHandler.cs
//   Source/OpenSim.Capabilities.Handlers/FetchInventory/FetchInventory2Handler.cs
//   Source/OpenSim.Capabilities.Handlers/FetchInventory/FetchLib2Handler.cs
//   Source/OpenSim.Capabilities.Handlers/GetAssets/GetAssetsHandler.cs
//   Source/OpenSim.Framework/InventoryItemBase.cs (ToLLSDxml)
//   Source/OpenSim.Framework/Util.cs (TryParseHttpRange)
//   Source/OpenSim.Framework/ScriptCompileTarget.cs (ForViewer)
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//   KanikaBreed/OpenSim-Tranquillity @ 40432e0f83d3802434f898a4e28687bd977d5cf5
// The FetchInventory2 and FetchLib2 method check follows
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleOSDMapHandler.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/FetchInventory2Module.cs
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// The upload cap's money path follows
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//     (`NewAgentInventoryRequest` 510–514, 543, 546–585 and 634,
//      `UploadCompleteHandler` 688–697 and 1158–1171)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (`AddUploadedInventoryItem` 588–593)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The two agent-inventory savers (Q857) follow
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/UpdateItemAsset.cs
//     (`UpdateInventoryItemAsset` 51-140 with `MaxDataSize` 10000000 at 131,
//      `ItemAssetType` 145-155 and the `ItemUpdater` class 387-465)
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//     (`RegisterInventoryServiceHandlers` 240-300)
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//     (`CapsUpdateInventoryItemAsset` 322-420)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (`CapsUpdateItemAsset` 743-757, the agent arm, and
//      `StoreScriptCompileTarget` 721-731 with `SaveTargetHere` 314-315 and
//      `ScriptEngineCodeFor` 294-308)
//   Source/OpenSim.Framework/ScriptCompileTarget.cs
//     (`ScriptCompileTargets` 39-166, the target a save keeps in the item's
//      flags, and `ScriptEngineChoices` 187-262)
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleOSDMapHandler.cs (`Handle` 88-133)
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleBinaryHandler.cs (`Handle` 88-152)
//   Source/OpenSim.Capabilities/LLSDHelpers.cs (`SerialiseLLSDReply` 39-53)
//   Source/OpenSim.Capabilities/LLSDAssetUploadResponse.cs (the error and response classes)
//   Source/OpenSim.Capabilities/LLSDAssetUploadComplete.cs
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpResponse.cs
//     (`DefaultContentType` 10 and the header the wire carries at 262)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Inventory and asset capabilities. User inventory and asset bytes come from
//! Robust. The library is the in-process Nini tree. Requests past the folder,
//! item, asset and LLSD bounds are refused rather than truncated. Each offered
//! uploader path stays until that upload is posted or its 120 second timer
//! fires, including a path whose bytes are still being stored. Dropping the
//! POST clears that slot. An agent may hold more than one, up to 8, and the
//! region keeps at most 128. A mesh fee keeps its URL; the model POST stores
//! nothing. The name is shortened to 64 characters and the description to
//! 128, which is what the inventory columns keep. The stored asset's
//! description is empty. The capability body stays on the 8 MiB bound.
//!
//! An upload's price is the money module's `UploadCharge` (Q708): 0 on the
//! shipped module, and 0 with no module registered at all, the two null
//! paths the pin takes. A priced upload whose module answers not-covered is
//! refused at the offer (`BunchOfCaps.cs` 570) and again when the bytes
//! arrive (692), and the module's `ApplyUploadCharge` runs after the asset
//! stores and before the inventory item is added
//! (`Scene.Inventory.cs` 591). The mesh fee keeps its zero price: the pin
//! prices a mesh through `MeshModelCost`, which this stub does not compute.

#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapExchange, CapService, UploaderRoutes};
use ferroan_diag::{
    self, INVENTORY_FETCH_FOLDERS, INVENTORY_FETCH_ITEMS, INVENTORY_FETCH_LLSD, Kind,
    REGION_SAVE_AGENT_UPLOADS, REGION_SAVE_COMPILE_TARGET, REGION_SAVE_LLSD,
    REGION_SAVE_PENDING_UPLOADS, REGION_SAVE_TASK_REQUESTS, REGION_SAVE_UPLOAD_BYTES,
};
use ferroan_llsd::{Llsd, from_xml, to_xml};
#[cfg(test)]
use ferroan_scene::{InventoryItem, ObjectGroup, ObjectPart, blank_item, blank_part};
use ferroan_scene::{
    ViewerAlert,
    money::{MoneyModule, UploadMoney},
    notecard::INV_TYPE_NOTECARD,
    object_item_save::{
        ObjectItemCommit, ObjectItemPhase, ObjectItemRefusal, ObjectItemSave, ObjectItemSaveAnswer,
    },
};
use ferroan_scripting::{apply_save_target, save_target_here};
use ferroan_services::{Asset, content_type};
use ferroan_types::{PERM_COPY, PERM_MODIFY};
// The two masks a recorded prim's own masks are named with, which the rig's part
// builder writes and no lib code reads: the agent arm's gates take their bits from
// `SAVE_EDIT_MASK` below and the scene's from their own.
#[cfg(test)]
use ferroan_types::{PERM_ALL_AND_EXPORT, PERM_ALL_EFFECTIVE};
use uuid::Uuid;

use crate::config::{RegionConfig, ScriptEditors, StaffPermissions};
use crate::inventory::{Collection, InvFolder, InvItem, InventoryClient};
use crate::library::{Library, LibraryItem};
use crate::object_costs::deserialize_body;
use crate::remote_asset::AssetClient;
use crate::staff::StaffGate;

const MAX_FOLDERS: usize = 64;
const MAX_ITEM_IDS: usize = 256;
const MAX_LLSD: usize = 2 * 1024 * 1024;
const BAD_LIMIT: usize = 256;
const BAD_TTL: Duration = Duration::from_secs(30);
const UPLOAD_TTL: Duration = Duration::from_secs(120);
/// Waiting uploader paths across every agent. A further offer is refused.
const MAX_PENDING_UPLOADS: usize = 128;
/// Waiting paths one agent may hold. A mesh fee and a texture both stay, and
/// a sound, an animation and a snapshot fit as well. A new mesh fee drops
/// that agent's earlier waiting mesh-fee path. C# does not cap one agent.
/// This stays under [`MAX_PENDING_UPLOADS`].
const MAX_AGENT_UPLOADS: usize = 8;
/// Inventory name column, in UTF-16 code units. A character that would not
/// fit is left out whole.
const MAX_UPLOAD_NAME_UNITS: usize = 64;
/// Inventory description column, in UTF-16 code units.
const MAX_UPLOAD_DESCRIPTION_UNITS: usize = 128;
/// `ExpiringCapBase.Start(30000)` — `ItemUpdater` (`UpdateItemAsset.cs` 406)
/// expires thirty seconds after the offer, whether or not the bytes arrived.
/// `TaskInventoryScriptUpdater` 500 takes the same thirty, so the task arm's
/// savers (Q896) share this bound and not one of their own.
const SAVE_TTL: Duration = Duration::from_secs(30);
/// `SimpleBinaryHandler.MaxDataSize = 10000000` (`UpdateItemAsset.cs` 131),
/// set on the `ItemUpdater` every saver adds. A different number from the
/// baked-texture uploader's, and from `NewFileAgentInventory`'s.
const MAX_SAVE_BODY: usize = 10_000_000;
/// Ferroan's own guard on the waiting-saver list, on the numbers
/// `MAX_PENDING_UPLOADS` and `MAX_AGENT_UPLOADS` already use. The pin holds
/// none: its only bound is the thirty second expiry.
const MAX_PENDING_SAVES: usize = 128;
const MAX_AGENT_SAVES: usize = 8;
/// The compile target one script offer may name, in UTF-16 code units, measured
/// and retained trimmed. The pin bounds nothing here: `UpdateItemAsset.cs`
/// 67-69 takes the field with `OSD.AsString()` and `ScriptCompileTargets.Parse`
/// (`ScriptCompileTarget.cs` 123-133) reads it whole. Ferroan cannot retain it
/// whole, because the offer body arrives under `region.cap-body-bytes`, so the
/// text is outside-chosen, and a waiting saver holds it for `SAVE_TTL` and for
/// as many as `MAX_PENDING_SAVES` savers at once. Past the bound the offer is
/// refused rather than cut short: the rule reads the text to decide a script's
/// engine, so a cut text decides a different one, and an `engine:` target whose
/// name falls past the bound would name no engine where the pin names it.
/// `region.save-compile-target` holds the readout.
///
/// 64 is the number `MAX_UPLOAD_NAME_UNITS` already carries, and well past the
/// longest target the engine table can name (`engine:InWorldz.Phlox`, 21 units),
/// so no target a viewer sends to choose an engine reaches it.
const MAX_SAVE_TARGET_UNITS: usize = 64;
/// The six `AssetType` numbers the pin's agent-inventory savers carry, in the
/// order `UpdateItemAsset.cs` 21-49 binds them: `Notecard`, the anim-set,
/// `LSLText`, `Settings`, `Material` and `Gesture`. The anim-set's 96 is
/// `CustomInventoryType.AnimationSet` (`CustomTypes.cs` 36-40), the number the
/// commented-out call at 28 would have passed as `atype`; no
/// `OpenMetaverse.AssetType` member carries it, which is why 28 is commented
/// out. The item's own `asset_type` is the number the pin compares against
/// (`ItemAssetType`, 145-155) and the number `CreateAsset` stores
/// (`InventoryAccessModule.cs` 412).
const SAVE_ASSET_NOTECARD: i8 = 7;
const SAVE_ASSET_LSL_TEXT: i8 = 10;
const SAVE_ASSET_GESTURE: i8 = 21;
const SAVE_ASSET_SETTINGS: i8 = 56;
const SAVE_ASSET_MATERIAL: i8 = 57;
/// The item's `InvType` for the five types above, which the save's own switch
/// reads: `InventoryType.Notecard` and `InventoryType.LSL` at
/// `InventoryAccessModule.cs` 339 and 350, `InventoryType.Gesture`,
/// `InventoryType.Settings` and `InventoryType.Material` at 379, 390 and 401.
/// The anim-set's own arm (361) is `(InventoryType)CustomInventoryType.AnimationSet`,
/// 96 as well, and is unreachable: its cap's delegate is commented out
/// (`UpdateItemAsset.cs` 26-29), so the module never runs for it. The switch
/// has no default arm, so an item of any other type reaches 412 with no alert.
const SAVE_INV_NOTECARD: i32 = 7;
const SAVE_INV_LSL: i32 = 10;
const SAVE_INV_GESTURE: i32 = 20;
const SAVE_INV_SETTINGS: i32 = 25;
const SAVE_INV_MATERIAL: i32 = 26;
/// The alerts `InventoryAccessModule.CapsUpdateInventoryItemAsset` sends the
/// saving avatar. The notecard and the script each pair a refusal —
/// `SendAgentAlertMessage(text, false)` before it answers `UUID.Zero` — with a
/// `SendAlertMessage(text)` before 412 stores (341-358), and both refusals sit
/// behind `CanEditNotecard` / `CanEditScript`, which read
/// `m_bypassPermissions` (`PermissionsModule.cs` 1446 and 2086). The gesture
/// and the settings arm read `item.CurrentPermissions` directly (381, 392), so
/// no configuration admits them, and each pairs its refusal with its own
/// success text (387, 398) — the gesture's lowercase. The material arm (401)
/// reads the same bit, refuses with the **settings'** text copied (405) and
/// sends no success alert at all (408 breaks). The anim-set arm's refusal (374)
/// is unreachable, and its `{0}` placeholder is never filled.
///
/// The three the object-side arms send (Q896) are the same words from the same
/// pin methods and so the same constants: `Scene.CapsUpdateItemAsset`'s object
/// branch sends `Insufficient permissions to edit notecard` on
/// `CanEditNotecard`'s refusal (`Scene.Inventory.cs` 784) and `Notecard
/// updated` as chat on the admission (788), and
/// `Scene.CapsUpdateTaskInventoryScriptAsset` sends `Insufficient permissions
/// to edit script` on `CanEditScript`'s refusal (892). Neither refusal blocks
/// the viewer: both pass `false` as `SendAgentAlertMessage`'s `modal` argument
/// (`IClientAPI.cs` 1243), which is what [`ViewerAlert::Dialog`] carries and
/// what the recording names. The task-script arm sends no alert of its own on
/// a success: its answer carries the compile errors instead.
const SAVE_REFUSE_NOTECARD: &str = "Insufficient permissions to edit notecard";
const SAVE_REFUSE_SCRIPT: &str = "Insufficient permissions to edit script";
const SAVE_ALERT_NOTECARD: &str = "Notecard updated";
const SAVE_ALERT_SCRIPT: &str = "Script updated";
const SAVE_REFUSE_GESTURE: &str = "Insufficient permissions to edit gesture";
const SAVE_ALERT_GESTURE: &str = "gesture updated";
const SAVE_REFUSE_SETTING: &str = "Insufficient permissions to edit setting";
const SAVE_ALERT_SETTING: &str = "Setting updated";
const LSL_ON_LUAU: u32 = 0x0100_0000;
const FLAGS_FETCH2: u32 = 0xff;
const PERM_ALL: u32 = 0x8e000;
const PERM_EXPORT: u32 = 0x10000;
const PERM_TRANSFER: u32 = 0x2000;
const LLSD_MIME: &str = "application/llsd+xml";
const TEXT: &str = "text/plain";
/// `HttpResponse.DefaultContentType`, sent when a C# handler sets no type.
const HTML_DEFAULT: &str = "text/html;charset=UTF-8";

const QUERY_TYPES: &[(&str, i8)] = &[
    ("texture_id", 0),
    ("sound_id", 1),
    ("callcard_id", 2),
    ("landmark_id", 3),
    ("script_id", 10),
    ("clothing_id", 5),
    ("object_id", 6),
    ("notecard_id", 7),
    ("lsltext_id", 10),
    ("lslbyte_id", 11),
    ("txtr_tga_id", 12),
    ("bodypart_id", 13),
    ("snd_wav_id", 17),
    ("img_tga_id", 18),
    ("jpeg_id", 19),
    ("animatn_id", 20),
    ("gesture_id", 21),
    ("mesh_id", 49),
    ("settings_id", 56),
    ("material_id", 57),
];

struct FolderRequest {
    folder_id: Uuid,
    owner_id: Uuid,
    fetch_folders: bool,
    fetch_items: bool,
}

struct PendingUpload {
    agent_id: Uuid,
    path: String,
    asset_id: Uuid,
    item_id: Uuid,
    name: String,
    description: String,
    folder: Uuid,
    asset_type: i8,
    inv_type: i32,
    next_owner: u32,
    group_mask: u32,
    everyone_mask: u32,
    expires: Instant,
    storing: bool,
    /// The fee request. The later POST answers an error and stores nothing.
    mesh: bool,
    /// The price the offer read from the money module and the POST carries:
    /// the `AssetUploader`'s `m_cost` (`BunchOfCaps.cs` 2412), which the
    /// completion's covered recheck (692) and `ApplyUploadCharge`
    /// (`Scene.Inventory.cs` 591) take. A mesh stub prices 0.
    cost: i32,
}

/// One waiting saver: the `ItemUpdater` (`UpdateItemAsset.cs` 387-466) or the
/// `TaskInventoryScriptUpdater` (472-603) the offer built and the pin's
/// listener holds at its random path until the bytes arrive or the thirty
/// second timer fires.
///
/// The agent arm carries no name, no description and no type — the saver reads
/// all three off the item the agent's own inventory already holds
/// (`InventoryAccessModule.cs` 322-334), and the asset it stores takes the
/// item's name and description verbatim (`Scene.Inventory.cs` 1650-1657). An
/// object-side saver (Q896) carries none of the three either: its pin holds
/// `m_objectID` alone (`UpdateItemAsset.cs` 391-397) and reads the row's own
/// words inside the save, at `Scene.Inventory.cs` 767-772 and again at 852, so
/// this one asks the frame for them at the completion and not at the offer.
struct PendingSave {
    agent_id: Uuid,
    path: String,
    /// `Scene.CreateAsset`'s `UUID.Random()`, minted at the offer so the
    /// completion stores under the id the answer names.
    asset_id: Uuid,
    item_id: Uuid,
    /// `uploader.m_remoteAdress` (117): the address the offer arrived from,
    /// which the upload's own address must equal (398-402).
    peer: Option<std::net::IpAddr>,
    expires: Instant,
    storing: bool,
    /// The compile target the offer's map named, `compileTarget` in
    /// `UpdateInventoryItemAsset` (`UpdateItemAsset.cs` 59 and 68-69), which
    /// 127's closure carries to `ItemUpdated` (163-170) and
    /// `Scene.CapsUpdateItemAsset` (755-756) hands to
    /// `StoreScriptCompileTarget`. `None` is the pin's null: the field was
    /// absent, or the cap was not the script's, and neither stores a target.
    /// The task arm carries its own through [`ObjectArm::compile_target`] and
    /// leaves this one `None`: `Scene.CapsUpdateTaskInventoryScriptAsset`
    /// applies the target to the row at 918 and never calls
    /// `StoreScriptCompileTarget`, which is the agent branch's only home for
    /// it (755-756).
    compile_target: Option<String>,
    /// `None` on the agent arm (Q857) and the object's identity on the three
    /// object-side names (Q896). One field rather than a second list, because
    /// the two arms share the listener's path registry, the thirty second
    /// expiry and both bounds, and a completion finds its arm by looking the
    /// path up here exactly as it finds the saver.
    object: Option<ObjectArm>,
}

/// What an object-side saver (Q896, P5.104a) carries that an agent-side one
/// does not: which prim the item lives in, and which of the two handlers built
/// the saver.
///
/// The pin's `ItemUpdater` holds `m_objectID` alone of these
/// (`UpdateItemAsset.cs` 391-397, the offer's constructor argument at 127);
/// its `TaskInventoryScriptUpdater` holds `m_primID`, `m_isScriptRunning`,
/// `m_experienceKey` and `m_compileTarget` besides (479-486, 315-316), and
/// those four belong to the script arm this row does not serve yet, whose saver
/// would carry them here. So the notecard arm's saver is the pin's own shape and
/// holds no row of its own: the frame thread is where the row lives, and the
/// completion asks the frame for it once, at the gate the scene call runs
/// (`Scene.Inventory.cs` 767-772), which is also where the pin reads the three
/// words it mints the asset under (852).
#[derive(Clone)]
struct ObjectArm {
    /// The `task_id` the offer read: `GetSceneObjectPart(objectID)`'s argument
    /// (`UpdateItemAsset.cs` 84 and 269, `Scene.Inventory.cs` 760 and 897),
    /// and the prim the frame writes and the start names.
    object_id: Uuid,
    /// Which of the two handlers built this saver. `UpdateNotecardTaskInventory`
    /// and the two names sharing `UpdateScriptTaskInventory`'s handler reach
    /// different scene calls and answer different LLSD classes, so the
    /// completion reads the arm off the saver and not off the request.
    kind: ObjectItemSave,
}

pub struct FetchCaps {
    inventory: Option<InventoryClient>,
    assets: Option<AssetClient>,
    library: Library,
    bad: Mutex<Vec<(Uuid, Instant)>>,
    upload: Mutex<Vec<PendingUpload>>,
    /// The waiting savers of the five inventory-saver names (Q857's two
    /// agent-side ones and Q896's three object-side ones), kept apart from the
    /// uploads because they answer different LLSD classes and bound their body
    /// differently. One list holds both arms: a completion finds its saver by
    /// the path the listener registered and reads the arm off it
    /// ([`PendingSave::object`]), so a second list would only move the
    /// lookup.
    save: Mutex<Vec<PendingSave>>,
    /// `PermissionsModule.m_bypassPermissions` (158: `serverside_object_
    /// permissions` inverted, and left at its field default 81 when no
    /// `DefaultPermissionsModule` is loaded). While it is true both agent-arm
    /// permission checks answer `m_bypassPermissionsValue`, which defaults to
    /// true (82), so a save of an item the agent may not edit is admitted.
    /// Ferroan resolves the same flag as the rez and buy workers do
    /// (`startup.rs`'s `stage_workers`): anything but `StaffPermissions::Enforce`. The
    /// runtime-settable `m_bypassPermissionsValue` (483) has no door here and
    /// stays at its default.
    permissions_bypass: bool,
    /// `PermissionsModule.m_allowedScriptEditors` (102, read at 177-178 and
    /// applied at 1426): under `Administrators` a non-administrator is refused
    /// a script save whatever the item's bits say. Only the script arm reads
    /// it — `CanEditNotecard` (1443-1518) has no such gate.
    script_editors: ScriptEditors,
    /// `[Startup] ScriptEngineChoice` (Q857), read into the same flag by
    /// `config.rs`: whether this region keeps an engine choice at all. The pin
    /// closes two doors on it and both are the save's — `SaveTargetHere`
    /// (`Scene.Inventory.cs` 314-315) answers no target for an "engine:" save on
    /// a region that keeps none, and `ScriptEngineCodeFor` (296-297) answers
    /// `None` for every name — so on such a region neither door can move a bit.
    /// Ferroan reaches the same outcome through [`save_target_here`] alone, its
    /// rule answering engine names from the table alone, and `true` is the
    /// shipped region's answer (`RegionServerDefaults.ini` 336).
    script_engine_choice: bool,
    /// The region's live staff gate, bound once the simulation is up
    /// (`startup.rs`), which answers `PermissionsModule.IsAdministrator`
    /// (617-631) — the read `CanEditScript` (1426) makes and `CanViewScript`
    /// (2089) opens with. An unbound gate answers no administrator, the answer
    /// `StaffGate::is_administrator` gives without a permissions module; the
    /// only setting that loads the module is the one that reaches these reads
    /// at all.
    gate: std::sync::OnceLock<StaffGate>,
    routes: std::sync::OnceLock<UploaderRoutes>,
    /// Temporary local bakes. `RegionAssetConnector.Get` reads its cache
    /// before the asset service, so a bake fetch never leaves the region.
    local: std::sync::OnceLock<Arc<crate::viewer_bakes::BakeUploads>>,
    /// The region's local dynamic-texture assets (Q604), cached by the
    /// frame's scene: the pin's `FlotsamAssetCache` keeps them region-local
    /// and never sends them to the service
    /// (`DynamicTextureModule.cs` 531, 534), so the `GetTexture` cap reads
    /// them here ahead of the remote asset client.
    dynamic: std::sync::OnceLock<Arc<ferroan_scene::dynamic_texture::DynamicTextureAssets>>,
    /// The region's money module, when `[Economy]` registered one
    /// (`AddRegion`'s guard, `SampleMoneyModule.cs` 132): the upload cap's
    /// `IMoneyModule` (`BunchOfCaps.cs` 510 and 688). `None` is the pin's
    /// null module: the price stays 0 and neither covered check runs.
    money: Option<Arc<dyn UploadMoney>>,
    public_base: String,
    /// The region frame, bound once it is up (`startup.rs`'s `stage_caps`).
    /// `Scene.CapsUpdateItemAsset` (`Scene.Inventory.cs` 743-749) looks the
    /// agent up in the scene before it reaches any module, so a save that
    /// arrives after the avatar left is refused rather than written. `None` is
    /// a frame that is not up, which is the same absence: there is no scene to
    /// look the agent up in.
    frame: std::sync::OnceLock<Arc<ferroan_scene::TerrainFrame>>,
    /// `[Modules]`'s `InventoryAccessModule` key, which the pin's two inventory
    /// modules compare to their own names to decide whether `AddRegion`
    /// (InventoryAccessModule.cs 107-117, HGInventoryAccessModule.cs 120-125)
    /// registers `IInventoryAccessModule` — the module
    /// `Scene.CapsUpdateItemAsset` (Scene.Inventory.cs 753-754) asks the scene
    /// for. `false` is the pin's null module: the save answers `UUID.Zero` and
    /// writes nothing. `config.rs`'s `inventory_access` reads the key from
    /// `[Modules]` and not `[Server]`, recording the two names and the inis.
    inventory_access: bool,
}

impl FetchCaps {
    pub fn new(config: &RegionConfig) -> Self {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build();
        let http = http.ok();
        let library = if !config.library_enabled {
            Library::absent()
        } else {
            match &config.library_file {
                Some(path) => match Library::open(path, &config.library_name) {
                    Ok(library) => library,
                    Err(error) => {
                        eprintln!("ferroan-region: {error}");
                        Library::root_only(&config.library_name)
                    }
                },
                None => Library::root_only(&config.library_name),
            }
        };
        let (inventory, assets) = match http {
            Some(http) => (
                InventoryClient::new(&config.inventory_server_uri, http.clone()),
                AssetClient::new(&config.asset_server_uri, http),
            ),
            None => (None, None),
        };
        // The module the `[Economy]` section registered (Q614): `AddRegion`'s
        // guard (`SampleMoneyModule.cs` 132) registers `IMoneyModule` only
        // when the module is enabled, and `BunchOfCaps` reads the registered
        // module or none (`BunchOfCaps.cs` 510).
        let money: Option<Arc<dyn UploadMoney>> = if config.money.enabled {
            Some(Arc::new(MoneyModule::new(config.money.clone())))
        } else {
            None
        };
        Self {
            inventory,
            assets,
            library,
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: config.staff_permissions != StaffPermissions::Enforce,
            script_editors: config.script_editors,
            script_engine_choice: config.script_engine_choice,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money,
            public_base: config.server_uri.trim_end_matches('/').to_owned(),
            frame: std::sync::OnceLock::new(),
            inventory_access: config.inventory_access,
        }
    }

    /// The in-process library, for the rez worker's `LibraryService.GetItem`
    /// fallback (Q73): `InventoryAccessModule.RezObject` asks the library
    /// when the user inventory has no such item
    /// (`InventoryAccessModule.cs` 908–914 at Pin10).
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Register uploader paths on the agent that asked for them.
    pub fn bind_uploader_routes(&self, routes: UploaderRoutes) {
        let _ = self.routes.set(routes);
    }

    /// Bind the region frame the two saves read the agent's presence from
    /// (`Scene.Inventory.cs` 745). The region holds one frame and hands it to
    /// every cap that reads the scene (`startup.rs`'s `stage_caps`, on the
    /// precedent of `parcel_properties.rs`), so this is the same handle.
    pub fn bind_frame(&self, frame: Arc<ferroan_scene::TerrainFrame>) {
        let _ = self.frame.set(frame);
    }

    /// Bind the region's staff gate, which answers
    /// `PermissionsModule.IsAdministrator` (617-631) for the script arm of a
    /// save: `CanEditScript` (1426) refuses a non-administrator under
    /// `allowed_script_editors = Administrators`, and `CanViewScript` (2089)
    /// admits an administrator whatever the item's bits say. The region holds
    /// one gate and updates it as the estate tables and the account levels
    /// arrive, so this takes a clone of the live one and not a copy taken from
    /// the config.
    pub fn bind_staff(&self, gate: StaffGate) {
        let _ = self.gate.set(gate);
    }

    /// Serve the region's temporary local bakes ahead of the asset service.
    pub fn bind_local_assets(&self, bakes: Arc<crate::viewer_bakes::BakeUploads>) {
        let _ = self.local.set(bakes);
    }

    /// Serve the region's local dynamic-texture assets ahead of the asset
    /// service (Q604): the pin's `iac.Cache` entries never leave the region
    /// (`DynamicTextureModule.cs` 531: dynamic images are not saved in the
    /// assets server), and `RegionAssetConnector.Get` answers a cache hit
    /// before it asks the service.
    pub fn bind_dynamic_assets(
        &self,
        assets: Arc<ferroan_scene::dynamic_texture::DynamicTextureAssets>,
    ) {
        let _ = self.dynamic.set(assets);
    }

    fn routes(&self) -> UploaderRoutes {
        self.routes.get().cloned().unwrap_or_default()
    }

    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        match exchange.name.as_str() {
            "FetchInventoryDescendents2" => self.descendents(&exchange, false).await,
            "FetchLibDescendents2" => self.descendents(&exchange, true).await,
            "FetchInventory2" => self.fetch_items(&exchange, false).await,
            "FetchLib2" => self.fetch_items(&exchange, true).await,
            "GetTexture" | "GetMesh" | "GetMesh2" | "ViewerAsset" => self.asset(&exchange).await,
            "NewFileAgentInventory" => self.upload_offer(&exchange),
            // `BunchOfCaps.RegisterInventoryServiceHandlers` (249-275) builds
            // one `SimpleOSDMapHandler` per asset type and registers it under
            // an agent-inventory name with `addToListener: true` and under a
            // second name with `false`. The pair shares one handler and so one
            // path, which the first registration has already put in the
            // listener's simple-stream dictionary, so both names answer. The
            // six agent-side names below are every saver in the block except
            // `UpdateScriptTask`/`UpdateScriptTaskInventory` (277-281), the
            // compile-and-start saver, and the four object-side and legacy names
            // of a handler already answered here (262, 266, 270 and 274). The
            // notecard's object-side name is the fifth, and Q896 dispatches it
            // with its partner: 253 and 254 are one `SimpleOSDMapHandler` and one
            // delegate, and the arm is chosen by the `task_id` and not by the
            // name. The script-task pair is a second handler object whose save
            // ends in `CreateScriptInstanceEr`, and the leg that leg needs is the
            // row's open remainder: [`FetchCaps::unserved_task_request`] answers
            // it and `region.save-task-requests` holds the readout. The arms
            // follow the file's own order, which is the order the pin registers
            // them.
            "UpdateNotecardAgentInventory" | "UpdateNotecardTaskInventory" => {
                self.save_offer(&exchange, SAVE_ASSET_NOTECARD).await
            }
            "UpdateAnimSetAgentInventory" => save_offer_unhandled(&exchange),
            "UpdateScriptAgent" => self.save_offer(&exchange, SAVE_ASSET_LSL_TEXT).await,
            "UpdateSettingsAgentInventory" => self.save_offer(&exchange, SAVE_ASSET_SETTINGS).await,
            "UpdateMaterialAgentInventory" => self.save_offer(&exchange, SAVE_ASSET_MATERIAL).await,
            "UpdateGestureAgentInventory" => self.save_offer(&exchange, SAVE_ASSET_GESTURE).await,
            "UpdateScriptTask" | "UpdateScriptTaskInventory" => {
                self.unserved_task_request(&exchange)
            }
            // `BunchOfCaps.RegisterInventoryServiceHandlers` 293-294 registers
            // this one with a `SimpleStreamHandler` — no verb of its own — and
            // outside the `ItemUpdatedCall is not null` gate at 249, so the
            // handler checks the verb itself (1192-1196) and the body of the
            // cap is `inventory_category_caps` (Q911).
            "CreateInventoryCategory" => {
                crate::inventory_category_caps::create_category(
                    &exchange,
                    self.frame.get(),
                    self.inventory.as_ref(),
                )
                .await
            }
            "" => self.complete(&exchange).await,
            _ => CapAnswer::miss(),
        }
    }

    async fn descendents(&self, exchange: &CapExchange, library_only: bool) -> CapAnswer {
        if exchange.method != "POST" {
            return CapAnswer::miss();
        }
        let Ok(body) = from_xml(&exchange.body) else {
            ferroan_diag::log_malformed(&exchange.name, &exchange.body, "body is not llsd xml");
            return llsd_ok(empty_folders());
        };
        let folders = body.get("folders");
        if !folders.is_array() && body.get("folders").is_undef() {
            return llsd_ok(empty_folders());
        }
        if folders.as_array().len() > MAX_FOLDERS {
            let agent = exchange.agent_id.to_string();
            ferroan_diag::hit(&ferroan_diag::Hit {
                id: INVENTORY_FETCH_FOLDERS,
                kind: Kind::Hard,
                configured: MAX_FOLDERS as u64,
                observed: folders.as_array().len() as u64,
                action: ferroan_diag::Action::Refuse,
                route: &exchange.name,
                agent_id: Some(&agent),
            });
            return refused();
        }
        let mut requested = Vec::new();
        let mut bad = Vec::new();
        for folder in folders.as_array() {
            if !folder.is_map() {
                continue;
            }
            let id = folder.get("folder_id").as_uuid();
            if self.is_bad(id) {
                bad.push(id);
                continue;
            }
            requested.push(FolderRequest {
                folder_id: id,
                owner_id: folder.get("owner_id").as_uuid(),
                fetch_folders: folder.get("fetch_folders").as_bool(),
                fetch_items: folder.get("fetch_items").as_bool(),
            });
        }
        if requested.is_empty() {
            return self.finish_folders(Vec::new(), bad);
        }
        if library_only {
            return self.library_descendents(requested, bad, exchange.agent_id);
        }
        self.user_descendents(requested, bad).await
    }

    fn library_descendents(
        &self,
        requested: Vec<FolderRequest>,
        mut bad: Vec<Uuid>,
        agent_id: Uuid,
    ) -> CapAnswer {
        let mut seen = Vec::new();
        let mut collections = Vec::new();
        let mut zero = false;
        for request in requested {
            if request.folder_id.is_nil() {
                if zero {
                    continue;
                }
                zero = true;
                // FetchLibDesc encodes the logged-in agent and the request owner.
                collections.push(folder_llsd(
                    Uuid::nil(),
                    agent_id,
                    request.owner_id,
                    -1,
                    0,
                    Llsd::new_array(),
                    Llsd::new_array(),
                ));
                continue;
            }
            if request.owner_id != self.library.owner() || seen.contains(&request.folder_id) {
                continue;
            }
            seen.push(request.folder_id);
            match self.library.folder(request.folder_id) {
                Some(folder) => {
                    collections.push(library_collection(&self.library, folder, agent_id))
                }
                None => bad.push(request.folder_id),
            }
        }
        self.finish_folders(collections, bad)
    }

    async fn user_descendents(
        &self,
        requested: Vec<FolderRequest>,
        mut bad: Vec<Uuid>,
    ) -> CapAnswer {
        let mut seen_library = Vec::new();
        let mut seen_other = Vec::new();
        let mut library_requests = Vec::new();
        let mut other = Vec::new();
        let mut collections = Vec::new();
        let mut zero = false;
        for request in requested {
            if request.folder_id.is_nil() {
                if zero {
                    continue;
                }
                zero = true;
                collections.push(zero_collection(request.owner_id, 0));
                continue;
            }
            if self.library.is_loaded() && request.owner_id == self.library.owner() {
                if seen_library.contains(&request.folder_id) {
                    continue;
                }
                seen_library.push(request.folder_id);
                library_requests.push(request);
                continue;
            }
            if seen_other.contains(&request.folder_id) {
                continue;
            }
            seen_other.push(request.folder_id);
            other.push(request);
        }
        if !other.is_empty() {
            let owner = other[0].owner_id;
            let ids: Vec<_> = other.iter().map(|request| request.folder_id).collect();
            match self.inventory_folders(owner, &ids).await {
                None => return self.finish_folders(Vec::new(), bad),
                Some(fetched) if fetched.is_empty() => {
                    for request in &other {
                        bad.push(request.folder_id);
                    }
                }
                Some(fetched) => {
                    for (request, contents) in other.iter().zip(fetched) {
                        let Some(mut contents) = contents else {
                            bad.push(request.folder_id);
                            continue;
                        };
                        if contents.folder_id.is_nil() {
                            match self.inventory_folder(owner, request.folder_id).await {
                                Some(folder) => {
                                    contents.folder_id = folder.id;
                                    contents.owner_id = folder.owner;
                                    contents.version = folder.version;
                                }
                                None => {
                                    bad.push(request.folder_id);
                                    continue;
                                }
                            }
                        }
                        if !request.fetch_folders {
                            contents.folders.clear();
                        }
                        if !request.fetch_items {
                            contents.items.clear();
                        }
                        let descendents =
                            i32::try_from(contents.items.len() + contents.folders.len())
                                .unwrap_or(i32::MAX);
                        self.expand_links(owner, &mut contents).await;
                        collections.push(user_collection(contents, descendents));
                    }
                }
            }
        }
        for request in library_requests {
            if let Some(folder) = self.library.folder(request.folder_id) {
                // FetchInvDesc writes the collection owner into both agent and owner.
                collections.push(library_collection(
                    &self.library,
                    folder,
                    self.library.owner(),
                ));
            }
        }
        self.finish_folders(collections, bad)
    }

    async fn inventory_folders(
        &self,
        owner: Uuid,
        ids: &[Uuid],
    ) -> Option<Vec<Option<Collection>>> {
        let Some(client) = &self.inventory else {
            return Some(vec![None; ids.len()]);
        };
        match client.folders_content(owner, ids).await {
            Ok(Some(collections)) => Some(collections),
            Ok(None) => None,
            Err(_) => Some(vec![None; ids.len()]),
        }
    }

    async fn inventory_folder(&self, owner: Uuid, id: Uuid) -> Option<InvFolder> {
        self.inventory
            .as_ref()?
            .folder(owner, id)
            .await
            .ok()
            .flatten()
    }

    async fn expand_links(&self, owner: Uuid, contents: &mut Collection) {
        let links: Vec<Uuid> = contents
            .items
            .iter()
            .filter(|item| item.asset_type == 24)
            .map(|item| item.asset_id)
            .collect();
        if links.is_empty() {
            return;
        }
        let Some(client) = &self.inventory else {
            return;
        };
        let Ok(Some(linked)) = client.items(owner, &links).await else {
            return;
        };
        let mut prefix = Vec::new();
        for item in linked.into_iter().flatten() {
            if item.asset_type != 24 {
                prefix.push(item);
            }
        }
        if !prefix.is_empty() {
            prefix.append(&mut contents.items);
            contents.items = prefix;
        }
    }

    fn finish_folders(&self, collections: Vec<Llsd>, bad: Vec<Uuid>) -> CapAnswer {
        let mut folders = Llsd::new_array();
        for collection in collections {
            folders.push(collection);
        }
        let mut map = Llsd::new_map();
        map.insert("folders", folders);
        if !bad.is_empty() {
            let mut listed = Llsd::new_array();
            for id in bad {
                self.remember_bad(id);
                let mut one = Llsd::new_map();
                one.insert("folder_id", id);
                one.insert("error", "Unknown");
                listed.push(one);
            }
            map.insert("bad_folders", listed);
        }
        llsd_ok(map)
    }

    async fn fetch_items(&self, exchange: &CapExchange, library: bool) -> CapAnswer {
        // `SimpleOSDMapHandler.Handle` answers another method 404 itself and
        // sets no type, so `HttpResponse` sends its default.
        if exchange.method != "POST" {
            return CapAnswer {
                handled: true,
                status: StatusCode::NOT_FOUND,
                content_type: HTML_DEFAULT.to_owned(),
                body: Vec::new(),
                content_range: None,
            };
        }
        if library && (!self.library.is_loaded() || exchange.agent_id.is_nil()) {
            return plain(StatusCode::NOT_FOUND, Vec::new());
        }
        let Ok(body) = from_xml(&exchange.body) else {
            ferroan_diag::log_malformed(&exchange.name, &exchange.body, "body is not llsd xml");
            return refused();
        };
        let items = body.get("items");
        if !items.is_array() {
            return refused();
        }
        if items.as_array().len() > MAX_ITEM_IDS {
            let agent = exchange.agent_id.to_string();
            ferroan_diag::hit(&ferroan_diag::Hit {
                id: INVENTORY_FETCH_ITEMS,
                kind: Kind::Hard,
                configured: MAX_ITEM_IDS as u64,
                observed: items.as_array().len() as u64,
                action: ferroan_diag::Action::Refuse,
                route: &exchange.name,
                agent_id: Some(&agent),
            });
            return refused();
        }
        let mut ids = Vec::new();
        for item in items.as_array() {
            let id = item.get("item_id").as_uuid();
            if !self.is_bad(id) {
                ids.push(id);
            }
        }
        let mask = if library { u32::MAX } else { FLAGS_FETCH2 };
        let shown = if library {
            self.library
                .items_by_id(&ids)
                .unwrap_or_default()
                .into_iter()
                .map(library_as_item)
                .collect()
        } else {
            match self.user_items(exchange.agent_id, &ids).await {
                Some(items) => items.into_iter().flatten().collect(),
                None => Vec::new(),
            }
        };
        let mut array = Llsd::new_array();
        for item in &shown {
            array.push(item_llsd(item, mask));
        }
        let mut map = Llsd::new_map();
        map.insert("agent_id", exchange.agent_id);
        map.insert("items", array);
        llsd_ok(map)
    }

    async fn user_items(&self, agent: Uuid, ids: &[Uuid]) -> Option<Vec<Option<InvItem>>> {
        if ids.is_empty() {
            return Some(Vec::new());
        }
        let client = self.inventory.as_ref()?;
        client.items(agent, ids).await.unwrap_or(None)
    }

    async fn asset(&self, exchange: &CapExchange) -> CapAnswer {
        if !matches!(exchange.method.as_str(), "GET" | "POST") {
            return CapAnswer::miss();
        }
        if exchange.query.is_empty() {
            return plain(StatusCode::BAD_REQUEST, Vec::new());
        }
        let Ok(query) = ferroan_http::parse_query_string(&exchange.query) else {
            return plain(StatusCode::BAD_REQUEST, Vec::new());
        };
        let mut found = None;
        for (key, value) in &query {
            if let Some((_, type_code)) = QUERY_TYPES.iter().find(|(name, _)| name == key) {
                let text = match value {
                    ferroan_http::Field::Str(text) | ferroan_http::Field::Uuid(text) => {
                        text.as_str()
                    }
                    _ => "",
                };
                found = Some((*type_code, text));
                break;
            }
        }
        let Some((type_code, asset_text)) = found else {
            return plain(StatusCode::NOT_FOUND, Vec::new());
        };
        if asset_text.is_empty() {
            return plain(StatusCode::BAD_REQUEST, Vec::new());
        }
        let Ok(asset_id) = Uuid::parse_str(asset_text.trim()) else {
            return plain(StatusCode::BAD_REQUEST, Vec::new());
        };
        // `RegionAssetConnectorModule.Get` answers a cache hit before it asks
        // the asset service, so a local bake needs no remote client.
        let local = self
            .local
            .get()
            .and_then(|bakes| bakes.local_asset(asset_id));
        let (asset_type, data) = match local {
            Some(bake) => (bake.type_code, bake.data),
            None => {
                // The dynamic-texture store answers next, as the pin's
                // cache does before the service (Q604).
                match self.dynamic.get().and_then(|assets| assets.get(asset_id)) {
                    Some(asset) => (asset.type_code, asset.data),
                    None => match &self.assets {
                        None => return plain(StatusCode::SERVICE_UNAVAILABLE, Vec::new()),
                        Some(client) => match client.get(asset_id).await {
                            Ok(Some(asset)) => (asset.type_code, asset.data),
                            Ok(None) => return plain(StatusCode::NOT_FOUND, Vec::new()),
                            Err(_) => return plain(StatusCode::NOT_FOUND, Vec::new()),
                        },
                    },
                }
            }
        };
        if data.is_empty() || (type_code == 57 && asset_type == 0) {
            return plain(StatusCode::NOT_FOUND, Vec::new());
        }
        let (status, body, content_range) = slice_range(exchange.range.as_deref(), &data);
        CapAnswer {
            handled: true,
            status,
            content_type: content_type(asset_type).to_owned(),
            body: body.to_vec(),
            content_range,
        }
    }

    fn upload_offer(&self, exchange: &CapExchange) -> CapAnswer {
        if exchange.method != "POST" {
            return CapAnswer::miss();
        }
        let Ok(body) = from_xml(&exchange.body) else {
            return upload_error("Could not parse the upload request");
        };
        let asset_type = body.get("asset_type").as_str();
        let inventory_type = body.get("inventory_type").as_str();
        let mesh_fee = asset_type == "mesh";
        let kind = upload_kind(inventory_type, asset_type);
        let Some((asset_code, inv_code)) = kind else {
            return upload_error("this upload type is not served by this capability");
        };
        // The pin's money block (508–595) runs for these asset types only
        // (479–483); any other type leaves its `cost` at 0 (468) and never
        // consults the module. Ferroan serves no other type past the refusal
        // above, but an empty `asset_type` served through an
        // `inventory_type` is one such request.
        let priced = matches!(
            asset_type,
            "texture" | "animation" | "animatn" | "mesh" | "sound"
        );
        // 510–514: the module the scene registered and its charge; a null
        // module leaves the base cost 0. 518–544: mesh prices through
        // `MeshModelCost`, which this stub does not compute, so a mesh stub
        // prices 0; every other priced type is the base cost.
        let cost = if priced && !mesh_fee {
            match self.money.as_ref() {
                Some(mm) => mm.upload_charge(),
                None => 0,
            }
        } else {
            0
        };
        let path = format!("/{}", Uuid::new_v4());
        let asset_id = Uuid::new_v4();
        let item_id = Uuid::new_v4();
        let pending = PendingUpload {
            agent_id: exchange.agent_id,
            path: path.clone(),
            asset_id,
            item_id,
            name: truncate_utf16(body.get("name").as_str(), MAX_UPLOAD_NAME_UNITS),
            description: truncate_utf16(
                body.get("description").as_str(),
                MAX_UPLOAD_DESCRIPTION_UNITS,
            ),
            folder: body.get("folder_id").as_uuid(),
            asset_type: asset_code,
            inv_type: i32::from(inv_code),
            next_owner: body.get("next_owner_mask").as_i32() as u32,
            group_mask: body.get("group_mask").as_i32() as u32,
            everyone_mask: body.get("everyone_mask").as_i32() as u32,
            expires: Instant::now() + UPLOAD_TTL,
            storing: false,
            mesh: mesh_fee,
            cost,
        };
        let mut slots = self
            .upload
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        self.drop_expired(&mut slots);
        if slots
            .iter()
            .any(|slot| slot.agent_id == exchange.agent_id && slot.storing)
        {
            return upload_error("Uploader busy processing previous request");
        }
        // 546–585: a priced upload checks the module's covered answer after
        // the busy state (441–467 runs first) and before the uploader path
        // exists (605), so a refusal leaves no slot behind. The pin's
        // test-upload branches inside (550–565) read `ForceFreeTestUpload`
        // and `AllowFreeTestUpload`, both false on the shipped config, and
        // are not ported; with them off the covered check (567–584) is the
        // block's whole behaviour. 573's spelling is the pin's own, and the
        // refusal answers the pin's field set: 576–579's fresh response
        // with the class's default `upload_price` 0.
        if cost > 0
            && let Some(mm) = self.money.as_ref()
            && !mm.upload_covered(exchange.agent_id, cost)
        {
            return upload_error_funds("Insuficient funds");
        }
        if mesh_fee {
            self.drop_waiting_mesh_fees(&mut slots, exchange.agent_id);
        }
        let agent_waiting = slots
            .iter()
            .filter(|slot| slot.agent_id == exchange.agent_id)
            .count();
        if agent_waiting >= MAX_AGENT_UPLOADS {
            let agent = exchange.agent_id.to_string();
            ferroan_diag::hit(&ferroan_diag::Hit {
                id: ferroan_diag::REGION_AGENT_UPLOADS,
                kind: Kind::Hard,
                configured: MAX_AGENT_UPLOADS as u64,
                observed: agent_waiting as u64 + 1,
                action: ferroan_diag::Action::Refuse,
                route: "NewFileAgentInventory",
                agent_id: Some(&agent),
            });
            return upload_error("uploader limit reached for this agent");
        }
        if slots.len() >= MAX_PENDING_UPLOADS {
            let agent = exchange.agent_id.to_string();
            ferroan_diag::hit(&ferroan_diag::Hit {
                id: ferroan_diag::REGION_PENDING_UPLOADS,
                kind: Kind::Hard,
                configured: MAX_PENDING_UPLOADS as u64,
                observed: slots.len() as u64 + 1,
                action: ferroan_diag::Action::Refuse,
                route: "NewFileAgentInventory",
                agent_id: Some(&agent),
            });
            return upload_error("uploader limit reached");
        }
        if !self.routes().grant(exchange.agent_id, &path) {
            return upload_error("uploader path was not registered");
        }
        slots.push(pending);
        drop(slots);
        let mut map = Llsd::new_map();
        map.insert("uploader", format!("{}{path}", self.public_base));
        map.insert("state", "upload");
        // 634: `uploadResponse.upload_price = (int)cost;`
        map.insert("upload_price", cost);
        if mesh_fee {
            map.insert("data", mesh_fee_data());
        }
        llsd_ok(map)
    }

    async fn upload_complete(&self, exchange: &CapExchange) -> CapAnswer {
        if exchange.method != "POST" {
            return CapAnswer::miss();
        }
        let pending = {
            let mut slots = self
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let Some(index) = slots.iter().position(|pending| {
                pending.path == exchange.path && pending.agent_id == exchange.agent_id
            }) else {
                return CapAnswer::miss();
            };
            if slots[index].storing {
                return CapAnswer::miss();
            }
            if slots[index].expires <= Instant::now() {
                let expired = slots.remove(index);
                self.routes().revoke(expired.agent_id, &expired.path);
                return CapAnswer::miss();
            }
            slots[index].storing = true;
            slots[index].expires = Instant::now() + UPLOAD_TTL;
            let pending = clone_pending(&slots[index]);
            // The bytes are in flight. A second POST on this path misses, and a
            // new offer while it stores is busy. Another waiting path stays.
            self.routes().revoke(pending.agent_id, &pending.path);
            pending
        };
        let _storing = StoringUpload {
            caps: self,
            path: pending.path.clone(),
        };
        // 688–697: the completion rechecks the module's covered answer
        // before anything stores, and the path is already consumed, as the
        // pin's uploader removes its handler before it calls the upload
        // handler (2483–2484, then 2497). The recheck runs for every type,
        // priced or not, on the cost the offer carried; 694's spelling is
        // the pin's own, the refusal stores nothing, and it answers the
        // field set 2505–2535 serialises: the class-default ids, the raw
        // request masks and the item id as the error's identifier.
        if let Some(mm) = self.money.as_ref()
            && !mm.upload_covered(pending.agent_id, pending.cost)
        {
            return upload_failed_funds(&pending, "Insufficient funds.");
        }
        if pending.mesh {
            return upload_error("mesh upload is not stored");
        }
        if exchange.body.len() > crate::remote_asset::MAX_ASSET_BODY {
            return upload_failed(&pending, "upload is too large");
        }
        let perms = upload_permissions(
            pending.next_owner,
            pending.group_mask,
            pending.everyone_mask,
        );
        let asset = Asset {
            id: pending.asset_id,
            name: pending.name.clone(),
            description: String::new(),
            type_code: pending.asset_type,
            local: false,
            temporary: false,
            creator_id: exchange.agent_id.to_string(),
            flags: 0,
            data: exchange.body.clone(),
            upload_attempts: 0,
        };
        // `BunchOfCaps.cs` 1103 calls `Store` and discards its answer, but the
        // call is not without effect on what follows. `AssetServicesConnector.
        // Store` assigns the reply into `asset.ID` at 372 when it differs from
        // the one sent, and `AssetMetadata.ID`'s setter (`AssetBase.cs`
        // 321-330) takes a value that parses as a UUID into **both** `m_id and
        // `m_fullid`, which `FullID`'s getter (303-307) returns. Line 1110 then
        // writes `item.AssetID = asset.FullID`, so the posted item names the id
        // the service accepted and not the one `CreateAsset` drew. A reply that
        // reaches no UUID — a refusal, an outage, a document the serializer's
        // string reader throws on — leaves `FullID` on the drawn id, and this
        // ends the upload before the charge either way.
        let accepted = match &self.assets {
            Some(client) => client.store(&asset).await.ok().flatten(),
            None => None,
        };
        let Some(accepted) = accepted else {
            return upload_failed(&pending, "asset store failed");
        };
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs() as i32)
            .unwrap_or(0);
        let item = InvItem {
            id: pending.item_id,
            // 1110's `asset.FullID` after the store, not `pending.asset_id`.
            asset_id: accepted,
            folder: pending.folder,
            name: pending.name.clone(),
            description: pending.description.clone(),
            asset_type: i32::from(pending.asset_type),
            inv_type: pending.inv_type,
            current_permissions: perms.0,
            next_permissions: perms.3,
            everyone_permissions: perms.2,
            base_permissions: perms.0,
            group_permissions: perms.1,
            flags: 0,
            creator_id: exchange.agent_id.to_string(),
            creator_data: String::new(),
            owner: exchange.agent_id,
            group_id: Uuid::nil(),
            group_owned: false,
            sale_price: 0,
            sale_type: 0,
            creation_date: created,
            experience_id: Uuid::nil(),
        };
        // `AddUploadedInventoryItem` (Scene.Inventory.cs 588–593): the
        // charge is the call that follows the stored bytes and precedes the
        // item add — 591 then 593 — so a module that debits has charged
        // before the add can fail, as the pin's does. The shipped module's
        // `ApplyUploadCharge` (208–210) is empty and moves nothing.
        if let Some(mm) = self.money.as_ref() {
            mm.apply_upload_charge(pending.agent_id, pending.cost, "Asset upload");
        }
        let added = match &self.inventory {
            Some(client) => client.add_item(&item).await.unwrap_or(false),
            None => false,
        };
        if !added {
            return upload_failed(&pending, "inventory item was not created");
        }
        let mut map = Llsd::new_map();
        // 2511 answers the id `CreateAsset` drew and handed to the handler, not
        // the `asset.FullID` 1110 wrote into the item: the two differ only when
        // the service replaced the id, and this field keeps the drawn one.
        map.insert("new_asset", pending.asset_id.to_string());
        map.insert("new_inventory_item", pending.item_id);
        map.insert("state", "complete");
        map.insert("new_next_owner_mask", perms.3 as i32);
        map.insert("new_group_mask", perms.1 as i32);
        map.insert("new_everyone_mask", perms.2 as i32);
        llsd_ok(map)
    }

    fn clear_upload(&self, path: &str) {
        let mut slots = self
            .upload
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(index) = slots.iter().position(|pending| pending.path == path) {
            let pending = slots.remove(index);
            self.routes().revoke(pending.agent_id, &pending.path);
        }
    }

    /// The binary POST at a granted uploader path, which arrives with no cap
    /// name (Q857). The pin tells the two families apart by which handler
    /// object registered the path; Ferroan tells them apart by which waiting
    /// list holds it, so an upload that misses falls through to a saver.
    async fn complete(&self, exchange: &CapExchange) -> CapAnswer {
        let answer = self.upload_complete(exchange).await;
        if answer.handled {
            return answer;
        }
        self.save_complete(exchange).await
    }

    /// `UpdateInventoryItemAsset` (`UpdateItemAsset.cs` 51-139) at the offer,
    /// for the five asset types the pin's agent-inventory savers carry.
    ///
    /// The pin reads `item_id`, `task_id` and, for `AssetType.LSLText`,
    /// `target` out of the LLSD map inside a `try`/`catch` that swallows
    /// everything (57-61), runs the three gates of [`save_request`], mints the
    /// uploader path and answers `LLSDAssetUploadResponse` with `state` "upload"
    /// (118-137).
    async fn save_offer(&self, exchange: &CapExchange, asset_type: i8) -> CapAnswer {
        let body = match save_request(exchange) {
            SaveRequest::Answered(answer) => return answer,
            SaveRequest::Map(body) => body,
        };
        let item_id = body.get("item_id").as_uuid();
        let task_id = body.get("task_id").as_uuid();
        // 67-69 reads `target` for a script only — the cap's own asset type has
        // to be `AssetType.LSLText` — and carries it to
        // `Scene.CapsUpdateItemAsset`, which stores it as the item's compile
        // target through `StoreScriptCompileTarget` (`Scene.Inventory.cs`
        // 721-731) once the save succeeds. `TryGetValue` makes the field's
        // presence the difference between a target and no target, so `has` is
        // the test and not `as_str`: an absent field is the pin's null (59),
        // which 101-102 leaves the flags alone, while a field carrying any text
        // at all reaches the rule.
        //
        // `AsString()` (69) is total, and every coercion but a string, a URI and
        // a binary one gives text no rule can read: digits, `1`/`0`, `true`, a
        // date or a UUID form. `as_str` empties those and a binary field with
        // them, which parses to no Lua target either way, so the string form is
        // all this field needs.
        // Trimmed here and not at the completion, because the bound below
        // measures what the rule reads and the rule trims: `Parse` (123-133)
        // and `EngineNameOf` (260-261) both do, so trimming earlier changes no
        // answer and keeps a target whose only excess is whitespace under the
        // bound rather than past it.
        let compile_target = (asset_type == SAVE_ASSET_LSL_TEXT && body.has("target"))
            .then(|| body.get("target").as_str().trim().to_owned());
        // 73-80: a request that names no item is the pin's first refusal, and
        // its `identifier` is `UUID.Zero` rather than the item's.
        if item_id.is_nil() {
            return save_error("failed to recode request", Uuid::nil());
        }
        // Ferroan's own bound on the target read above, and the one refusal
        // here the pin does not also reach: the text is outside-chosen and a
        // waiting saver retains it, which [`MAX_SAVE_TARGET_UNITS`] holds why
        // cutting it would not do. It runs before the item is read, so a
        // request refused here reads nothing else either, and it runs before
        // the arm below so both arms are bounded by the one id.
        if let Some(target) = &compile_target {
            let units = target.encode_utf16().count();
            if units > MAX_SAVE_TARGET_UNITS {
                let agent = exchange.agent_id.to_string();
                ferroan_diag::hit(&ferroan_diag::Hit {
                    id: REGION_SAVE_COMPILE_TARGET,
                    kind: Kind::Hard,
                    configured: MAX_SAVE_TARGET_UNITS as u64,
                    observed: units as u64,
                    action: ferroan_diag::Action::Refuse,
                    route: SAVE_ROUTE,
                    agent_id: Some(&agent),
                });
                return CapAnswer::miss();
            }
        }
        if !task_id.is_nil() {
            // 66-104 sends a `task_id` into the object's task inventory: the
            // same handler, the same `ItemUpdater`, and a second branch of
            // `Scene.CapsUpdateItemAsset` (`Scene.Inventory.cs` 760-859) that
            // reads the row out of the prim's inventory instead of the
            // agent's. Q896's `UpdateNotecardTaskInventory` (254) is the same
            // handler under a second name, so the two arrive here and the arm
            // is chosen by the `task_id` and not by the name, exactly as the
            // pin chooses it.
            // 66-104's own `atype` decides which arm of the scene call the
            // save reaches, and only the notecard's is served here: the script's
            // ends in `CreateScriptInstanceEr`, whose leg is the row's open
            // remainder, so a script saved through the agent's own cap into a
            // prim is refused the same way its own two names are.
            if asset_type == SAVE_ASSET_LSL_TEXT {
                return self.unserved_task_request(exchange);
            }
            return self
                .save_offer_object(exchange, ObjectItemSave::Notecard, task_id, item_id)
                .await;
        }
        // 104-114 with `ItemAssetType`'s agent arm (145-155): the item the
        // agent owns and nothing else. A missing item and one another agent
        // owns are both `sbyte.MinValue`, and both answer "item not found".
        let owned = match &self.inventory {
            Some(client) => client
                .get_item(exchange.agent_id, item_id)
                .await
                .ok()
                .flatten()
                .filter(|item| item.owner == exchange.agent_id),
            None => None,
        };
        let Some(item) = owned else {
            return save_error("item not found", Uuid::nil());
        };
        // 108-113: the cap's own asset type against the item's. The
        // `sbyte.MinValue` arm of 107-114 is unreachable here, the lookup
        // above having refused a missing item, so a mismatch can only answer
        // "item is not of this type".
        if i8::try_from(item.asset_type).unwrap_or(i8::MIN) != asset_type {
            return save_error("item is not of this type", Uuid::nil());
        }
        let pending = PendingSave {
            agent_id: exchange.agent_id,
            // `GetNewCapPath()` is a bare random UUID (`BunchOfCaps.cs` 166-169).
            path: format!("/{}", Uuid::new_v4()),
            // `Scene.CreateAsset` mints `UUID.Random()`
            // (`Scene.Inventory.cs` 1650-1657), and the completion answers
            // that id as `new_asset`.
            asset_id: Uuid::new_v4(),
            item_id,
            peer: exchange.peer,
            expires: Instant::now() + SAVE_TTL,
            storing: false,
            compile_target,
            // 66-104's other branch: a `task_id` above went to the object arm,
            // so what is left here is the agent's own inventory.
            object: None,
        };
        self.register_save(exchange, pending)
    }

    /// A task-side save the region cannot carry to the frame at all: no frame
    /// is up, the frame could not answer the read, or the request is the script
    /// arm this row leaves open. The pin answers a null `GetSceneObjectPart`
    /// with "object not found" (84-86, 269-272), and that is the nearest true
    /// answer to a read that never reached the thread the row lives on, so the
    /// refusal is the one the recording carries and
    /// `region.save-task-requests` is the readout for a request Ferroan did not
    /// serve. It is not a 404: the pin answers every one of these 200 with an
    /// `LLSDAssetUploadError`.
    fn unserved_task_request(&self, exchange: &CapExchange) -> CapAnswer {
        let agent = exchange.agent_id.to_string();
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: REGION_SAVE_TASK_REQUESTS,
            kind: Kind::Hard,
            configured: 0,
            observed: 1,
            action: ferroan_diag::Action::Refuse,
            route: SAVE_ROUTE,
            agent_id: Some(&agent),
        });
        save_error("object not found", Uuid::nil())
    }

    /// The object arm's offer, behind both `UpdateNotecardTaskInventory` (254)
    /// and the `task_id` branch of `UpdateInventoryItemAsset` (66-104).
    ///
    /// Everything the pin gates here it gates on the frame thread's own data —
    /// `GetSceneObjectPart(objectID)` at 83 and 269, `CanEditObjectInventory`
    /// at 94 and 279, `ItemAssetType` at 106 and 145-155 — so the gate is one
    /// queued read, [`TerrainFrame::save_object_item_asset`] with
    /// [`ObjectItemPhase::Offer`]. The pin re-runs the first two at the completion
    /// (`Scene.Inventory.cs` 760-775) and adds the arm's own gate there, and so
    /// does this: the completion asks the same door again, first with
    /// [`ObjectItemPhase::Save`] for those gates and then with
    /// [`ObjectItemPhase::Commit`] for the write.
    ///
    /// The offer mints the path and the asset id and answers
    /// `LLSDAssetUploadResponse` exactly as the agent arm's does
    /// (116-137 and 297-318), which is why both end in
    /// [`FetchCaps::register_save`]. It mints no words of the row's: the saver
    /// carries the prim and the handler and nothing else, as the pin's
    /// `ItemUpdater` does (391-397).
    async fn save_offer_object(
        &self,
        exchange: &CapExchange,
        kind: ObjectItemSave,
        object_id: Uuid,
        item_id: Uuid,
    ) -> CapAnswer {
        let Some(frame) = self.frame.get() else {
            return self.unserved_task_request(exchange);
        };
        let posted = match frame
            .save_object_item_asset(
                exchange.agent_id,
                object_id,
                item_id,
                kind,
                ObjectItemPhase::Offer,
            )
            .map_err(|error| error.to_string())
        {
            Ok(gate) => gate.wait().await.map_err(|error| error.to_string()),
            Err(error) => Err(error),
        };
        let offered = match posted {
            Ok(answer) => answer,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the object save gate for {object_id}/{item_id} failed: {error}"
                );
                return self.unserved_task_request(exchange);
            }
        };
        // 84-114 and 269-291, in the pin's order and with the pin's texts: the
        // part, the inventory permission, the item, the item's type. Every one
        // is a 200 with an `LLSDAssetUploadError` whose `identifier` is
        // `UUID.Zero` and not the item's, which is 73-80's shape and not the
        // agent arm's.
        match offered {
            // The phase was `Offer`, so the frame ran the gate and wrote nothing.
            // The row's words come back at the completion, where the pin reads
            // them; `Saved` is the commit's answer and cannot arrive here.
            ObjectItemSaveAnswer::Offered(_) | ObjectItemSaveAnswer::Saved { .. } => {}
            ObjectItemSaveAnswer::Refused(refusal) => {
                let message = match refusal {
                    ObjectItemRefusal::NoPart => "object not found",
                    ObjectItemRefusal::NoInventory => "No permissions to edit objec",
                    ObjectItemRefusal::NoItem => "item not found",
                    ObjectItemRefusal::WrongType => "item is not of this type",
                    // The notecard arm has no `CanEditScript` gate at the
                    // offer, so neither of these two arrives from it; they are
                    // the script arm's two, and the arm is refused above.
                    ObjectItemRefusal::NoScript => "No permissions to edit script",
                    ObjectItemRefusal::NoNotecard => SAVE_REFUSE_NOTECARD,
                };
                return save_error(message, Uuid::nil());
            }
        }
        let pending = PendingSave {
            agent_id: exchange.agent_id,
            path: format!("/{}", Uuid::new_v4()),
            asset_id: Uuid::new_v4(),
            item_id,
            peer: exchange.peer,
            expires: Instant::now() + SAVE_TTL,
            storing: false,
            // 67-69 reads a target only for `AssetType.LSLText`, and this arm's
            // cap is the notecard's.
            compile_target: None,
            object: Some(ObjectArm { object_id, kind }),
        };
        self.register_save(exchange, pending)
    }

    /// The four steps both arms' offers end in: the two waiting-saver bounds,
    /// the path's registration on the agent's own listener, and the reply that
    /// names it. The pin repeats them at 116-137 and 297-318, once per handler,
    /// because the two handlers are separate objects; nothing between the two
    /// copies differs but the text of the arm that produced the saver.
    fn register_save(&self, exchange: &CapExchange, pending: PendingSave) -> CapAnswer {
        let path = pending.path.clone();
        let mut slots = self
            .save
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        self.drop_expired_saves(&mut slots);
        let agent_waiting = slots
            .iter()
            .filter(|slot| slot.agent_id == exchange.agent_id)
            .count();
        if agent_waiting >= MAX_AGENT_SAVES {
            let agent = exchange.agent_id.to_string();
            ferroan_diag::hit(&ferroan_diag::Hit {
                id: REGION_SAVE_AGENT_UPLOADS,
                kind: Kind::Hard,
                configured: MAX_AGENT_SAVES as u64,
                observed: agent_waiting as u64 + 1,
                action: ferroan_diag::Action::Refuse,
                route: SAVE_ROUTE,
                agent_id: Some(&agent),
            });
            return save_error("uploader limit reached for this agent", Uuid::nil());
        }
        if slots.len() >= MAX_PENDING_SAVES {
            let agent = exchange.agent_id.to_string();
            ferroan_diag::hit(&ferroan_diag::Hit {
                id: REGION_SAVE_PENDING_UPLOADS,
                kind: Kind::Hard,
                configured: MAX_PENDING_SAVES as u64,
                observed: slots.len() as u64 + 1,
                action: ferroan_diag::Action::Refuse,
                route: SAVE_ROUTE,
                agent_id: Some(&agent),
            });
            return save_error("uploader limit reached", Uuid::nil());
        }
        // 116-119 and 124-133: the path is `GetNewCapPath()`, a bare random
        // UUID (`BunchOfCaps.cs` 166-169), registered on the agent's own
        // listener before the reply names it, with `MaxDataSize` 10000000.
        // `grant_save` is the registration that carries it: the pin puts the
        // limit on the handler, so the listener has to read a body past 10000000
        // for `SimpleBinaryHandler.Handle` (103-107) to be the one that answers
        // the bare 413 above it.
        if !self.routes().grant_save(exchange.agent_id, &path) {
            return save_error("uploader path was not registered", Uuid::nil());
        }
        slots.push(pending);
        drop(slots);
        // 118-122 and 138: `LLSDAssetUploadResponse` with `uploader` and
        // `state` set and `upload_price` left at the class default 0. `data`
        // and `error` stay null, which `LLSDHelpers.SerialiseLLSDReply`
        // omits (`LLSDHelpers.cs` 79-114 skips a null field).
        let mut map = Llsd::new_map();
        map.insert("uploader", format!("{}{path}", self.public_base));
        map.insert("state", "upload");
        map.insert("upload_price", 0);
        save_llsd(map)
    }

    /// `ItemUpdater.process` (`UpdateItemAsset.cs` 416-465) and, behind its
    /// `OnUpLoad`, `CapsUpdateInventoryItemAsset`
    /// (`InventoryAccessModule.cs` 322-420).
    ///
    /// The pin's own order is `Stop()` — the handler removes itself, so a
    /// second POST on the path 404s — then the address check (420-424, 422),
    /// then `OnUpLoad == null` (428-432, 430), then `ValidateAssetData`
    /// (434-438, 436), then the save. The 430 arm is unreachable at the pin:
    /// 127 always attaches `OnUpLoad`, and an expired saver's handler is gone
    /// from the listener, which answers 404 as Ferroan's miss does.
    /// `ValidateAssetData` (378-381) returns `true` for every type, so the 436
    /// arm is unreachable too and Ferroan has no body check of its own past
    /// `region.save-upload-bytes`.
    async fn save_complete(&self, exchange: &CapExchange) -> CapAnswer {
        let pending = {
            let mut slots = self
                .save
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let Some(index) = slots.iter().position(|pending| {
                pending.path == exchange.path && pending.agent_id == exchange.agent_id
            }) else {
                return CapAnswer::miss();
            };
            if slots[index].storing {
                return CapAnswer::miss();
            }
            if slots[index].expires <= Instant::now() {
                let expired = slots.remove(index);
                self.routes().revoke(expired.agent_id, &expired.path);
                return CapAnswer::miss();
            }
            // The slot is the registered handler, and `SimpleBinaryHandler.Handle`
            // (88-152) checks its method first: another one is a bare 404 from
            // the handler itself, answered before `process`, whose `Stop()` would
            // have removed the path, so the path stays. A path nobody granted is
            // no longer registered and missed above, which leaves the listener's
            // no-handler branch to answer it as it answers any unregistered path.
            if exchange.method != "POST" {
                return save_plain(StatusCode::NOT_FOUND);
            }
            // `SimpleBinaryHandler.Handle` (88-152) is the transport the
            // uploader's own `process` runs behind, and it answers a body of
            // no bytes at all with a bare 400 and one past `MaxDataSize` with
            // a bare 413. Neither is the save's own refusal, so neither
            // carries the item's id; both are answered before `process`, whose
            // first act is `Stop()`, so neither consumes the path and a second
            // POST still finds the uploader.
            if exchange.body.is_empty() {
                return save_plain(StatusCode::BAD_REQUEST);
            }
            if exchange.body.len() > MAX_SAVE_BODY {
                let agent = exchange.agent_id.to_string();
                ferroan_diag::hit(&ferroan_diag::Hit {
                    id: REGION_SAVE_UPLOAD_BYTES,
                    kind: Kind::Hard,
                    configured: MAX_SAVE_BODY as u64,
                    observed: exchange.body.len() as u64,
                    action: ferroan_diag::Action::Refuse,
                    route: SAVE_ROUTE,
                    agent_id: Some(&agent),
                });
                return save_plain(StatusCode::PAYLOAD_TOO_LARGE);
            }
            slots[index].storing = true;
            let pending = PendingSave {
                agent_id: slots[index].agent_id,
                path: slots[index].path.clone(),
                asset_id: slots[index].asset_id,
                item_id: slots[index].item_id,
                peer: slots[index].peer,
                expires: slots[index].expires,
                storing: true,
                compile_target: slots[index].compile_target.clone(),
                object: slots[index].object.clone(),
            };
            // 418's `Stop()`: the path is consumed before the save runs, so a
            // second POST misses and the entry leaves on the guard's drop.
            self.routes().revoke(pending.agent_id, &pending.path);
            pending
        };
        let _storing = StoringSave {
            caps: self,
            path: pending.path.clone(),
        };
        // 420-424: the upload must arrive from the address the offer came
        // from. `viewer_bakes::same_uploader_address` is the pin's
        // `IPAddress.Equals`, which does not read an IPv4 address as its
        // IPv4-mapped IPv6 form; an address the listener did not record is
        // not the pin's `RemoteIPEndPoint`, which is always present, so it
        // fails as the pin's mismatch does.
        let allowed = match (pending.peer, exchange.peer) {
            (Some(stored), Some(request)) => {
                crate::viewer_bakes::same_uploader_address(stored, request)
            }
            _ => false,
        };
        if !allowed {
            return save_plain(StatusCode::UNAUTHORIZED);
        }
        // 66-104 and 230-325 build two different savers and reach two different
        // branches of one scene call, so the completion branches on the saver
        // and not on the request: the path was minted by an offer that read the
        // `task_id`, and by the time the bytes arrive the request that carries
        // them is a bare POST to a random path with no name on it.
        if let Some(arm) = pending.object.as_ref() {
            return self
                .save_complete_object(&pending, arm, &exchange.body)
                .await;
        }
        // The two gates `Scene.CapsUpdateItemAsset` (743-758) puts ahead of
        // everything else, and both answer the same `UUID.Zero` that
        // `ItemUpdater.process` (437-444) turns into the error map below, so
        // neither is a status of its own and neither writes an asset.
        //
        // 745: `!TryGetScenePresence(avatarId, out avatar)` logs and answers
        // zero. The scene's presence list is the frame's presence map, read
        // through the queued lookup `TerrainFrame::presence`
        // (`frame.rs` 10238, answered at 12739), so an upload that arrives
        // after the avatar left is refused here rather than stored. A frame
        // that is not up has no scene to look in, and a read the frame cannot
        // answer is the same absence: the pin's lookup does not throw, it
        // answers `false` (`SceneManager.cs` 454-467).
        if !self.seated(pending.agent_id).await {
            tracing::warn!(
                "ferroan-region: [CapsUpdateItemAsset]: Avatar {} cannot be found to update item asset",
                pending.agent_id
            );
            return save_error("Failed to update inventory item asset", pending.item_id);
        }
        // 753-754: `RequestModuleInterface<IInventoryAccessModule>()`, and a
        // null module answers zero without the call. Ferroan carries the
        // module's own work here, so the gate is the config key that decides
        // whether the pin registers the module at all — either of the two names
        // it ships enables one
        // (`BasicInventoryAccessModule.Initialise` 76-91,
        // `HGInventoryAccessModule.Initialise` 81-118, whose own save at
        // 289-291 runs the base first), read at `config.rs`'s
        // `inventory_access`.
        if !self.inventory_access {
            tracing::warn!(
                "ferroan-region: [CapsUpdateItemAsset]: no inventory access module for {}",
                pending.agent_id
            );
            return save_error("Failed to update inventory item asset", pending.item_id);
        }
        // `CapsUpdateInventoryItemAsset` (322-420). 324-334 reads the item
        // under the agent and refuses one it does not own; the offer already
        // ran both, and the save re-runs them because the pin's own save
        // re-reads the item (`Scene.CapsUpdateItemAsset` 736-748 reaches the
        // module, which calls `InventoryService.GetItem` again).
        let found = match &self.inventory {
            Some(client) => client
                .get_item(pending.agent_id, pending.item_id)
                .await
                .ok()
                .flatten(),
            None => None,
        };
        let Some(mut item) = found.filter(|item| item.owner == pending.agent_id) else {
            return save_error("Failed to update inventory item asset", pending.item_id);
        };
        // The switch at 337 reads the item's `InvType` and has **no default**:
        // an item whose inventory type is neither notecard nor script falls
        // straight through to the store, with no permission check and no
        // alert. Its `AssetType` matched the cap at the offer, because
        // `ItemAssetType` (145-155) reads the asset type alone, and the
        // recording's `an-inconsistent-item` case is exactly that — the pin
        // admits the offer and stores the replacement
        // (`InventoryAccessModule.cs` 337, 412, and
        // `fixtures/viewer-bakes/cases.json` 3579-3580, 3592 and 3613). No
        // viewer sends one, since the pin's own inventory service restores an
        // item's `InvType` and `AssetType` from what is already stored
        // (`XInventoryService.cs` 677-704).
        //
        // The five arms this row serves send the saving avatar one alert each,
        // and between them ask two different questions, so they are not one
        // guard. Every alert goes to the avatar's own client, which the frame
        // queues on its viewer circuit.
        //
        // The notecard's and the script's refusals sit behind
        // `m_bypassPermissions` (`PermissionsModule.cs` 1446 and 2086), which
        // `permissions_bypass` carries. The notecard's is `CanEditNotecard`
        // (341), whose agent-inventory branch (1448-1471) reads nothing but the
        // item's Modify and Copy bits; the script's is `CanEditScript` (352),
        // which first applies the configured editor set (1426-1427) and then
        // `CanViewScript` (1432), which opens with an administrator override
        // (2089-2090) before the same two bits (2122-2124). One item can
        // therefore receive the opposite decision under the two types, and an
        // administrator can save a script whose bits refuse it.
        //
        // The gesture's, the settings' and the material's arms ask neither
        // question. Each reads `item.CurrentPermissions & PermissionMask.Modify`
        // (381, 392, 403) and nothing else: no editor set, no administrator
        // override and no bypass flag, so the three refuse on every
        // configuration the two above can be admitted on, and the recording
        // carries one bypassed case for each of them.
        match item.inv_type {
            SAVE_INV_NOTECARD if !self.permissions_bypass && !can_edit_item(&item) => {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Dialog(SAVE_REFUSE_NOTECARD.to_owned(), false),
                );
                return save_error("Failed to update inventory item asset", pending.item_id);
            }
            SAVE_INV_LSL
                if !self.permissions_bypass && !self.can_edit_script(pending.agent_id, &item) =>
            {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Dialog(SAVE_REFUSE_SCRIPT.to_owned(), false),
                );
                return save_error("Failed to update inventory item asset", pending.item_id);
            }
            SAVE_INV_GESTURE if item.current_permissions & PERM_MODIFY == 0 => {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Dialog(SAVE_REFUSE_GESTURE.to_owned(), false),
                );
                return save_error("Failed to update inventory item asset", pending.item_id);
            }
            SAVE_INV_SETTINGS if item.current_permissions & PERM_MODIFY == 0 => {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Dialog(SAVE_REFUSE_SETTING.to_owned(), false),
                );
                return save_error("Failed to update inventory item asset", pending.item_id);
            }
            // 403-406: the material arm reads the same bit and refuses with the
            // settings' text copied, so one constant serves both arms and the
            // recording tells them apart by the case's own `inv_type`.
            SAVE_INV_MATERIAL if item.current_permissions & PERM_MODIFY == 0 => {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Dialog(SAVE_REFUSE_SETTING.to_owned(), false),
                );
                return save_error("Failed to update inventory item asset", pending.item_id);
            }
            SAVE_INV_NOTECARD => {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Chat(SAVE_ALERT_NOTECARD.to_owned()),
                );
            }
            SAVE_INV_LSL => {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Chat(SAVE_ALERT_SCRIPT.to_owned()),
                );
            }
            SAVE_INV_GESTURE => {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Chat(SAVE_ALERT_GESTURE.to_owned()),
                );
            }
            SAVE_INV_SETTINGS => {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Chat(SAVE_ALERT_SETTING.to_owned()),
                );
            }
            // 401-409: the material arm breaks without sending anything, so it
            // is the one admitted save the recording carries no text for. The
            // anim-set arm (361-378) is not here: its cap's delegate is
            // commented out (`UpdateItemAsset.cs` 26-29), so no upload ever
            // reaches the module with an anim-set item.
            _ => {}
        }
        // 412-419: `CreateAsset` takes the item's own name and description,
        // its asset type and the agent as creator, and the bytes are the
        // upload's (412). 413 then puts the new id on the item, 414 stores the
        // document, 416 writes the item back and 419 answers `asset.FullID` —
        // and the two writes do **not** run under one rule, because the pin
        // parts on how each one fails.
        //
        // A **refusal** is a value the service returns. `AssetService.Store`
        // answers `UUID.Zero` when its database could not take the document
        // (177-180), and `AssetServerPostHandler.cs` 106-112 serializes that
        // answer as a **200** carrying the zero as its `<string>`, setting no
        // status of its own on the path. `AssetClient::store` reads a completed
        // exchange whose reply reaches no UUID but the zero as `Ok(None)`
        // (`remote_asset.rs` 134-148), and 412-420 reads neither result: 416
        // runs and **persists** 413's repoint. The item is therefore left
        // pointing at an asset nothing stored, and 419 answers the id that was
        // never stored to a viewer told the save completed.
        //
        // A **failure** is a throw, and it takes everything after it with it.
        // Once the service sits behind HTTP the throw is no longer an exception
        // the caller can catch: the pin's handler catches nothing around `Store`
        // (108, over `BaseStreamHandler.cs` 71), so it leaves the method and the
        // server's catch-all turns it into a 500 (`BaseHttpServer.cs` 870-880),
        // and an outage, a proxy or a listener that is shutting down answers the
        // same way with a status and no document. A status that is not a success
        // is therefore the throw's wire form and not the refusal's, and
        // `AssetClient::store` reports it as `Err` — as `InventoryClient`'s own
        // transport already does for 416 (`inventory.rs` 504-506). Reading one as
        // the refusal would file a fault the service never answered beside the
        // answer it did give, and the save would then persist 413's repoint onto
        // an asset nothing stored and nothing ever could: the last working
        // reference of an item whose content was never uploaded is gone, which is
        // the one loss the pin's throw avoids.
        //
        // An exception at 414 passes through 413-419, and one at 416 — the
        // item's own write failing inside `InventoryService.UpdateItem`'s
        // `StoreItem` (`XInventoryService.cs` 709) — passes through 419 the
        // same way, for nothing between the two and the caller catches either.
        // Both reach `Scene.CapsUpdateItemAsset`'s unguarded module call
        // (`Scene.Inventory.cs` 754) and so skip 755-756, which sits behind the
        // module's answer; the item keeps the reference it had, and the throw
        // reaches `SimpleBinaryHandler.Handle`'s catch-all
        // (`SimpleBinaryHandler.cs` 140-150), which answers a bare 500 by which
        // time `Stop()` (418) has consumed the path.
        //
        // So the two are told apart here, and the difference is kept where the
        // pin keeps it: the item's persisted reference. Ferroan's client reports
        // a failure as `Err`, on either of the two writes, and a region with no
        // asset client at all cannot store either, so those take 416 and
        // 755-756 with them and leave the item as the service holds it. What
        // neither does is answer the 500:
        // [D-Q857](../../../docs/decisions/D-Q857-a-save-the-services-refuse-still-answers-the-new-asset-id.md)
        // decides that the completion is answered, and 419's id goes out either
        // way. The recording carries one case of each shape,
        // `an-asset-store-that-refuses` and `an-asset-store-that-throws` in
        // `fixtures/viewer-bakes/cases.json`, and each records the reference the
        // item was left pointing at — the new id in the first, the one it had in
        // the second — so both are compared against the pin on the item and the
        // second only on the status. The third shape, 416's own throw, is
        // `an-inventory-write-that-throws`: the asset store takes the document,
        // the item's write fails, and the compile target is never stored.
        let asset = Asset {
            id: pending.asset_id,
            name: item.name.clone(),
            description: item.description.clone(),
            type_code: i8::try_from(item.asset_type).unwrap_or(SAVE_ASSET_NOTECARD),
            local: false,
            temporary: false,
            creator_id: pending.agent_id.to_string(),
            flags: 0,
            data: exchange.body.clone(),
            upload_attempts: 0,
        };
        let failed = match &self.assets {
            Some(client) => client.store(&asset).await.is_err(),
            None => true,
        };
        if !failed {
            item.asset_id = pending.asset_id;
            // 416: the item's own write. `None` is not a failure — there is no
            // client to fail, and 723 would find no item either, so
            // `store_script_compile_target` returns without writing one — but
            // an `Err` is 416's throw, and it takes 755-756 with it the way
            // 414's does: the item keeps the reference the service holds, which
            // is the one it had, and the compile target is never stored.
            let write_failed = match &self.inventory {
                Some(client) => client.update_item(&item).await.is_err(),
                None => false,
            };
            if !write_failed {
                // 755-756: the scene stores the compile target the offer read
                // once the module has answered. Its `!newAssetId.IsZero()` half
                // is always true — 419 answers `asset.FullID`, the id
                // `CreateAsset` minted (`Scene.Inventory.cs` 1650-1657), and
                // every refusal above returned before it — so the target the
                // offer carried is all that decides. A failed store skips it
                // with 416, the module's answer being the throw's first stop.
                if let Some(target) = &pending.compile_target {
                    self.store_script_compile_target(pending.agent_id, pending.item_id, target)
                        .await;
                }
            }
        }
        // 449-456: `LLSDAssetUploadComplete` with the stored asset, the item
        // the save repointed and `state` "complete"; `error` stays null and
        // the four mask fields keep the class default 0.
        let mut map = Llsd::new_map();
        map.insert("new_asset", pending.asset_id.to_string());
        map.insert("new_inventory_item", pending.item_id);
        map.insert("state", "complete");
        map.insert("new_next_owner_mask", 0);
        map.insert("new_group_mask", 0);
        map.insert("new_everyone_mask", 0);
        map.insert("inventory_item_flags", 0);
        save_llsd(map)
    }

    /// The object arm's completion: `ItemUpdater.process` (416-465) with
    /// `OnUpLoad` reaching the second branch of `Scene.CapsUpdateItemAsset`
    /// (760-859) rather than the inventory module's.
    ///
    /// Everything the transport answers has already run above — the path's
    /// `Stop()`, the 401, the empty body's 400 and the 413 past `MaxDataSize`
    /// are the uploader's, and both arms share one — so what is left is the
    /// pin's own order: the presence gate (745-749), the part and the item
    /// (760-772), the item's own gate and its alert (777-788), the asset
    /// (851-853) and the row's repoint (854-856).
    ///
    /// The gates the offer ran are run again, because the pin's are too, and
    /// because between the two POSTs the prim can have been deleted, the item
    /// taken out of it, or the agent's permission taken away. The scene call's
    /// gates are not the offer's, though: `CanEditNotecard` (782-786) is reached
    /// only here, and the item's type (106) is the offer's test alone, because
    /// the pin's switch (777-850) has no default. So the completion asks the door
    /// for [`ObjectItemPhase::Save`] first, and the words the asset is stored
    /// under are the row's as that gate read them — 852's own order, gate then
    /// `CreateAsset` then `Store` then the write at 856.
    ///
    /// A refusal here is the agent arm's text and not the script arm's:
    /// `ItemUpdater.process` (437-444) turns a zero answer into
    /// `Failed to update inventory item asset` with the item's own id, and that
    /// is the closure 127 subscribed, so every way this branch comes back empty
    /// answers the same thing.
    async fn save_complete_object(
        &self,
        pending: &PendingSave,
        arm: &ObjectArm,
        body: &[u8],
    ) -> CapAnswer {
        let refused = || save_error("Failed to update inventory item asset", pending.item_id);
        let Some(frame) = self.frame.get() else {
            return refused();
        };
        // 745-749: the presence gate, which both branches of the scene call
        // reach before anything else. A frame that is not up has no scene to
        // look in, and a read the frame cannot answer is the same absence the
        // pin's own lookup answers.
        if !self.seated(pending.agent_id).await {
            tracing::warn!(
                "ferroan-region: [CapsUpdateItemAsset]: Avatar {} cannot be found to update its prim item asset",
                pending.agent_id
            );
            return refused();
        }
        // 760-788 through the same door the offer used, at the phase that runs
        // the scene call's own gates and writes nothing: the part, the item,
        // `CanEditObjectInventory` and the arm's gate inside the switch.
        let posted = match frame
            .save_object_item_asset(
                pending.agent_id,
                arm.object_id,
                pending.item_id,
                arm.kind,
                ObjectItemPhase::Save,
            )
            .map_err(|error| error.to_string())
        {
            Ok(gate) => gate.wait().await.map_err(|error| error.to_string()),
            Err(error) => Err(error),
        };
        let offered = match posted {
            Ok(answer) => answer,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the object save for {}/{} could not be gated: {error}",
                    arm.object_id,
                    pending.item_id
                );
                return refused();
            }
        };
        match offered {
            // 782-786: `CanEditNotecard`'s prim-inventory branch, and the only
            // refusal in this branch that alerts before it answers zero.
            ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoNotecard) => {
                self.alert(
                    &pending.agent_id,
                    ViewerAlert::Dialog(SAVE_REFUSE_NOTECARD.to_owned(), false),
                );
                refused()
            }
            // 760-775: a part that is gone, an item that is gone and an
            // inventory the agent may not edit. None of the three alerts, which
            // is 760-788's own shape. A row of another type cannot reach this
            // arm either: the type is the offer's test alone (106-114), because
            // the pin's switch (777-850) has no default and falls through it to
            // the write.
            ObjectItemSaveAnswer::Refused(_) | ObjectItemSaveAnswer::Saved { .. } => refused(),
            ObjectItemSaveAnswer::Offered(facts) => {
                // 788: `SendAlertMessage("Notecard updated")`, on the saving
                // avatar's own client and before the store runs. The script
                // arm's twin at 790-797 sends nothing, and this arm has no
                // script rows: the offer's type check refused them. It sits
                // inside 777's switch and not inside the cap's name, so a row
                // whose inventory type is another's falls through every case,
                // is stored at 852-856 like any other, and speaks nothing.
                if facts.inv_type == INV_TYPE_NOTECARD {
                    self.alert(
                        &pending.agent_id,
                        ViewerAlert::Chat(SAVE_ALERT_NOTECARD.to_owned()),
                    );
                }
                // 852-853: `CreateAsset` takes the row's own name and
                // description, the row's own **asset** type — `(sbyte)item.Type`,
                // the number `ItemAssetType` (153-154) compared at the offer and
                // not `item.InvType`, which 777's switch reads — and the agent as
                // creator, and the bytes are the upload's. The row is the one the
                // gate above read a moment ago, which is 852's own order and not
                // the offer's.
                let asset = Asset {
                    id: pending.asset_id,
                    name: facts.name.clone(),
                    description: facts.description.clone(),
                    type_code: i8::try_from(facts.asset_type).unwrap_or(SAVE_ASSET_NOTECARD),
                    local: false,
                    temporary: false,
                    creator_id: pending.agent_id.to_string(),
                    flags: 0,
                    data: body.to_vec(),
                    upload_attempts: 0,
                };
                // 854: `AssetService.Store(asset)`. Its answer is read, and read
                // only to tell apart the two shapes [D-Q857](../../../docs/decisions/D-Q857-a-save-the-services-refuse-still-answers-the-new-asset-id.md)
                // separates. `Ok(false)` is the service's own **refusal** — the
                // database would not take the document and `Store` answers
                // `UUID.Zero` (`AssetService.cs` 177-180) over a 200 — which the
                // pin discards at 854 and runs 856 after anyway, so the repoint
                // below runs on it here too. `Err` is a fault inside the service,
                // which leaves the method and takes 856 with it, and a region
                // whose `[AssetService]` names no URI has no client to call at
                // all (`AssetClient::new` answers `None` for an empty base,
                // `remote_asset.rs` 63-70, the two bases being read apart at
                // `config.rs` 989-990). Those two are the shapes the warning
                // below names: the repoint is skipped, the viewer is still
                // answered with the minted id, and nothing used to say so.
                let store_failed = match &self.assets {
                    Some(client) => match client.store(&asset).await {
                        Ok(_) => None,
                        Err(failure) => Some(failure.to_string()),
                    },
                    None => Some("no asset service is configured".to_owned()),
                };
                if let Some(reason) = store_failed {
                    // The 856 repoint did not run, so the row keeps the asset it
                    // held and the completion below hands the viewer an id no row
                    // points at. That is D-Q857's decided divergence and not a new
                    // one — the pin answers a bare 500 where this answers the
                    // completion — but a viewer holding an id nothing points at is
                    // at least visible in the readout, which the round that made
                    // the `Commit` refusal loud left this branch without. The warn
                    // and not a limit id is for the reason given at the `Commit`
                    // refusal's own comment below; the one bound inside the store,
                    // the reply's byte count, already reports itself as
                    // `ASSET_REMOTE_BODY` in `remote_asset.rs`.
                    tracing::warn!(
                        "ferroan-region: the object save for {}/{} was not stored and the row \
                         was left on the asset it held: {reason}; the viewer is answered with \
                         the minted one",
                        arm.object_id,
                        pending.item_id
                    );
                } else {
                    // 856: `sop.Inventory.UpdateInventoryItem(item)`, the row's
                    // repoint and nothing more. It stops no script: the
                    // `RemoveScriptInstance` at 927 belongs to the task-script
                    // arm's scene call and this branch never reaches it, so
                    // [`ObjectItemSaveAnswer::Saved`]'s `stopped` is false here
                    // whatever the row carried.
                    //
                    // The frame's answer to this phase is bound, awaited and
                    // read. It was fire-and-forget, on two reasons, and the first
                    // still holds: 856's `UpdateInventoryItem` returns void, so
                    // there is no pin behaviour a refusal could match and the
                    // viewer is answered the completion either way, as
                    // [D-Q857](../../../docs/decisions/D-Q857-a-save-the-services-refuse-still-answers-the-new-asset-id.md)
                    // rules for a write the services refuse. The second did not
                    // hold, and it was the one that mattered: the Commit is not a
                    // void call. It re-runs the part, the item,
                    // `CanEditObjectInventory` and the arm's own gate *after* the
                    // asset was stored, so between the two POSTs the prim can have
                    // been deleted, the item taken out of it or the agent's
                    // permission taken away, and the frame then answers `Refused`
                    // with the row left as it stood. Dropping the `Pending` left
                    // two things undone — nothing said so, and the 856 repoint was
                    // unordered against the reply the pin writes after it.
                    // Awaiting orders the write ahead of the completion, and the
                    // warn names the object, the item and the refusal.
                    //
                    // What is left is the divergence
                    // `crates/ferroan-region/entries/saved-item-in-object-q896.md`
                    // records: a stored asset no row points at, answered as a
                    // completion. It is logged and not answered as an error
                    // because the pin has no refusal at 856 to answer, and a warn
                    // and not a limit id because nothing here is bounded — the
                    // refusal is a state the frame found and not a capacity the
                    // region ran into, so there is no configured figure for
                    // `ferroan_diag::observe` to take a high-water against. A
                    // frame that cannot be asked at all, or that cannot answer, is
                    // logged as it always was.
                    let committed = match frame
                        .save_object_item_asset(
                            pending.agent_id,
                            arm.object_id,
                            pending.item_id,
                            arm.kind,
                            ObjectItemPhase::Commit(ObjectItemCommit {
                                asset_id: pending.asset_id,
                                running: false,
                                experience: Uuid::nil(),
                                compile_target: None,
                            }),
                        )
                        .map_err(|error| error.to_string())
                    {
                        Ok(gate) => gate.wait().await.map_err(|error| error.to_string()),
                        Err(error) => Err(error),
                    };
                    match committed {
                        Ok(ObjectItemSaveAnswer::Saved { .. }) => {}
                        Ok(ObjectItemSaveAnswer::Refused(refusal)) => {
                            tracing::warn!(
                                "ferroan-region: the object save for {}/{} was stored but the \
                                 frame refused the write at 856: {refusal:?}; the row keeps the \
                                 asset id it held and the viewer is answered with the minted one",
                                arm.object_id,
                                pending.item_id
                            );
                        }
                        // A Commit answers the write or a refusal, never an offer.
                        // The arm is here so the match stays exhaustive without an
                        // `unreachable!`, and it says so if the door ever changes.
                        Ok(ObjectItemSaveAnswer::Offered(_)) => {
                            tracing::warn!(
                                "ferroan-region: the object save for {}/{} was stored and the \
                                 frame answered an offer to the write it was asked for",
                                arm.object_id,
                                pending.item_id
                            );
                        }
                        Err(error) => {
                            tracing::warn!(
                                "ferroan-region: the object save for {}/{} was stored but not written: {error}",
                                arm.object_id,
                                pending.item_id
                            );
                        }
                    }
                }
                // 449-456: `LLSDAssetUploadComplete`, the seven-field shape
                // both arms answer, because `ItemUpdated` (163-170) answers
                // whatever the scene call returned and the two branches differ
                // in where the item is read from and not in what is answered.
                let mut map = Llsd::new_map();
                map.insert("new_asset", pending.asset_id.to_string());
                map.insert("new_inventory_item", pending.item_id);
                map.insert("state", "complete");
                map.insert("new_next_owner_mask", 0);
                map.insert("new_group_mask", 0);
                map.insert("new_everyone_mask", 0);
                map.insert("inventory_item_flags", 0);
                save_llsd(map)
            }
        }
    }

    /// `Scene.StoreScriptCompileTarget` (`Scene.Inventory.cs` 721-731): keep the
    /// compile target a script save named in the item's own flags, where
    /// [`apply_save_target`] puts it.
    ///
    /// 723 re-reads the item from the service rather than reusing the copy the
    /// save just wrote, so the flags this starts from are the ones the service
    /// holds, and 724-725 leaves every kind of item but a script alone. 726
    /// applies the rule, 727-728 writes nothing when the rule changed no bit —
    /// so a save that names the target an item already carries costs no second
    /// write — and 729-730 stores the item with the flags it now has.
    ///
    /// The pin's region hands the rule its own engine-name function
    /// (`ScriptEngineCodeFor` 294-308) and filters an "engine:" target through
    /// `SaveTargetHere` (314-315), which answers none on a region that keeps no
    /// engine choices. `script_engine_choice` carries that switch and
    /// [`save_target_here`] is the filter, so on such a region an "engine:"
    /// target, named or bare, reaches 726 as no target at all and 727-728 finds
    /// no bit to change. The pin closes the same door a second way —
    /// `ScriptEngineCodeFor` answers `None` for every name while the switch is
    /// off (295-296) — and both leave the item as it was. Where the switch is
    /// on, the rule answers engine names from its table alone, which is the
    /// lookup at 297-307.
    async fn store_script_compile_target(&self, agent: Uuid, item_id: Uuid, target: &str) {
        let Some(client) = &self.inventory else {
            // No inventory service: 723 finds no item and 724-725 return.
            return;
        };
        let Some(mut item) = client.get_item(agent, item_id).await.ok().flatten() else {
            return;
        };
        if item.inv_type != SAVE_INV_LSL {
            return;
        }
        let flags = apply_save_target(
            item.flags,
            save_target_here(target, self.script_engine_choice),
        );
        if flags == item.flags {
            return;
        }
        item.flags = flags;
        let _ = client.update_item(&item).await;
    }

    /// Whether `agent` is a presence in the region's scene: the lookup
    /// `Scene.CapsUpdateItemAsset` (745) makes through `TryGetScenePresence`,
    /// and `InventoryAccessModule.CapsUpdateInventoryItemAsset` reaches
    /// through the same presence as `avatar.ControllingClient` (341-358).
    /// Every way the lookup comes back without a presence answers `false`,
    /// which is what the pin's own lookup answers when the agent is not in the
    /// scene (`SceneManager.cs` 454-467): a frame that is not up, an agent the
    /// frame holds no pose for, and a frame that cannot answer the read.
    async fn seated(&self, agent: Uuid) -> bool {
        let Some(frame) = self.frame.get() else {
            return false;
        };
        let present = match frame.presence(agent) {
            Ok(pending) => pending.wait().await,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the save presence read for {agent} failed: {error}"
                );
                return false;
            }
        };
        match present {
            Ok(Some(_)) => true,
            Ok(None) => false,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the save presence read for {agent} failed: {error}"
                );
                false
            }
        }
    }

    /// Queue one of the module's alerts on the saving avatar's viewer circuit
    /// (`InventoryAccessModule.cs` 341-358). A region with no frame up has no
    /// circuit to queue it on, and the pin's own send to a client whose circuit
    /// is closed reaches nobody, so the alert is dropped and the save carries
    /// on: neither call's answer is read.
    fn alert(&self, agent: &Uuid, alert: ViewerAlert) {
        let Some(frame) = self.frame.get() else {
            return;
        };
        if let Err(error) = frame.viewer_alert(*agent, alert) {
            tracing::warn!(
                "ferroan-region: the saved-item alert for {agent} was not queued: {error}"
            );
        }
    }

    fn clear_save(&self, path: &str) {
        let mut slots = self
            .save
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(index) = slots.iter().position(|pending| pending.path == path) {
            let pending = slots.remove(index);
            self.routes().revoke(pending.agent_id, &pending.path);
        }
    }

    fn drop_expired_saves(&self, slots: &mut Vec<PendingSave>) {
        let now = Instant::now();
        let expired = slots
            .iter()
            .filter(|pending| pending.expires <= now)
            .map(|pending| (pending.agent_id, pending.path.clone()))
            .collect::<Vec<_>>();
        slots.retain(|pending| pending.expires > now);
        for (agent_id, path) in expired {
            self.routes().revoke(agent_id, &path);
        }
    }

    /// A repeated "Calculate weights & fee" leaves one waiting mesh path.
    /// A storing mesh upload stays. A texture, sound or animation stays.
    fn drop_waiting_mesh_fees(&self, slots: &mut Vec<PendingUpload>, agent_id: Uuid) {
        let stale = slots
            .iter()
            .filter(|slot| slot.agent_id == agent_id && slot.mesh && !slot.storing)
            .map(|slot| (slot.agent_id, slot.path.clone()))
            .collect::<Vec<_>>();
        if stale.is_empty() {
            return;
        }
        slots.retain(|slot| !(slot.agent_id == agent_id && slot.mesh && !slot.storing));
        for (agent_id, path) in stale {
            self.routes().revoke(agent_id, &path);
        }
    }

    fn drop_expired(&self, slots: &mut Vec<PendingUpload>) {
        let now = Instant::now();
        let expired = slots
            .iter()
            .filter(|pending| pending.expires <= now)
            .map(|pending| (pending.agent_id, pending.path.clone()))
            .collect::<Vec<_>>();
        slots.retain(|pending| pending.expires > now);
        for (agent_id, path) in expired {
            self.routes().revoke(agent_id, &path);
        }
    }

    /// `PermissionsModule.IsAdministrator` (617-631) through the region's live
    /// gate, answering no administrator before [`Self::bind_staff`] has run.
    /// The pin asks it twice on the way to a script decision — 1426 for the
    /// editor set and 2089 for the override — and one read answers both,
    /// nothing between them changing the answer.
    fn is_administrator(&self, agent: Uuid) -> bool {
        self.gate
            .get()
            .is_some_and(|gate| gate.is_administrator(agent))
    }

    /// `CanEditScript` (1421-1433) for an item in the agent's own inventory,
    /// the only shape a saved-item save reaches: both arms pass `UUID.Zero` as
    /// the object id (`InventoryAccessModule.cs` 341 and 352), so the
    /// permissions module takes the agent-inventory branch of each read and the
    /// prim-inventory arms (1472-1516, 2127-) belong to the object arm this row
    /// does not serve.
    ///
    /// Bypass is not asked here. The caller's guard has already answered it,
    /// which is the order the pin's own two reads keep — `CanEditScript` 1424
    /// and `CanViewScript` 2086 each return `m_bypassPermissionsValue` first,
    /// and `permissions_bypass` is that value.
    fn can_edit_script(&self, agent: Uuid, item: &InvItem) -> bool {
        let administrator = self.is_administrator(agent);
        // 1426-1427: the configured editor set overrides the item's bits.
        if self.script_editors == ScriptEditors::Administrators && !administrator {
            return false;
        }
        // 2089-2090: a god is a god is a god, and the bits never run.
        if administrator {
            return true;
        }
        can_edit_item(item)
    }

    fn is_bad(&self, id: Uuid) -> bool {
        let mut cache = self.bad.lock().unwrap_or_else(|poison| poison.into_inner());
        let now = Instant::now();
        cache.retain(|(_, at)| now.duration_since(*at) < BAD_TTL);
        cache.iter().any(|(found, _)| *found == id)
    }

    fn remember_bad(&self, id: Uuid) {
        let mut cache = self.bad.lock().unwrap_or_else(|poison| poison.into_inner());
        let now = Instant::now();
        cache.retain(|(_, at)| now.duration_since(*at) < BAD_TTL);
        if cache.iter().any(|(found, _)| *found == id) {
            return;
        }
        if cache.len() >= BAD_LIMIT {
            cache.remove(0);
        }
        cache.push((id, now));
    }
}

fn clone_pending(pending: &PendingUpload) -> PendingUpload {
    PendingUpload {
        agent_id: pending.agent_id,
        path: pending.path.clone(),
        asset_id: pending.asset_id,
        item_id: pending.item_id,
        name: pending.name.clone(),
        description: pending.description.clone(),
        folder: pending.folder,
        asset_type: pending.asset_type,
        inv_type: pending.inv_type,
        next_owner: pending.next_owner,
        group_mask: pending.group_mask,
        everyone_mask: pending.everyone_mask,
        expires: pending.expires,
        storing: pending.storing,
        mesh: pending.mesh,
        cost: pending.cost,
    }
}

/// Clears a storing slot when the POST finishes or the future is dropped.
struct StoringUpload<'a> {
    caps: &'a FetchCaps,
    path: String,
}

impl Drop for StoringUpload<'_> {
    fn drop(&mut self) {
        self.caps.clear_upload(&self.path);
    }
}

/// Clears a storing saver when the POST finishes or the future is dropped,
/// as [`StoringUpload`] does for an upload (Q857).
struct StoringSave<'a> {
    caps: &'a FetchCaps,
    path: String,
}

impl Drop for StoringSave<'_> {
    fn drop(&mut self) {
        self.caps.clear_save(&self.path);
    }
}

/// The route both savers report their bounds under.
const SAVE_ROUTE: &str = "save-asset";

/// What [`save_request`] made of one request: the map the delegate reads, or
/// the answer the handler gave before any delegate ran.
enum SaveRequest {
    Answered(CapAnswer),
    Map(Llsd),
}

/// `SimpleOSDMapHandler.Handle` (88-119), the three gates every one of the
/// block's seven savers passes before its own delegate runs.
///
/// Another method is answered 404 (91-95) and a body that will not deserialize,
/// or that deserializes to no map, a bare 400 (96-110): the handler casts the
/// deserialized value to a map, and a value that is not one throws in the same
/// place. None of the three sets a content type, so `HttpResponse` sends its
/// default (`HttpResponse.cs` 10, read at 262). The cap is registered for the
/// life of the region, so a 404 here is the handler's own and not the
/// listener's no-handler branch.
///
/// The deserialization at 99 is `OSDParser.Deserialize(httpRequest.InputStream)`
/// and not an XML read: the stream overload at libopenmetaverse `a3596616`
/// `StructuredData.cs` 2429-2460 sniffs the first fifteen bytes and picks XML,
/// notation, binary or JSON, and every one of the seven savers is behind it.
/// [`deserialize_body`] is that dispatch already ported for the build window's
/// three cost caps, and the sniff table both read is
/// `fixtures/region-write/cases/sniff.txt`. Reading XML alone here answered a
/// bare 400 to a JSON `{}` the pin casts to an empty map and takes through to
/// the delegate, whose nil item id is the refusal that goes out as a 200
/// (`UpdateItemAsset.cs` 73-80) — Q880's first ground.
///
/// The gates run ahead of every delegate, including the anim-set's, which is
/// why [`save_offer_unhandled`] passes through them and answers nothing else.
fn save_request(exchange: &CapExchange) -> SaveRequest {
    if exchange.method != "POST" {
        return SaveRequest::Answered(save_plain(StatusCode::NOT_FOUND));
    }
    // The body is deserialized before the delegate runs. A delegate's own
    // swallowed throw (`UpdateItemAsset.cs` 57-71) leaves both ids at
    // `UUID.Zero` and answers the zero-item refusal, so a body that parses and
    // names no usable item is a different case from one that does not parse.
    // The route is the cap's own name, which is what the JSON arm's two
    // bounds report under (`region.cap-json-bytes`, `region.cap-json-depth`).
    let Some(body) = deserialize_body(&exchange.name, &exchange.body) else {
        return SaveRequest::Answered(save_plain(StatusCode::BAD_REQUEST));
    };
    // The handler casts the deserialized value to a map, and a value that is
    // not one throws in the same place and answers the same bare 400.
    if body.as_map().is_none() {
        return SaveRequest::Answered(save_plain(StatusCode::BAD_REQUEST));
    }
    SaveRequest::Map(body)
}

/// `UpdateAnimSetItemAsset` (`UpdateItemAsset.cs` 26-29), whose whole body is
/// one commented-out call to `UpdateInventoryItemAsset` with
/// `CustomInventoryType.AnimationSet`.
///
/// The cap is registered and answered — 257 puts its path on the listener with
/// `addToListener: true`, and 258's partner is commented out, so the anim-set is
/// the one saver in the block with a single name — but its delegate reads no
/// field, mints no uploader path, stores no asset and writes no item. What a
/// viewer sees is therefore the handler's own three gates and a bare 200 with no
/// body behind them, which [`save_plain`] answers, and the module's anim-set arm
/// (`InventoryAccessModule.cs` 361-378) is unreachable for the same reason. Its
/// refusal at 374 — whose `{0}` placeholder is never filled — is never sent.
fn save_offer_unhandled(exchange: &CapExchange) -> CapAnswer {
    match save_request(exchange) {
        SaveRequest::Answered(answer) => answer,
        SaveRequest::Map(_) => save_plain(StatusCode::OK),
    }
}

/// `LLSDAssetUploadError` on its own (`LLSDAssetUploadResponse.cs` 33-37):
/// `message` and `identifier`, both always written because neither field is
/// ever null. The offer's refusals and the save's one answer this class
/// directly (`UpdateItemAsset.cs` 73-80, 107-114 and 442-448), not wrapped in
/// an `LLSDAssetUploadResponse` the way the funds refusal above is, so the
/// shape is the error map alone.
fn save_error(message: &str, identifier: Uuid) -> CapAnswer {
    let mut error = Llsd::new_map();
    error.insert("message", message);
    error.insert("identifier", identifier);
    save_llsd(error)
}

/// One saved-asset capability reply, bounded by its own id
/// (`region.save-llsd`) rather than the inventory fetch's.
fn save_llsd(body: Llsd) -> CapAnswer {
    let bytes = to_xml(&body);
    if bytes.len() > MAX_LLSD {
        ferroan_diag::refuse(
            REGION_SAVE_LLSD,
            Kind::Hard,
            MAX_LLSD as u64,
            bytes.len() as u64,
            SAVE_ROUTE,
        );
        return save_plain(StatusCode::BAD_REQUEST);
    }
    CapAnswer {
        handled: true,
        status: StatusCode::OK,
        content_type: HTML_DEFAULT.to_owned(),
        body: bytes,
        content_range: None,
    }
}

/// A saved-item route's transport answer: a bare body, and the type the wire
/// carries.
///
/// Neither `SimpleOSDMapHandler.Handle` (88-133) nor `SimpleBinaryHandler.Handle`
/// (88-152) sets a content type, and `BaseHttpServer.HandleRequest` sets
/// `response.ContentType` only on the stream-handler branch (729), not on the
/// simple-handler branch it reaches these through (706-719). `HttpResponse`
/// therefore sends `DefaultContentType` on the wire (`HttpResponse.cs` 10, read
/// at 262) — `text/html;charset=UTF-8`, not the LLSD type the body is written in
/// and not `text/plain`. The recording reads the handler's own header, and the
/// 37 saved-item offers it carries and the 27 uploads that follow one record that
/// header as null, so the type below is witnessed by the literal the tests spell
/// and not by the recording.
fn save_plain(status: StatusCode) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: HTML_DEFAULT.to_owned(),
        body: Vec::new(),
        content_range: None,
    }
}

/// The item's own current permissions, both Modify and Copy: the test
/// `CanEditNotecard`'s agent-inventory branch ends with
/// (`PermissionsModule.cs` 1443-1518 at Pin10, the branch at 1448-1472 and the
/// bits at 1466-1471) and the test `CanViewScript`'s ends with (2083-2090 and
/// 2092-2125, the bits at 2122-2124). A notecard save asks this and nothing
/// else. A script save asks [`FetchCaps::can_edit_script`], which puts the
/// configured editor set and an administrator read in front of it.
///
/// Both functions reach their `LibraryRootFolder.FindItem` fallback (1452-1458
/// and 2096-2102) only when `InventoryService.GetItem` answered null, and the
/// item here is not null: a save without one answered `Failed to update
/// inventory item asset` before it reached the switch. The prim-inventory arms
/// of the same two functions (1473-1517 and 2126-) belong to the object arm
/// this row does not serve.
fn can_edit_item(item: &InvItem) -> bool {
    item.current_permissions & (PERM_MODIFY | PERM_COPY) == (PERM_MODIFY | PERM_COPY)
}

fn upload_kind(inventory_type: &str, asset_type: &str) -> Option<(i8, i8)> {
    // A mesh fee still takes an uploader path. The model POST does not store.
    if asset_type == "mesh" || inventory_type == "mesh" {
        return Some((6, 6));
    }
    if inventory_type == "sound" || asset_type == "sound" && inventory_type.is_empty() {
        return Some((1, 1));
    }
    if inventory_type == "animation"
        || asset_type == "animatn"
        || asset_type == "animation" && inventory_type.is_empty()
    {
        return Some((20, 19));
    }
    if inventory_type == "texture"
        || asset_type == "texture"
        || inventory_type.is_empty() && asset_type.is_empty()
    {
        return Some((0, 0));
    }
    None
}

fn upload_permissions(
    next_owner: u32,
    group_mask: u32,
    everyone_mask: u32,
) -> (u32, u32, u32, u32) {
    let base = PERM_ALL | PERM_EXPORT;
    let group = base & group_mask;
    let everyone = base & everyone_mask;
    let mut next = base & next_owner;
    if next & PERM_ALL == 0 {
        next = PERM_TRANSFER;
    }
    (base, group, everyone, next)
}

fn mesh_fee_data() -> Llsd {
    let mut breakdown = Llsd::new_map();
    breakdown.insert("mesh_streaming", 0);
    breakdown.insert("mesh_physics", 0);
    breakdown.insert("mesh_instance", 0);
    breakdown.insert("texture", 0);
    breakdown.insert("model", 0);
    let mut data = Llsd::new_map();
    data.insert("resource_cost", 0.0);
    data.insert("model_streaming_cost", 0.0);
    data.insert("simulation_cost", 0.0);
    data.insert("physics_cost", 0.0);
    data.insert("upload_price_breakdown", breakdown);
    data
}

/// A cut counted in UTF-16 code units, the measure C#'s `Substring(0, units)`
/// counts in, so an astral character counts twice. The two differ at the
/// boundary and not inside it. .NET takes the `units`-th unit whatever it holds
/// and so splits a surrogate pair, leaving a lone surrogate its UTF-8 encoder
/// writes as U+FFFD (`Encoding.UTF8.GetBytes`'s fallback); this keeps only the
/// whole characters that fit, so the same name comes back one unit shorter and
/// with no replacement character. Two readers share the helper: the upload and
/// save caps' name and description, and `inventory_category_caps`' folder name
/// at `BunchOfCaps.cs` 1245-1246, which cuts to 63 (Q911). The boundary stands
/// as it is for that reason: moving the helper would move those two caps'
/// behaviour, which is not Q911's to move, so `docs/found/Q911.md` records the
/// divergence and the test that names it.
pub(crate) fn truncate_utf16(text: &str, units: usize) -> String {
    let mut count = 0;
    let mut end = 0;
    for ch in text.chars() {
        let width = ch.len_utf16();
        if count + width > units {
            break;
        }
        count += width;
        end += ch.len_utf8();
    }
    text[..end].to_string()
}

fn upload_error(message: &str) -> CapAnswer {
    let mut error = Llsd::new_map();
    error.insert("message", message);
    error.insert("identifier", Uuid::nil());
    let mut map = Llsd::new_map();
    map.insert("uploader", "");
    map.insert("state", "error");
    map.insert("error", error);
    llsd_ok(map)
}

fn upload_failed(pending: &PendingUpload, message: &str) -> CapAnswer {
    let mut error = Llsd::new_map();
    error.insert("message", message);
    error.insert("identifier", pending.item_id);
    let mut map = Llsd::new_map();
    map.insert("state", "failed");
    map.insert("new_inventory_item", pending.item_id);
    map.insert("error", error);
    llsd_ok(map)
}

/// 573–579 answer the offer's funds refusal with a fresh
/// `LLSDAssetUploadResponse`: `uploader` "", `state` "error" and the error
/// map (`identifier` UUID.Zero, 574), while `upload_price` keeps the class
/// default 0 — 634 writes the price only to the passing response — and
/// `data` stays null, which `SerializeOSDType` leaves out. The
/// pre-existing `upload_error` callers keep the reduced shape until their
/// alignment row (D191).
fn upload_error_funds(message: &str) -> CapAnswer {
    let mut error = Llsd::new_map();
    error.insert("message", message);
    error.insert("identifier", Uuid::nil());
    let mut map = Llsd::new_map();
    map.insert("uploader", "");
    map.insert("state", "error");
    map.insert("upload_price", 0);
    map.insert("error", error);
    llsd_ok(map)
}

/// 692–695 set `m_error` and return before anything else runs, so
/// `uploaderCaps` serialises the refusal (2505–2535) from the
/// `LLSDAssetUploadComplete` the class defaults and the request left:
/// `new_asset` "" and `new_inventory_item` UUID.Zero — 2511–2512 write the
/// ids only on the success path — `state` "failed", the error map with the
/// message and the item id as its `identifier` (2528–2531), the three
/// request masks the constructor stored (2457–2459) and the early return
/// left unchanged (2505–2507), and `inventory_item_flags` 0. The
/// pre-existing `upload_failed` callers keep the reduced shape until their
/// alignment row (D191).
fn upload_failed_funds(pending: &PendingUpload, message: &str) -> CapAnswer {
    let mut error = Llsd::new_map();
    error.insert("message", message);
    error.insert("identifier", pending.item_id);
    let mut map = Llsd::new_map();
    map.insert("new_asset", "");
    map.insert("new_inventory_item", Uuid::nil());
    map.insert("state", "failed");
    map.insert("error", error);
    map.insert("new_next_owner_mask", pending.next_owner as i32);
    map.insert("new_group_mask", pending.group_mask as i32);
    map.insert("new_everyone_mask", pending.everyone_mask as i32);
    map.insert("inventory_item_flags", 0);
    llsd_ok(map)
}

fn zero_collection(owner: Uuid, version: i32) -> Llsd {
    folder_llsd(
        Uuid::nil(),
        owner,
        owner,
        version,
        0,
        Llsd::new_array(),
        Llsd::new_array(),
    )
}

fn library_collection(
    library: &Library,
    folder: &crate::library::LibraryFolder,
    agent_id: Uuid,
) -> Llsd {
    let categories = library
        .child_folders(folder.id)
        .into_iter()
        .map(|child| {
            category_llsd(
                child.id,
                child.parent_id,
                &child.name,
                child.type_code,
                child.version,
            )
        })
        .collect::<Vec<_>>();
    let items = library
        .child_items(folder.id)
        .into_iter()
        .map(|item| item_llsd(&library_as_item(item), u32::MAX))
        .collect::<Vec<_>>();
    let descendents = i32::try_from(categories.len() + items.len()).unwrap_or(i32::MAX);
    folder_llsd(
        folder.id,
        agent_id,
        library.owner(),
        folder.version,
        descendents,
        array(categories),
        array(items),
    )
}

fn user_collection(contents: Collection, descendents: i32) -> Llsd {
    let categories = contents
        .folders
        .iter()
        .map(|folder| {
            category_llsd(
                folder.id,
                folder.parent_id,
                &folder.name,
                folder.type_code,
                folder.version,
            )
        })
        .collect::<Vec<_>>();
    let items = contents
        .items
        .iter()
        .map(|item| item_llsd(item, u32::MAX))
        .collect::<Vec<_>>();
    folder_llsd(
        contents.folder_id,
        contents.owner_id,
        contents.owner_id,
        contents.version,
        descendents,
        array(categories),
        array(items),
    )
}

fn library_as_item(item: &LibraryItem) -> InvItem {
    InvItem {
        id: item.id,
        asset_id: item.asset_id,
        folder: item.folder,
        name: item.name.clone(),
        description: item.description.clone(),
        asset_type: item.asset_type,
        inv_type: item.inv_type,
        current_permissions: item.current_permissions,
        next_permissions: item.next_permissions,
        everyone_permissions: item.everyone_permissions,
        base_permissions: item.base_permissions,
        group_permissions: item.group_permissions,
        flags: item.flags,
        creator_id: item.creator_id.clone(),
        creator_data: String::new(),
        owner: item.owner,
        group_id: item.group_id,
        group_owned: item.group_owned,
        sale_price: item.sale_price,
        sale_type: item.sale_type,
        creation_date: item.creation_date,
        experience_id: Uuid::nil(),
    }
}

fn folder_llsd(
    folder_id: Uuid,
    agent_id: Uuid,
    owner_id: Uuid,
    version: i32,
    descendents: i32,
    categories: Llsd,
    items: Llsd,
) -> Llsd {
    let mut map = Llsd::new_map();
    map.insert("folder_id", folder_id);
    map.insert("agent_id", agent_id);
    map.insert("owner_id", owner_id);
    map.insert("descendents", descendents);
    map.insert("version", version);
    map.insert("categories", categories);
    map.insert("items", items);
    map
}

fn category_llsd(id: Uuid, parent: Uuid, name: &str, type_code: i32, version: i32) -> Llsd {
    let mut map = Llsd::new_map();
    map.insert("category_id", id);
    map.insert("parent_id", parent);
    map.insert("name", name);
    map.insert("type_default", type_code);
    map.insert("version", version);
    map
}

fn item_llsd(item: &InvItem, flags_mask: u32) -> Llsd {
    let mut permissions = Llsd::new_map();
    permissions.insert("creator_id", creator_uuid(&item.creator_id));
    permissions.insert("owner_id", item.owner);
    permissions.insert("group_id", item.group_id);
    permissions.insert("base_mask", item.current_permissions as i32);
    permissions.insert("owner_mask", item.current_permissions as i32);
    permissions.insert("group_mask", item.group_permissions as i32);
    permissions.insert("everyone_mask", item.everyone_permissions as i32);
    permissions.insert("next_owner_mask", item.next_permissions as i32);
    permissions.insert("is_owner_group", item.group_owned);
    let mut sale = Llsd::new_map();
    sale.insert("sale_price", item.sale_price);
    sale.insert("sale_type", item.sale_type);
    let mut map = Llsd::new_map();
    map.insert("parent_id", item.folder);
    map.insert("asset_id", item.asset_id);
    map.insert("item_id", item.id);
    map.insert("permissions", permissions);
    map.insert("type", item.asset_type);
    map.insert("inv_type", item.inv_type);
    map.insert("flags", viewer_flags(item.flags, flags_mask));
    map.insert("sale_info", sale);
    map.insert("name", item.name.as_str());
    map.insert("desc", item.description.as_str());
    map.insert("created_at", item.creation_date);
    map
}

fn creator_uuid(text: &str) -> Uuid {
    Uuid::parse_str(text.trim()).unwrap_or(Uuid::nil())
}

fn viewer_flags(flags: u32, mask: u32) -> i32 {
    (flags & mask & !LSL_ON_LUAU) as i32
}

fn array(values: Vec<Llsd>) -> Llsd {
    let mut array = Llsd::new_array();
    for value in values {
        array.push(value);
    }
    array
}

fn empty_folders() -> Llsd {
    let mut map = Llsd::new_map();
    map.insert("folders", Llsd::new_array());
    map
}

fn llsd_ok(body: Llsd) -> CapAnswer {
    let bytes = to_xml(&body);
    if bytes.len() > MAX_LLSD {
        ferroan_diag::refuse(
            INVENTORY_FETCH_LLSD,
            Kind::Hard,
            MAX_LLSD as u64,
            bytes.len() as u64,
            "inventory",
        );
        return refused();
    }
    CapAnswer {
        handled: true,
        status: StatusCode::OK,
        content_type: LLSD_MIME.to_owned(),
        body: bytes,
        content_range: None,
    }
}

fn refused() -> CapAnswer {
    plain(StatusCode::BAD_REQUEST, Vec::new())
}

fn plain(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: TEXT.to_owned(),
        body,
        content_range: None,
    }
}

/// `TryParseHttpRange`, then the full-body and 206 rules in `GetAssetsHandler`.
pub(crate) fn slice_range<'a>(
    header: Option<&str>,
    data: &'a [u8],
) -> (StatusCode, &'a [u8], Option<String>) {
    let Some((mut start, mut end)) = parse_range(header) else {
        return (StatusCode::OK, data, None);
    };
    let len = data.len();
    let Ok(start_at) = usize::try_from(start) else {
        return (StatusCode::OK, data, None);
    };
    if start_at >= len {
        return (StatusCode::OK, data, None);
    }
    if end == -1 {
        end = len.saturating_sub(1) as i32;
    } else {
        end = end.clamp(0, len.saturating_sub(1) as i32);
    }
    start = start.clamp(0, end);
    let from = start as usize;
    let to = end as usize;
    (
        StatusCode::PARTIAL_CONTENT,
        &data[from..=to],
        Some(format!("bytes {from}-{to}/{len}")),
    )
}

fn parse_range(header: Option<&str>) -> Option<(i32, i32)> {
    let header = header?;
    if header.trim().is_empty() {
        return None;
    }
    let header = header.trim();
    let rest = header.strip_prefix("bytes=")?;
    let (raw_start, raw_end) = rest.split_once('-')?;
    if rest.split('-').nth(2).is_some() {
        return None;
    }
    let start = if raw_start.trim().is_empty() {
        0
    } else {
        raw_start.trim().parse::<i32>().ok()?
    };
    if start < 0 {
        return None;
    }
    let raw_end = raw_end.trim();
    if raw_end.is_empty() {
        return Some((start, -1));
    }
    let end = raw_end.parse::<i32>().ok()?;
    if end > 0 { Some((start, end)) } else { None }
}

/// Serialises the two tests that share the process-global
/// `region.agent-uploads` counter: `tests::one_agent_cannot_fill_every_upload_path`
/// asserts its own refusal is that counter's exact delta, while `caps_fuzz`'s
/// corpus offers, fresh offers and refused pairs raise the same counter by
/// design (a full agent is covered refusal coverage). Cargo runs one binary's
/// tests on parallel threads, and a process-global counter is only sound for
/// a delta assertion while no concurrent test raises the same id — without
/// this lock a fuzz refusal landing in the delta window fails the assertion
/// (seen once in this branch's `cargo xtask check`: left 6, right 5).
#[cfg(test)]
static AGENT_UPLOAD_PROOF: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The wire assertions in this module spell a reply's content type as a literal
/// rather than naming `HTML_DEFAULT`, so the value compared against comes from
/// the pin's `HttpResponse.DefaultContentType` (10, read at 262) and not from the
/// constant the code under test sends. A constant compared against itself
/// witnesses nothing, and the recording cannot fill the gap: it reads the
/// handler's own header, which is null in every case it carries. The hazard is
/// not hypothetical — `text/html; charset=UTF-8` with one space is a different
/// arm's value, kept on purpose by the profiles JSON-RPC reply
/// ([D-Q34f](../../../docs/decisions/D-Q34f-the-profiles-reply-keeps-the-recorded-content-type.md))
/// and asserted there, and a constant that took the space would pass every
/// assertion in this file.
#[cfg(test)]
mod tests {
    use super::*;

    /// The fmt lines a captured run writes, under a lock. The registering thread's
    /// default decides what the shared callsites register, so the subscriber is set
    /// before the body runs; `ferroan_testkit::log_capture` registers the
    /// always-interested dispatchers that keep a line from being lost to another
    /// test's thread (Q817).
    #[derive(Clone)]
    struct CapturedLines(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    /// `RegionAssetConnector.Get` reads the region cache first, so a bake
    /// `BakedTextureUploader.process` cached is served without the asset
    /// service. An id the cache lacks still goes to the service.
    #[tokio::test]
    async fn a_local_bake_is_served_ahead_of_the_asset_service() {
        let caps = FetchCaps {
            inventory: None,
            assets: AssetClient::new("http://127.0.0.1:9", reqwest::Client::new()),
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: "http://127.0.0.1:9".into(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        };
        let bakes = Arc::new(crate::viewer_bakes::BakeUploads::new());
        let id = Uuid::from_u128(0xba4e);
        bakes.remember(crate::viewer_bakes::LocalAsset {
            id,
            name: "Baked Texture".to_owned(),
            type_code: 0,
            creator: Uuid::from_u128(1).to_string(),
            temporary: true,
            local: true,
            flags: 0,
            data: b"bake-body".to_vec(),
        });
        caps.bind_local_assets(bakes);
        let ask = |query: String, range: Option<&str>| CapExchange {
            name: "GetTexture".to_owned(),
            path: "/texture".to_owned(),
            method: "GET".to_owned(),
            query,
            range: range.map(str::to_owned),
            body: Vec::new(),
            agent_id: Uuid::from_u128(1),
            peer: None,
        };
        let whole = caps.asset(&ask(format!("texture_id={id}"), None)).await;
        assert_eq!(whole.status, StatusCode::OK);
        assert_eq!(whole.body, b"bake-body");
        assert_eq!(whole.content_type, "image/x-j2c");
        let part = caps
            .asset(&ask(format!("texture_id={id}"), Some("bytes=0-3")))
            .await;
        assert_eq!(part.status, StatusCode::PARTIAL_CONTENT);
        assert_eq!(part.body, b"bake");
        let material = caps.asset(&ask(format!("material_id={id}"), None)).await;
        assert_eq!(material.status, StatusCode::NOT_FOUND);
        let other = caps
            .asset(&ask(format!("texture_id={}", Uuid::from_u128(7)), None))
            .await;
        assert_eq!(other.status, StatusCode::NOT_FOUND);
    }

    /// With no remote asset URI the local bakes still answer. Only a miss
    /// needs the asset service, and with none it is 503.
    #[tokio::test]
    async fn a_local_bake_needs_no_asset_service() {
        let caps = FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: "http://127.0.0.1:9".into(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        };
        let bakes = Arc::new(crate::viewer_bakes::BakeUploads::new());
        let id = Uuid::from_u128(0xba4e);
        bakes.remember(crate::viewer_bakes::LocalAsset {
            id,
            name: "Baked Texture".to_owned(),
            type_code: 0,
            creator: Uuid::from_u128(1).to_string(),
            temporary: true,
            local: true,
            flags: 0,
            data: b"bake-body".to_vec(),
        });
        caps.bind_local_assets(bakes);
        let ask = |query: String| CapExchange {
            name: "GetTexture".to_owned(),
            path: "/texture".to_owned(),
            method: "GET".to_owned(),
            query,
            range: None,
            body: Vec::new(),
            agent_id: Uuid::from_u128(1),
            peer: None,
        };
        let hit = caps.asset(&ask(format!("texture_id={id}"))).await;
        assert_eq!(hit.status, StatusCode::OK);
        assert_eq!(hit.body, b"bake-body");
        assert_eq!(hit.content_type, "image/x-j2c");
        let miss = caps
            .asset(&ask(format!("texture_id={}", Uuid::from_u128(7))))
            .await;
        assert_eq!(miss.status, StatusCode::SERVICE_UNAVAILABLE);
    }

    /// The dynamic-texture store answers after the local bakes and before
    /// the asset service (Q604): the pin's cache answers before the service
    /// (`iac.Cache`, DynamicTextureModule.cs 534), so a rendered dynamic
    /// texture leaves the cap without an asset client, and an id the store
    /// lacks falls through as before.
    #[tokio::test]
    async fn a_dynamic_asset_is_served_from_the_store_ahead_of_the_service() {
        let caps = FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: "http://127.0.0.1:9".into(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        };
        // One id in both stores, one in the dynamic store alone: the first
        // answers the bake, which keeps its place ahead of the store, and
        // the second answers the store, which keeps its place ahead of the
        // service.
        let shared = Uuid::from_u128(0x6040);
        let alone = Uuid::from_u128(0x6041);
        let bakes = Arc::new(crate::viewer_bakes::BakeUploads::new());
        bakes.remember(crate::viewer_bakes::LocalAsset {
            id: shared,
            name: "Baked Texture".to_owned(),
            type_code: 0,
            creator: Uuid::from_u128(1).to_string(),
            temporary: true,
            local: true,
            flags: 0,
            data: b"bake-body".to_vec(),
        });
        caps.bind_local_assets(bakes);
        let assets = Arc::new(ferroan_scene::dynamic_texture::DynamicTextureAssets::new());
        for (id, body) in [
            (shared, &b"dynamic-body"[..]),
            (alone, &b"dynamic-alone"[..]),
        ] {
            assets.cache(Asset {
                id,
                name: "DynamicImage1".to_owned(),
                description: "URL image : Local image".to_owned(),
                type_code: 0,
                local: true,
                temporary: true,
                creator_id: Uuid::from_u128(1).to_string(),
                flags: 0,
                data: body.to_vec(),
                upload_attempts: 0,
            });
        }
        caps.bind_dynamic_assets(Arc::clone(&assets));
        let ask = |id: Uuid| CapExchange {
            name: "GetTexture".to_owned(),
            path: "/texture".to_owned(),
            method: "GET".to_owned(),
            query: format!("texture_id={id}"),
            range: None,
            body: Vec::new(),
            agent_id: Uuid::from_u128(1),
            peer: None,
        };
        let both = caps.asset(&ask(shared)).await;
        assert_eq!(both.status, StatusCode::OK);
        assert_eq!(both.body, b"bake-body", "the bake still answers first");
        let hit = caps.asset(&ask(alone)).await;
        assert_eq!(hit.status, StatusCode::OK);
        assert_eq!(hit.body, b"dynamic-alone");
        assert_eq!(hit.content_type, "image/x-j2c");
        let miss = caps.asset(&ask(Uuid::from_u128(7))).await;
        assert_eq!(
            miss.status,
            StatusCode::SERVICE_UNAVAILABLE,
            "a miss in the store still needs the service"
        );
    }

    #[test]
    fn ranges_follow_the_asset_handler() {
        let data = b"abcdefghijklmnopqrstuvwxyz";
        assert_eq!(slice_range(None, data).0, StatusCode::OK);
        assert_eq!(slice_range(Some("bytes=0-0"), data).0, StatusCode::OK);
        assert_eq!(slice_range(Some("bytes=0-0"), data).1.len(), data.len());
        let (status, body, range) = slice_range(Some("bytes=1-3"), data);
        assert_eq!(status, StatusCode::PARTIAL_CONTENT);
        assert_eq!(body, b"bcd");
        assert_eq!(range.as_deref(), Some("bytes 1-3/26"));
        let (status, body, range) = slice_range(Some("bytes=24-"), data);
        assert_eq!(status, StatusCode::PARTIAL_CONTENT);
        assert_eq!(body, b"yz");
        assert_eq!(range.as_deref(), Some("bytes 24-25/26"));
        let (status, body, range) = slice_range(Some("bytes=40-50"), data);
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body.len(), data.len());
        assert!(range.is_none());
    }

    #[test]
    fn texture_upload_permissions_keep_the_viewers_next_owner_mask() {
        let (base, group, everyone, next) = upload_permissions(0x0008_e000, 0, 0);
        assert_eq!(base, 0x9e000);
        assert_eq!(group, 0);
        assert_eq!(everyone, 0);
        assert_eq!(next, 0x8e000);
    }

    #[tokio::test]
    async fn a_library_folder_fetch_uses_the_root_version_and_owner() {
        let dir = ferroan_testkit::TempDir::new("ferroan-fetch");
        std::fs::write(
            dir.path().join("Libraries.xml"),
            r#"<Nini>
              <Section Name="root"><Key Name="RootVersion" Value="429"/></Section>
              <Section Name="textures">
                <Key Name="foldersFile" Value="folders.xml"/>
                <Key Name="itemsFile" Value="items.xml"/>
              </Section>
            </Nini>"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("folders.xml"),
            r#"<Nini><Section Name="Texture Library">
              <Key Name="folderID" Value="00000112-000f-0000-0000-000100bba001"/>
              <Key Name="parentFolderID" Value="00000112-000f-0000-0000-000100bba000"/>
              <Key Name="name" Value="Texture Library"/>
              <Key Name="type" Value="0"/>
            </Section></Nini>"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("items.xml"),
            r#"<Nini><Section Name="item">
              <Key Name="inventoryID" Value="00000000-0000-2222-4444-100000001000"/>
              <Key Name="assetID" Value="00000000-0000-2222-3333-100000001000"/>
              <Key Name="folderID" Value="00000112-000f-0000-0000-000100bba001"/>
              <Key Name="name" Value="4-tile2"/>
              <Key Name="description" Value="4-tile2 texture"/>
              <Key Name="assetType" Value="0"/>
              <Key Name="inventoryType" Value="0"/>
            </Section></Nini>"#,
        )
        .unwrap();
        let library = Library::open(&dir.path().join("Libraries.xml"), "OpenSim Library").unwrap();
        let caps = FetchCaps {
            inventory: None,
            assets: None,
            library,
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: "http://127.0.0.1:9".into(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        };
        let root = Uuid::parse_str("00000112-000f-0000-0000-000100bba000").unwrap();
        let owner = Uuid::parse_str("11111111-1111-0000-0000-000100bba000").unwrap();
        let agent = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
        let mut one = Llsd::new_map();
        one.insert("folder_id", root);
        one.insert("owner_id", owner);
        one.insert("fetch_folders", true);
        one.insert("fetch_items", true);
        let mut folders = Llsd::new_array();
        folders.push(one);
        let mut request = Llsd::new_map();
        request.insert("folders", folders);
        let answer = caps
            .descendents(
                &CapExchange {
                    name: "FetchLibDescendents2".into(),
                    path: "/x".into(),
                    method: "POST".into(),
                    query: String::new(),
                    range: None,
                    body: to_xml(&request),
                    agent_id: agent,
                    peer: None,
                },
                true,
            )
            .await;
        let parsed = from_xml(&answer.body).unwrap();
        let folder = parsed.get("folders").at(0);
        assert_eq!(folder.get("version").as_i32(), 429);
        assert_eq!(folder.get("agent_id").as_uuid(), agent);
        assert_eq!(folder.get("owner_id").as_uuid(), owner);
        assert_eq!(folder.get("categories").as_array().len(), 1);
        assert_eq!(
            folder.get("categories").at(0).get("name").as_str(),
            "Texture Library"
        );
    }

    fn agent_upload_refuses() -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| {
                let rest = line.strip_prefix(
                    "ferroan_limit_hits_total{limit=\"region.agent-uploads\",action=\"refuse\"} ",
                )?;
                rest.trim().parse().ok()
            })
            .unwrap_or(0)
    }

    fn offer_body(name: &str) -> Vec<u8> {
        offer_fields(name, "synthetic")
    }

    fn offer_fields(name: &str, description: &str) -> Vec<u8> {
        let mut map = Llsd::new_map();
        map.insert("asset_type", "texture");
        map.insert("inventory_type", "texture");
        map.insert("name", name);
        map.insert("description", description);
        map.insert("folder_id", Uuid::nil());
        map.insert("next_owner_mask", 0);
        map.insert("group_mask", 0);
        map.insert("everyone_mask", 0);
        to_xml(&map)
    }

    /// `offer_fields` with explicit request masks: the completion's funds
    /// refusal echoes the request's raw masks (`BunchOfCaps.cs` 2457–2459,
    /// 2505–2507), and zero masks cannot tell that echo from the class
    /// defaults or from the processed permissions the success path answers.
    fn offer_body_with_masks(name: &str, next_owner: i32, group: i32, everyone: i32) -> Vec<u8> {
        let mut map = Llsd::new_map();
        map.insert("asset_type", "texture");
        map.insert("inventory_type", "texture");
        map.insert("name", name);
        map.insert("description", "synthetic");
        map.insert("folder_id", Uuid::nil());
        map.insert("next_owner_mask", next_owner);
        map.insert("group_mask", group);
        map.insert("everyone_mask", everyone);
        to_xml(&map)
    }

    /// The completion's funds refusal: the eight fields
    /// `LLSDAssetUploadComplete` declares, every one of them — `SerializeOSDType`
    /// writes every non-null public field. The ids are the class defaults
    /// (2511–2512 write them only on the success path), the error carries
    /// the message and the item id as its identifier (2528–2531), the three
    /// masks are the raw request values, and `inventory_item_flags` is 0.
    fn assert_funds_failed(map: &Llsd, item_id: Uuid, next_owner: i32, group: i32, everyone: i32) {
        for key in [
            "new_asset",
            "new_inventory_item",
            "state",
            "error",
            "new_next_owner_mask",
            "new_group_mask",
            "new_everyone_mask",
            "inventory_item_flags",
        ] {
            assert!(map.has(key), "the refusal is missing {key}");
        }
        assert_eq!(map.len(), 8);
        assert_eq!(map.get("new_asset").as_str(), "");
        assert_eq!(map.get("new_inventory_item").as_uuid(), Uuid::nil());
        assert_eq!(map.get("state").as_str(), "failed");
        assert_eq!(
            map.get("error").get("message").as_str(),
            "Insufficient funds."
        );
        assert_eq!(map.get("error").get("identifier").as_uuid(), item_id);
        assert_eq!(map.get("error").len(), 2);
        assert_eq!(map.get("new_next_owner_mask").as_i32(), next_owner);
        assert_eq!(map.get("new_group_mask").as_i32(), group);
        assert_eq!(map.get("new_everyone_mask").as_i32(), everyone);
        assert_eq!(map.get("inventory_item_flags").as_i32(), 0);
    }

    fn offer_harness(agent: Uuid, seed: &str) -> Arc<FetchCaps> {
        offer_harness_with(agent, seed, None)
    }

    /// `offer_harness` over a money module: `None` is the pin's null module
    /// (no module registered), `Some` the registered one (Q708).
    fn offer_harness_with(
        agent: Uuid,
        seed: &str,
        money: Option<Arc<dyn UploadMoney>>,
    ) -> Arc<FetchCaps> {
        let caps = Arc::new(FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money,
            public_base: "http://127.0.0.1:9".into(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let registry = ferroan_client::CapsRegistry::new("http://127.0.0.1:9/").unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        registry.register_agent(seed, agent).unwrap();
        caps
    }

    /// A money module the test drives: the charge and the covered answer it
    /// gives, and every call the upload cap makes through it, recorded with
    /// its arguments (Q708) — `price` for the charge read, `covered <agent>
    /// <amount>` for each covered check and `charge <agent> <amount> <text>`
    /// for the applied charge.
    struct UploadDouble {
        charge: i32,
        covered: Arc<std::sync::atomic::AtomicBool>,
        calls: Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl UploadMoney for UploadDouble {
        fn upload_charge(&self) -> i32 {
            self.calls.lock().unwrap().push("price".to_owned());
            self.charge
        }

        fn upload_covered(&self, agent: Uuid, amount: i32) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("covered {agent} {amount}"));
            self.covered.load(std::sync::atomic::Ordering::Relaxed)
        }

        fn apply_upload_charge(&self, agent: Uuid, amount: i32, text: &str) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("charge {agent} {amount} {text}"));
        }
    }

    /// `FetchInventory2` is a `SimpleOSDMapHandler("POST")` that stays
    /// registered, so another method is its own 404, whatever the type. `/`
    /// is dispatched before any handler and answers an empty body 404. A
    /// used uploader has no handler left: octet-stream is 200 there.
    #[tokio::test]
    async fn a_registered_cap_and_the_root_keep_their_404_on_the_listener() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let caps = Arc::new(FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let mut grants = ferroan_client::CapGrantSet::default();
        grants.grant("FetchInventory2", ferroan_client::CapTarget::Local);
        let registry = ferroan_client::CapsRegistry::with_grants(
            &format!("{base}/"),
            grants,
            Some(caps.service()),
        )
        .unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let seed = "/CAPS/000000000000000000000000000000410000/";
        registry
            .register_agent(seed, Uuid::from_u128(0x41))
            .unwrap();
        let app = registry.router();
        let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let http = reqwest::Client::new();
        let (status, bytes) = post_bytes_type(
            &http,
            &format!("{base}{seed}"),
            "application/llsd+xml",
            &to_xml(&{
                let mut names = Llsd::new_array();
                names.push("FetchInventory2");
                names
            }),
        )
        .await;
        assert_eq!(status, 200);
        let fetch = from_xml(&bytes)
            .unwrap()
            .get("FetchInventory2")
            .as_str()
            .to_owned();
        assert!(fetch.starts_with(&base), "{fetch}");
        for content_type in [
            "application/octet-stream",
            "text/xml",
            "application/llsd+xml",
        ] {
            let response = http
                .get(&fetch)
                .header("content-type", content_type)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), 404, "{content_type}");
            assert_eq!(
                response.headers().get("content-type").unwrap(),
                "text/html;charset=UTF-8",
                "{content_type}"
            );
            assert!(response.bytes().await.unwrap().is_empty(), "{content_type}");
        }
        for content_type in [
            "application/octet-stream",
            "text/xml",
            "application/llsd+xml",
        ] {
            assert_eq!(
                post_bytes_type(&http, &format!("{base}/"), content_type, b"").await,
                (404, Vec::new()),
                "{content_type}"
            );
        }
        let used = format!("{base}/{}", Uuid::new_v4());
        assert_eq!(post_bytes(&http, &used, b"").await, (200, Vec::new()));
        serving.abort();
    }

    fn mesh_fee_body(name: &str) -> Vec<u8> {
        let mut map = Llsd::new_map();
        map.insert("asset_type", "mesh");
        map.insert("inventory_type", "object");
        map.insert("name", name);
        map.insert("description", "synthetic model");
        map.insert("folder_id", Uuid::nil());
        map.insert("next_owner_mask", 0);
        map.insert("group_mask", 0);
        map.insert("everyone_mask", 0);
        to_xml(&map)
    }

    /// A worn-mesh fee carries `asset_resources`. The stand-in is long enough
    /// that the XML is past 64 KiB, which is what the fee request looks like.
    fn mesh_fee_over_64_kib() -> Vec<u8> {
        let mut resources = Llsd::new_map();
        resources.insert("mesh_list", "m".repeat(70 * 1024));
        let mut map = Llsd::new_map();
        map.insert("asset_type", "mesh");
        map.insert("inventory_type", "object");
        map.insert("name", "worn");
        map.insert("description", "synthetic model");
        map.insert("folder_id", Uuid::nil());
        map.insert("next_owner_mask", 0);
        map.insert("group_mask", 0);
        map.insert("everyone_mask", 0);
        map.insert("asset_resources", resources);
        let body = to_xml(&map);
        assert!(body.len() > 64 * 1024, "mesh fee is {} bytes", body.len());
        body
    }

    fn exchange(agent: Uuid, name: &str, path: &str, body: Vec<u8>) -> CapExchange {
        CapExchange {
            name: name.to_owned(),
            path: path.to_owned(),
            method: "POST".to_owned(),
            query: String::new(),
            range: None,
            body,
            agent_id: agent,
            peer: None,
        }
    }

    /// The offer prices the upload from the module's `UploadCharge`
    /// (`BunchOfCaps.cs` 510–514, 543, 634), and only for the asset types
    /// the pin's money block runs over (479–483): a mesh keeps the stub's
    /// zero price, and an unpriced type never consults the module. The null
    /// module and the shipped module both price 0.
    #[test]
    fn an_offer_prices_the_upload_from_the_money_module() {
        let agent = Uuid::from_u128(0x708);
        let calls = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let covered = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let money: Arc<dyn UploadMoney> = Arc::new(UploadDouble {
            charge: 7,
            covered: Arc::clone(&covered),
            calls: Arc::clone(&calls),
        });
        let caps = offer_harness_with(agent, "/CAPS/00000007080000/", Some(money));
        let priced = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("priced"),
        ));
        let map = from_xml(&priced.body).unwrap();
        assert_eq!(map.get("state").as_str(), "upload");
        assert_eq!(map.get("upload_price").as_i32(), 7);

        // 479–483: the money block runs for these asset types only. An
        // empty `asset_type` served through an `inventory_type` leaves the
        // pin's cost at 0.
        let mut unpriced_request = Llsd::new_map();
        unpriced_request.insert("asset_type", "");
        unpriced_request.insert("inventory_type", "texture");
        unpriced_request.insert("name", "unpriced");
        let unpriced = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            to_xml(&unpriced_request),
        ));
        assert_eq!(
            from_xml(&unpriced.body)
                .unwrap()
                .get("upload_price")
                .as_i32(),
            0
        );

        // The mesh keeps the stub's zero price and zero breakdown: the pin
        // prices a mesh through `MeshModelCost` (519–541), which this stub
        // does not compute.
        let mesh = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            mesh_fee_body("model"),
        ));
        let mesh_map = from_xml(&mesh.body).unwrap();
        assert_eq!(mesh_map.get("upload_price").as_i32(), 0);
        assert!(mesh_map.get("data").as_map().is_some());

        // The null module prices 0: `baseCost` stays 0 with no module
        // (512–514), as the shipped module's `UploadCharge` does.
        let none = offer_harness_with(agent, "/CAPS/00000070800000/", None);
        let null_module = none.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("null-module"),
        ));
        assert_eq!(
            from_xml(&null_module.body)
                .unwrap()
                .get("upload_price")
                .as_i32(),
            0
        );
        let shipped = offer_harness_with(
            agent,
            "/CAPS/00000708000000/",
            Some(Arc::new(MoneyModule::default())),
        );
        let shipped_offer = shipped.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("shipped"),
        ));
        assert_eq!(
            from_xml(&shipped_offer.body)
                .unwrap()
                .get("upload_price")
                .as_i32(),
            0
        );
        // Only the priced offer touches the module at all, and the covered
        // check carries the requesting agent with the priced cost (570
        // `client.AgentId`, `(int)cost`); the unpriced, mesh and null-module
        // offers add no entry, and no charge is applied.
        assert_eq!(
            *calls.lock().unwrap(),
            vec!["price".to_owned(), format!("covered {agent} 7"),],
            "the offer records the charge read and the covered check, and no charge call"
        );
    }

    /// 546–585: a priced upload the module does not cover is refused at the
    /// offer in the pin's own spelling (573), and the refusal leaves no slot
    /// behind — the slot list is empty right after it, asserted directly;
    /// the same offer passes once the module covers it. An unpriced upload
    /// and a zero-charge upload never reach the check.
    #[test]
    fn an_uncovered_upload_is_refused_at_the_offer() {
        let agent = Uuid::from_u128(0x709);
        let calls = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let covered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let double = Arc::new(UploadDouble {
            charge: 7,
            covered: Arc::clone(&covered),
            calls: Arc::clone(&calls),
        });
        let caps = offer_harness_with(agent, "/CAPS/00000007090000/", Some(double));
        let refused = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("poor"),
        ));
        let map = from_xml(&refused.body).unwrap();
        // 573–579 answer the refusal with a fresh `LLSDAssetUploadResponse`:
        // `uploader` "", `state` "error" and the error map with the spelling
        // and UUID.Zero — and `upload_price` keeps the class default 0, 634
        // having written the price only to the passing response. `data` stays
        // null, which `SerializeOSDType` leaves out, so the refusal carries
        // exactly these four fields.
        assert_eq!(map.get("state").as_str(), "error");
        assert_eq!(map.get("uploader").as_str(), "");
        assert_eq!(map.get("upload_price").as_i32(), 0);
        assert_eq!(
            map.get("error").get("message").as_str(),
            "Insuficient funds"
        );
        assert_eq!(map.get("error").get("identifier").as_uuid(), Uuid::nil());
        for key in ["uploader", "state", "upload_price", "error"] {
            assert!(map.has(key), "the refusal is missing {key}");
        }
        assert!(!map.has("data"));
        assert_eq!(map.len(), 4);
        assert_eq!(map.get("error").len(), 2);

        // The refusal leaves no slot behind, asserted directly: the pin's
        // covered check runs before the uploader path exists (605) and the
        // refusal returns before the slot push the same way. The offers
        // below cannot carry the claim — the busy gate tolerates existing
        // non-storing slots and the agent limit is 8 — so the list is
        // checked here, the way the completion test checks the passed
        // offer's single slot.
        {
            let slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            assert!(slots.is_empty(), "the refused offer left a slot behind");
        }
        // The same offer passes once the module covers it.
        covered.store(true, std::sync::atomic::Ordering::Relaxed);
        let passed = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("poor-again"),
        ));
        assert_eq!(
            from_xml(&passed.body).unwrap().get("state").as_str(),
            "upload"
        );

        // An unpriced upload never reaches the check: covered false, the
        // empty `asset_type` still offers.
        covered.store(false, std::sync::atomic::Ordering::Relaxed);
        let mut unpriced_request = Llsd::new_map();
        unpriced_request.insert("asset_type", "");
        unpriced_request.insert("inventory_type", "texture");
        unpriced_request.insert("name", "unpriced");
        let unpriced = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            to_xml(&unpriced_request),
        ));
        assert_eq!(
            from_xml(&unpriced.body).unwrap().get("state").as_str(),
            "upload"
        );

        // Each priced offer — refused or passed — read the charge and ran
        // the covered check with the requesting agent and the priced cost
        // (570 `client.AgentId`, `(int)cost`); the unpriced offer added
        // nothing.
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                "price".to_owned(),
                format!("covered {agent} 7"),
                "price".to_owned(),
                format!("covered {agent} 7"),
            ],
            "the refused and passed offers both check the agent against the priced cost"
        );

        // A zero charge never reaches the check either: 546 gates on
        // `cost > 0`. Its own recording proves the price was read and the
        // covered check never ran.
        let free_agent = Uuid::from_u128(0x710);
        let free_calls = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let free = UploadDouble {
            charge: 0,
            covered: Arc::clone(&covered),
            calls: Arc::clone(&free_calls),
        };
        let free_caps =
            offer_harness_with(free_agent, "/CAPS/00000007100000/", Some(Arc::new(free)));
        let offered = free_caps.upload_offer(&exchange(
            free_agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("free"),
        ));
        let map = from_xml(&offered.body).unwrap();
        assert_eq!(map.get("state").as_str(), "upload");
        assert_eq!(map.get("upload_price").as_i32(), 0);
        assert_eq!(
            *free_calls.lock().unwrap(),
            vec!["price".to_owned()],
            "the zero-charge offer reads the price but never reaches the covered check"
        );
    }

    /// 688–697: the completion rechecks the module's covered answer on the
    /// cost the offer carried, before anything stores, in the pin's own
    /// spelling (694) and field set (2505–2535). The recheck runs for every
    /// type: a mesh POST whose module does not cover is a funds refusal, not
    /// the stub's refusal.
    #[tokio::test]
    async fn the_completion_rechecks_covered_before_storing() {
        let agent = Uuid::from_u128(0x70b);
        let calls = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let covered = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let double = Arc::new(UploadDouble {
            charge: 7,
            covered: Arc::clone(&covered),
            calls: Arc::clone(&calls),
        });
        // No asset or inventory client: a refusal before the store answers
        // with the funds message, and a store attempt would answer with
        // "asset store failed" instead.
        let caps = offer_harness_with(agent, "/CAPS/000000070b0000/", Some(double));
        // The request masks are values outside the permission bits: the
        // refusal must echo the raw request masks (2457–2459, 2505–2507),
        // which tells it apart from the class defaults 0 and from the
        // processed permissions the success path answers.
        let offer = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body_with_masks("priced", 0x0101, 0x0202, 0x0404),
        ));
        assert_eq!(
            from_xml(&offer.body).unwrap().get("upload_price").as_i32(),
            7
        );
        let (path, item_id) = {
            let slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(slots.len(), 1);
            (slots[0].path.clone(), slots[0].item_id)
        };
        covered.store(false, std::sync::atomic::Ordering::Relaxed);
        let refused = caps
            .upload_complete(&exchange(agent, "", &path, b"priced".to_vec()))
            .await;
        let map = from_xml(&refused.body).unwrap();
        assert_funds_failed(&map, item_id, 0x0101, 0x0202, 0x0404);
        // The offer recorded the exchange agent with the priced cost (570
        // `client.AgentId`, `(int)cost`), and the completion the pending
        // agent with the same carried cost (692 `m_HostCapsObj.AgentID`,
        // `(int)cost`); the refusal charged nothing — no applied-charge
        // entry.
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                "price".to_owned(),
                format!("covered {agent} 7"),
                format!("covered {agent} 7"),
            ],
            "nothing charged"
        );

        // The refusal consumed the path: the pin's uploader removed its
        // handler before calling the upload handler (2483–2484), and the
        // slot is gone.
        let missed = caps
            .upload_complete(&exchange(agent, "", &path, b"again".to_vec()))
            .await;
        assert!(!missed.handled);

        // A mesh POST rechecks too, before the stub's refusal. The mesh
        // offer still succeeds while uncovered: the stub's mesh cost is 0,
        // and the offer's check runs only for `cost > 0` (546).
        let mesh_offer = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            mesh_fee_body("model"),
        ));
        let map = from_xml(&mesh_offer.body).unwrap();
        assert_eq!(map.get("state").as_str(), "upload");
        let (mesh_path, mesh_item_id) = {
            let slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            slots
                .iter()
                .find(|slot| slot.mesh)
                .map(|slot| (slot.path.clone(), slot.item_id))
                .expect("the mesh slot")
        };
        let mesh_refused = caps
            .upload_complete(&exchange(agent, "", &mesh_path, b"model".to_vec()))
            .await;
        let map = from_xml(&mesh_refused.body).unwrap();
        // The same eight-field refusal rides the carried-cost path. The
        // mesh request's masks are 0, so its echo is the indistinguishable
        // one — the texture refusal above is what proves the raw echo.
        assert_funds_failed(&map, mesh_item_id, 0, 0, 0);

        // The mesh recheck carried the pending upload's own cost — the
        // stub's 0, not the module's 7 — with the pending agent (692
        // `m_HostCapsObj.AgentID`, `(int)cost`): the completion rechecks
        // every type on the carried cost.
        let recorded = calls.lock().unwrap();
        assert_eq!(
            recorded.last().map(String::as_str),
            Some(format!("covered {agent} 0").as_str()),
            "the mesh completion rechecks the carried cost, not the module's charge"
        );
    }

    /// The whole path over the wire: the offer carries the module's price,
    /// the bytes store, and the charge is the call that follows the stored
    /// bytes and precedes the item add (`Scene.Inventory.cs` 591, then
    /// 593) — the order the pin's `AddUploadedInventoryItem` runs.
    #[tokio::test]
    async fn the_charge_is_the_call_that_follows_the_stored_bytes() {
        let log = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log_assets = Arc::clone(&log);
        let log_item = Arc::clone(&log);
        let assets = axum::Router::new()
            .route(
                "/assets/",
                axum::routing::post(move |body: axum::body::Bytes| {
                    let log_assets = Arc::clone(&log_assets);
                    async move {
                        let text = String::from_utf8_lossy(&body);
                        let id = text
                            .split("<ID>")
                            .nth(1)
                            .and_then(|rest| rest.split("</ID>").next())
                            .unwrap_or("")
                            .trim()
                            .to_owned();
                        log_assets.lock().unwrap().push("asset".to_owned());
                        (
                            StatusCode::OK,
                            crate::remote_asset::serializer_document(&id.to_string()),
                        )
                    }
                }),
            )
            .route("/xinventory", axum::routing::post(move || {
                let log_item = Arc::clone(&log_item);
                async move {
                    log_item.lock().unwrap().push("item".to_owned());
                    r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT></ServerResponse>"#
                }
            }));
        let asset_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let asset_base = format!("http://{}", asset_listener.local_addr().unwrap());
        let assets_task = tokio::spawn(async move {
            axum::serve(asset_listener, assets).await.unwrap();
        });
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let agent = Uuid::from_u128(0x70c);
        // The double records its calls into the same log the two
        // service endpoints write, so the assertion reads one order.
        let double = Arc::new(UploadDouble {
            charge: 7,
            covered: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            calls: Arc::clone(&log),
        });
        let caps = Arc::new(FetchCaps {
            inventory: crate::inventory::InventoryClient::new(&asset_base, http.clone()),
            assets: crate::remote_asset::AssetClient::new(&asset_base, http.clone()),
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: Some(Arc::clone(&double) as Arc<dyn UploadMoney>),
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let mut grants = ferroan_client::CapGrantSet::default();
        grants.grant("NewFileAgentInventory", ferroan_client::CapTarget::Local);
        let registry = ferroan_client::CapsRegistry::with_grants(
            &format!("{caps_base}/"),
            grants,
            Some(caps.service()),
        )
        .unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let seed = "/CAPS/000000070c0000/";
        registry.register_agent(seed, agent).unwrap();
        let app = registry.router();
        let caps_task = tokio::spawn(async move { axum::serve(caps_listener, app).await.unwrap() });

        let cap = seed_cap(&http, &caps_base, seed).await;
        let offer = post_llsd(&http, &cap, &offer_body("priced")).await;
        assert_eq!(offer.get("state").as_str(), "upload");
        assert_eq!(offer.get("upload_price").as_i32(), 7);
        let uploader = offer.get("uploader").as_str().to_owned();
        let (status, bytes) = post_bytes(&http, &uploader, b"priced-bytes").await;
        assert_eq!(status, 200);
        let complete = from_xml(&bytes).unwrap();
        assert_eq!(complete.get("state").as_str(), "complete");
        // The offer checked the exchange agent with the priced cost (570
        // `client.AgentId`, `(int)cost`), the completion the pending agent
        // with the same carried cost (692 `m_HostCapsObj.AgentID`), and the
        // charge follows the stored bytes and precedes the item add
        // (`Scene.Inventory.cs` 591, then 593).
        assert_eq!(
            *log.lock().unwrap(),
            vec![
                "price".to_owned(),
                format!("covered {agent} 7"),
                format!("covered {agent} 7"),
                "asset".to_owned(),
                format!("charge {agent} 7 Asset upload"),
                "item".to_owned(),
            ],
            "the offer and the completion each check the agent and the cost, and the charge follows the stored bytes and precedes the item add"
        );
        caps_task.abort();
        assets_task.abort();
    }

    /// `FetchCaps::new` holds the module `[Economy]` registered and none
    /// when the section names another module: `AddRegion`'s guard
    /// (`SampleMoneyModule.cs` 132), which `BunchOfCaps` reads per request
    /// (510, 688).
    #[test]
    fn the_caps_hold_the_registered_module_and_none_when_disabled() {
        let server = |economy: &str| {
            ferroan_config::Config::parse(&format!(
                "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n[GridService]\nGridServerURI=http://127.0.0.1:8003\n[PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n[GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n[Map]\nGenerateMaptiles=false\n{economy}"
            ))
            .unwrap()
        };
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\nLocation=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\nExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server(""), &regions).unwrap();
        assert!(config.money.enabled);
        assert!(FetchCaps::new(&config).money.is_some());
        let disabled =
            RegionConfig::from_configs(&server("[Economy]\nEconomyModule = None\n"), &regions)
                .unwrap();
        assert!(!disabled.money.enabled);
        assert!(FetchCaps::new(&disabled).money.is_none());
    }

    #[tokio::test]
    async fn two_agents_keep_their_own_uploads() {
        let stored = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let recorded = Arc::clone(&stored);
        let assets = axum::Router::new()
            .route(
                "/assets/",
                axum::routing::post(move |body: axum::body::Bytes| {
                    let recorded = Arc::clone(&recorded);
                    async move {
                        let text = String::from_utf8_lossy(&body);
                        let id = text
                            .split("<ID>")
                            .nth(1)
                            .and_then(|rest| rest.split("</ID>").next())
                            .unwrap_or("")
                            .trim()
                            .to_owned();
                        let creator = text
                            .split("<CreatorID>")
                            .nth(1)
                            .and_then(|rest| rest.split("</CreatorID>").next())
                            .unwrap_or("")
                            .trim()
                            .to_owned();
                        recorded.lock().unwrap().push(format!("{creator} {id}"));
                        (
                            StatusCode::OK,
                            crate::remote_asset::serializer_document(&id.to_string()),
                        )
                    }
                }),
            )
            .route(
                "/xinventory",
                axum::routing::post(|| async {
                    r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT></ServerResponse>"#
                }),
            );
        let asset_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let asset_base = format!("http://{}", asset_listener.local_addr().unwrap());
        let assets_task = tokio::spawn(async move {
            axum::serve(asset_listener, assets).await.unwrap();
        });
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let caps = Arc::new(FetchCaps {
            inventory: crate::inventory::InventoryClient::new(&asset_base, http.clone()),
            assets: crate::remote_asset::AssetClient::new(&asset_base, http.clone()),
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let mut grants = ferroan_client::CapGrantSet::default();
        grants.grant("NewFileAgentInventory", ferroan_client::CapTarget::Local);
        let registry = ferroan_client::CapsRegistry::with_grants(
            &format!("{caps_base}/"),
            grants,
            Some(caps.service()),
        )
        .unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        let first_seed = "/CAPS/0000000000000000000000000000000a0000/";
        let second_seed = "/CAPS/0000000000000000000000000000000b0000/";
        registry.register_agent(first_seed, first).unwrap();
        registry.register_agent(second_seed, second).unwrap();
        let app = registry.router();
        let caps_task = tokio::spawn(async move { axum::serve(caps_listener, app).await.unwrap() });

        let first_cap = seed_cap(&http, &caps_base, first_seed).await;
        let second_cap = seed_cap(&http, &caps_base, second_seed).await;
        let first_offer = post_llsd(&http, &first_cap, &offer_body("left")).await;
        let second_offer = post_llsd(&http, &second_cap, &offer_body("right")).await;
        assert_eq!(first_offer.get("state").as_str(), "upload");
        assert_eq!(second_offer.get("state").as_str(), "upload");
        let first_uploader = first_offer.get("uploader").as_str().to_owned();
        let second_uploader = second_offer.get("uploader").as_str().to_owned();
        assert_ne!(first_uploader, second_uploader);
        let stranger = format!("{caps_base}/{}", Uuid::new_v4());
        // No handler owns the path: `BaseHttpServer` answers an
        // `application/octet-stream` body 200 with no body.
        assert_eq!(post_bytes(&http, &stranger, b"no").await, (200, Vec::new()));

        let (left, right) = tokio::join!(
            post_bytes(&http, &first_uploader, b"left-bytes"),
            post_bytes(&http, &second_uploader, b"right-bytes"),
        );
        let left_body = from_xml(&left.1).unwrap();
        let right_body = from_xml(&right.1).unwrap();
        assert_eq!(left.0, 200);
        assert_eq!(right.0, 200);
        assert_eq!(left_body.get("state").as_str(), "complete");
        assert_eq!(right_body.get("state").as_str(), "complete");
        assert_ne!(
            left_body.get("new_asset").as_str(),
            right_body.get("new_asset").as_str()
        );
        assert_ne!(
            left_body.get("new_inventory_item").as_uuid(),
            right_body.get("new_inventory_item").as_uuid()
        );
        assert_eq!(
            post_bytes(&http, &first_uploader, b"again").await,
            (200, Vec::new())
        );
        assert_eq!(
            post_bytes(&http, &second_uploader, b"again").await,
            (200, Vec::new())
        );

        let replaced = post_llsd(&http, &first_cap, &offer_body("left-again")).await;
        assert_eq!(replaced.get("state").as_str(), "upload");
        let replaced_uploader = replaced.get("uploader").as_str().to_owned();
        assert_ne!(replaced_uploader, first_uploader);
        assert_eq!(
            post_bytes(&http, &first_uploader, b"stale").await,
            (200, Vec::new())
        );
        let again = post_bytes(&http, &replaced_uploader, b"fresh").await;
        assert_eq!(
            from_xml(&again.1).unwrap().get("state").as_str(),
            "complete"
        );
        let right_again = post_llsd(&http, &second_cap, &offer_body("right-again")).await;
        assert_eq!(right_again.get("state").as_str(), "upload");

        let seen = stored.lock().unwrap().clone();
        assert!(seen.iter().any(|line| line.starts_with(&first.to_string())));
        assert!(
            seen.iter()
                .any(|line| line.starts_with(&second.to_string()))
        );
        caps_task.abort();
        assets_task.abort();
    }

    #[tokio::test]
    async fn a_storing_agent_does_not_block_the_other_agents_offer() {
        let started = Arc::new(tokio::sync::Notify::new());
        let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
        let release_rx = Arc::new(tokio::sync::Mutex::new(Some(release_rx)));
        let started_gate = Arc::clone(&started);
        let assets = axum::Router::new()
            .route(
                "/assets/",
                axum::routing::post(move |body: axum::body::Bytes| {
                    let started_gate = Arc::clone(&started_gate);
                    let release_rx = Arc::clone(&release_rx);
                    async move {
                        let text = String::from_utf8_lossy(&body);
                        let id = text
                            .split("<ID>")
                            .nth(1)
                            .and_then(|rest| rest.split("</ID>").next())
                            .unwrap_or("")
                            .trim()
                            .to_owned();
                        let gate = release_rx.lock().await.take();
                        started_gate.notify_one();
                        if let Some(gate) = gate {
                            let _ = gate.await;
                        }
                        (
                            StatusCode::OK,
                            crate::remote_asset::serializer_document(&id.to_string()),
                        )
                    }
                }),
            )
            .route(
                "/xinventory",
                axum::routing::post(|| async {
                    r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT></ServerResponse>"#
                }),
            );
        let asset_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let asset_base = format!("http://{}", asset_listener.local_addr().unwrap());
        let assets_task = tokio::spawn(async move {
            axum::serve(asset_listener, assets).await.unwrap();
        });
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let caps = Arc::new(FetchCaps {
            inventory: crate::inventory::InventoryClient::new(&asset_base, http.clone()),
            assets: crate::remote_asset::AssetClient::new(&asset_base, http.clone()),
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let mut grants = ferroan_client::CapGrantSet::default();
        grants.grant("NewFileAgentInventory", ferroan_client::CapTarget::Local);
        let registry = ferroan_client::CapsRegistry::with_grants(
            &format!("{caps_base}/"),
            grants,
            Some(caps.service()),
        )
        .unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let first = Uuid::from_u128(3);
        let second = Uuid::from_u128(4);
        let first_seed = "/CAPS/0000000000000000000000000000000c0000/";
        let second_seed = "/CAPS/0000000000000000000000000000000d0000/";
        registry.register_agent(first_seed, first).unwrap();
        registry.register_agent(second_seed, second).unwrap();
        let app = registry.router();
        let caps_task = tokio::spawn(async move { axum::serve(caps_listener, app).await.unwrap() });
        let first_cap = seed_cap(&http, &caps_base, first_seed).await;
        let second_cap = seed_cap(&http, &caps_base, second_seed).await;
        let first_offer = post_llsd(&http, &first_cap, &offer_body("busy")).await;
        let uploader = first_offer.get("uploader").as_str().to_owned();
        let http_complete = http.clone();
        let completing =
            tokio::spawn(async move { post_bytes(&http_complete, &uploader, b"blocked").await });
        tokio::time::timeout(Duration::from_secs(5), started.notified())
            .await
            .unwrap();
        let busy = post_llsd(&http, &first_cap, &offer_body("busy-again")).await;
        assert_eq!(
            busy.get("error").get("message").as_str(),
            "Uploader busy processing previous request"
        );
        let other = post_llsd(&http, &second_cap, &offer_body("other")).await;
        assert_eq!(other.get("state").as_str(), "upload");
        release_tx.send(()).unwrap();
        let finished = tokio::time::timeout(Duration::from_secs(5), completing)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            from_xml(&finished.1).unwrap().get("state").as_str(),
            "complete"
        );
        let other_done = post_bytes(&http, other.get("uploader").as_str(), b"other-bytes").await;
        assert_eq!(
            from_xml(&other_done.1).unwrap().get("state").as_str(),
            "complete"
        );
        caps_task.abort();
        assets_task.abort();
    }

    #[tokio::test]
    async fn a_new_agent_past_the_upload_bound_is_refused() {
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let caps = Arc::new(FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let registry = ferroan_client::CapsRegistry::new(&format!("{caps_base}/")).unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        for n in 1..=MAX_PENDING_UPLOADS {
            let agent = Uuid::from_u128(n as u128);
            registry
                .register_agent(&format!("/CAPS/{n:08x}0000/"), agent)
                .unwrap();
            let answer = caps.upload_offer(&exchange(
                agent,
                "NewFileAgentInventory",
                "/seed",
                offer_body("n"),
            ));
            assert_eq!(
                from_xml(&answer.body).unwrap().get("state").as_str(),
                "upload"
            );
        }
        let extra = Uuid::from_u128(10_000);
        registry
            .register_agent("/CAPS/000027100000/", extra)
            .unwrap();
        let refused = caps.upload_offer(&exchange(
            extra,
            "NewFileAgentInventory",
            "/seed",
            offer_body("over"),
        ));
        let body = from_xml(&refused.body).unwrap();
        assert_eq!(body.get("state").as_str(), "error");
        assert_eq!(
            body.get("error").get("message").as_str(),
            "uploader limit reached"
        );
        assert!(ferroan_diag::metrics().contains("region.pending-uploads"));
        let again = caps.upload_offer(&exchange(
            Uuid::from_u128(1),
            "NewFileAgentInventory",
            "/seed",
            offer_body("second"),
        ));
        let again_body = from_xml(&again.body).unwrap();
        assert_eq!(again_body.get("state").as_str(), "error");
        assert_eq!(
            again_body.get("error").get("message").as_str(),
            "uploader limit reached"
        );
        let slots = caps
            .upload
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(slots.len(), MAX_PENDING_UPLOADS);
        assert!(slots.iter().any(|slot| slot.agent_id == Uuid::from_u128(1)));
        drop(slots);
        drop(caps_listener);
    }

    #[tokio::test]
    async fn an_expired_waiting_upload_is_dropped_when_the_next_offer_arrives() {
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let caps = Arc::new(FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let registry = ferroan_client::CapsRegistry::new(&format!("{caps_base}/")).unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let agent = Uuid::from_u128(7);
        registry
            .register_agent("/CAPS/000000070000/", agent)
            .unwrap();
        let first = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("waiting"),
        ));
        let first_body = from_xml(&first.body).unwrap();
        assert_eq!(first_body.get("state").as_str(), "upload");
        let first_path = {
            let mut slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(slots.len(), 1);
            slots[0].expires = Instant::now();
            slots[0].path.clone()
        };
        let second = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("after"),
        ));
        let second_body = from_xml(&second.body).unwrap();
        assert_eq!(second_body.get("state").as_str(), "upload");
        assert_ne!(
            second_body.get("uploader").as_str(),
            first_body.get("uploader").as_str()
        );
        {
            let slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(slots.len(), 1);
            assert_ne!(slots[0].path, first_path);
        }
        let missed = caps
            .upload_complete(&exchange(agent, "", &first_path, b"late".to_vec()))
            .await;
        assert!(!missed.handled);
        drop(caps_listener);
    }

    #[tokio::test]
    async fn a_storing_slot_past_its_timer_is_dropped() {
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let caps = Arc::new(FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let registry = ferroan_client::CapsRegistry::new(&format!("{caps_base}/")).unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let agent = Uuid::from_u128(11);
        registry
            .register_agent("/CAPS/0000000b0000/", agent)
            .unwrap();
        let first = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("stuck"),
        ));
        assert_eq!(
            from_xml(&first.body).unwrap().get("state").as_str(),
            "upload"
        );
        let stuck = {
            let mut slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            slots[0].storing = true;
            slots[0].expires = Instant::now();
            slots[0].path.clone()
        };
        let next = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("again"),
        ));
        let body = from_xml(&next.body).unwrap();
        assert_eq!(body.get("state").as_str(), "upload");
        let slots = caps
            .upload
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(slots.len(), 1);
        assert_ne!(slots[0].path, stuck);
        assert!(!slots[0].storing);
        drop(slots);
        drop(caps_listener);
    }

    #[tokio::test]
    async fn a_dropped_upload_clears_the_storing_slot() {
        let started = Arc::new(tokio::sync::Notify::new());
        let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
        let release_rx = Arc::new(tokio::sync::Mutex::new(Some(release_rx)));
        let started_gate = Arc::clone(&started);
        let assets = axum::Router::new().route(
            "/assets/",
            axum::routing::post(move |body: axum::body::Bytes| {
                let started_gate = Arc::clone(&started_gate);
                let release_rx = Arc::clone(&release_rx);
                async move {
                    let text = String::from_utf8_lossy(&body);
                    let id = text
                        .split("<ID>")
                        .nth(1)
                        .and_then(|rest| rest.split("</ID>").next())
                        .unwrap_or("")
                        .trim()
                        .to_owned();
                    let gate = release_rx.lock().await.take();
                    started_gate.notify_one();
                    if let Some(gate) = gate {
                        let _ = gate.await;
                    }
                    (
                        StatusCode::OK,
                        crate::remote_asset::serializer_document(&id.to_string()),
                    )
                }
            }),
        );
        let asset_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let asset_base = format!("http://{}", asset_listener.local_addr().unwrap());
        let assets_task = tokio::spawn(async move {
            axum::serve(asset_listener, assets).await.unwrap();
        });
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let caps = Arc::new(FetchCaps {
            inventory: crate::inventory::InventoryClient::new(&asset_base, http.clone()),
            assets: crate::remote_asset::AssetClient::new(&asset_base, http),
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let registry = ferroan_client::CapsRegistry::new(&format!("{caps_base}/")).unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let agent = Uuid::from_u128(12);
        registry
            .register_agent("/CAPS/0000000c0000/", agent)
            .unwrap();
        let first = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("drop"),
        ));
        assert_eq!(
            from_xml(&first.body).unwrap().get("state").as_str(),
            "upload"
        );
        let path = {
            let slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            slots[0].path.clone()
        };
        let caps_for_post = Arc::clone(&caps);
        let posted = tokio::spawn(async move {
            caps_for_post
                .upload_complete(&exchange(agent, "", &path, b"dropped".to_vec()))
                .await
        });
        tokio::time::timeout(Duration::from_secs(5), started.notified())
            .await
            .unwrap();
        posted.abort();
        let _ = posted.await;
        {
            let slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            assert!(slots.is_empty(), "a dropped POST left the storing slot");
        }
        let again = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("after-drop"),
        ));
        assert_eq!(
            from_xml(&again.body).unwrap().get("state").as_str(),
            "upload"
        );
        drop(release_tx);
        assets_task.abort();
        drop(caps_listener);
    }

    #[tokio::test]
    async fn one_agent_cannot_fill_every_upload_path() {
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        // The exact-delta assertion below is sound only while no concurrent
        // test raises `region.agent-uploads`; caps_fuzz holds this lock for
        // its whole run (see the lock's comment). The lock is taken after
        // the test's only await point, so the guard is never held across
        // one; everything from here to the end of the test is synchronous.
        let _proof = super::AGENT_UPLOAD_PROOF
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let caps = Arc::new(FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let registry = ferroan_client::CapsRegistry::new(&format!("{caps_base}/")).unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let agent = Uuid::from_u128(13);
        let other = Uuid::from_u128(14);
        registry
            .register_agent("/CAPS/0000000d0000/", agent)
            .unwrap();
        registry
            .register_agent("/CAPS/0000000e0000/", other)
            .unwrap();
        for _ in 0..MAX_AGENT_UPLOADS {
            let answer = caps.upload_offer(&exchange(
                agent,
                "NewFileAgentInventory",
                "/seed",
                offer_body("held"),
            ));
            assert_eq!(
                from_xml(&answer.body).unwrap().get("state").as_str(),
                "upload"
            );
        }
        let before = agent_upload_refuses();
        let refused = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("ninth"),
        ));
        let body = from_xml(&refused.body).unwrap();
        assert_eq!(body.get("state").as_str(), "error");
        assert_eq!(
            body.get("error").get("message").as_str(),
            "uploader limit reached for this agent"
        );
        assert_eq!(agent_upload_refuses(), before + 1);
        let allowed = caps.upload_offer(&exchange(
            other,
            "NewFileAgentInventory",
            "/seed",
            offer_body("other"),
        ));
        assert_eq!(
            from_xml(&allowed.body).unwrap().get("state").as_str(),
            "upload"
        );
        let slots = caps
            .upload
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(slots.len(), MAX_AGENT_UPLOADS + 1);
        assert!(slots.len() < MAX_PENDING_UPLOADS);
        drop(slots);
        drop(caps_listener);
    }

    #[tokio::test]
    async fn a_new_mesh_fee_drops_the_earlier_waiting_fee() {
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let caps = Arc::new(FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let registry = ferroan_client::CapsRegistry::new(&format!("{caps_base}/")).unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let agent = Uuid::from_u128(15);
        registry
            .register_agent("/CAPS/0000000f0000/", agent)
            .unwrap();
        let first = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            mesh_fee_body("first"),
        ));
        assert_eq!(
            from_xml(&first.body).unwrap().get("state").as_str(),
            "upload"
        );
        let first_path = {
            let slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            slots[0].path.clone()
        };
        let texture = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_body("cloth"),
        ));
        assert_eq!(
            from_xml(&texture.body).unwrap().get("state").as_str(),
            "upload"
        );
        let second = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            mesh_fee_body("second"),
        ));
        assert_eq!(
            from_xml(&second.body).unwrap().get("state").as_str(),
            "upload"
        );
        {
            let slots = caps
                .upload
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(slots.len(), 2);
            assert!(slots.iter().all(|slot| slot.path != first_path));
            assert_eq!(slots.iter().filter(|slot| slot.mesh).count(), 1);
            assert!(slots.iter().any(|slot| !slot.mesh && slot.name == "cloth"));
        }
        let again = caps
            .upload_complete(&exchange(agent, "", &first_path, b"old-fee".to_vec()))
            .await;
        assert!(
            !again.handled,
            "the replaced mesh fee URL still accepted a POST"
        );
        drop(caps_listener);
    }

    #[tokio::test]
    async fn mesh_fee_then_texture_then_the_first_uploader_completes() {
        let stored = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let recorded = Arc::clone(&stored);
        let inventory_posts = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let recorded_items = Arc::clone(&inventory_posts);
        let assets = axum::Router::new()
            .route(
                "/assets/",
                axum::routing::post(move |body: axum::body::Bytes| {
                    let recorded = Arc::clone(&recorded);
                    async move {
                        let text = String::from_utf8_lossy(&body);
                        let name = text
                            .split("<Name>")
                            .nth(1)
                            .and_then(|rest| rest.split("</Name>").next())
                            .unwrap_or("")
                            .trim()
                            .to_owned();
                        let kind = text
                            .split("<Type>")
                            .nth(1)
                            .and_then(|rest| rest.split("</Type>").next())
                            .unwrap_or("")
                            .trim()
                            .to_owned();
                        let id = text
                            .split("<ID>")
                            .nth(1)
                            .and_then(|rest| rest.split("</ID>").next())
                            .unwrap_or("")
                            .trim()
                            .to_owned();
                        let description = if text.contains("<Description />") {
                            String::new()
                        } else {
                            text.split("<Description>")
                                .nth(1)
                                .and_then(|rest| rest.split("</Description>").next())
                                .unwrap_or("missing")
                                .trim()
                                .to_owned()
                        };
                        recorded
                            .lock()
                            .unwrap()
                            .push(format!("{name} {kind} {id} desc={description}"));
                        (
                            StatusCode::OK,
                            crate::remote_asset::serializer_document(&id.to_string()),
                        )
                    }
                }),
            )
            .route(
                "/xinventory",
                axum::routing::post(move |body: axum::body::Bytes| {
                    let recorded_items = Arc::clone(&recorded_items);
                    async move {
                        recorded_items
                            .lock()
                            .unwrap()
                            .push(String::from_utf8_lossy(&body).into_owned());
                        r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT></ServerResponse>"#
                    }
                }),
            );
        let asset_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let asset_base = format!("http://{}", asset_listener.local_addr().unwrap());
        let assets_task = tokio::spawn(async move {
            axum::serve(asset_listener, assets).await.unwrap();
        });
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let caps = Arc::new(FetchCaps {
            inventory: crate::inventory::InventoryClient::new(&asset_base, http.clone()),
            assets: crate::remote_asset::AssetClient::new(&asset_base, http.clone()),
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let mut grants = ferroan_client::CapGrantSet::default();
        grants.grant("NewFileAgentInventory", ferroan_client::CapTarget::Local);
        let registry = ferroan_client::CapsRegistry::with_grants(
            &format!("{caps_base}/"),
            grants,
            Some(caps.service()),
        )
        .unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let agent = Uuid::from_u128(9);
        let seed = "/CAPS/000000000000000000000000000000090000/";
        registry.register_agent(seed, agent).unwrap();
        let app = registry.router();
        let caps_task = tokio::spawn(async move { axum::serve(caps_listener, app).await.unwrap() });

        let cap = seed_cap(&http, &caps_base, seed).await;
        let fee = post_llsd(&http, &cap, &mesh_fee_body("model")).await;
        assert_eq!(fee.get("state").as_str(), "upload");
        assert_eq!(fee.get("upload_price").as_i32(), 0);
        assert_eq!(fee.get("data").get("resource_cost").as_f64(), 0.0);
        assert_eq!(
            fee.get("data")
                .get("upload_price_breakdown")
                .get("model")
                .as_i32(),
            0
        );
        let mesh_uploader = fee.get("uploader").as_str().to_owned();
        let texture = post_llsd(&http, &cap, &offer_body("cloth")).await;
        assert_eq!(texture.get("state").as_str(), "upload");
        let texture_uploader = texture.get("uploader").as_str().to_owned();
        assert_ne!(texture_uploader, mesh_uploader);
        let texture_done = post_bytes(&http, &texture_uploader, b"texture-bytes").await;
        assert_eq!(texture_done.0, 200);
        assert_eq!(
            from_xml(&texture_done.1).unwrap().get("state").as_str(),
            "complete"
        );
        let mesh_done = post_bytes(&http, &mesh_uploader, b"mesh-bytes").await;
        assert_eq!(mesh_done.0, 200);
        let mesh_body = from_xml(&mesh_done.1).unwrap();
        assert_eq!(mesh_body.get("state").as_str(), "error");
        assert_eq!(
            mesh_body.get("error").get("message").as_str(),
            "mesh upload is not stored"
        );
        assert_eq!(
            post_bytes(&http, &mesh_uploader, b"again").await,
            (200, Vec::new())
        );
        let seen = stored.lock().unwrap().clone();
        assert!(
            seen.iter()
                .any(|line| line.starts_with("cloth 0 ") && line.ends_with(" desc=")),
            "asset description should be empty, saw {seen:?}"
        );
        assert!(
            seen.iter().all(|line| !line.starts_with("model ")),
            "mesh POST stored {seen:?}"
        );
        let items = inventory_posts.lock().unwrap().clone();
        assert!(
            items.iter().any(|body| {
                body.contains("Name=cloth") && body.contains("Description=synthetic")
            }),
            "inventory item should keep the offer description, saw {items:?}"
        );
        caps_task.abort();
        assets_task.abort();
    }

    /// Q911 finding 2, on an upload the money module charged.
    ///
    /// `BunchOfCaps.cs` 1103 discards `Store`'s answer, but the call is not
    /// without effect on what follows: `AssetServicesConnector.Store` assigns a
    /// differing reply into `asset.ID` at 372, `AssetMetadata.ID`'s setter
    /// (`AssetBase.cs` 321-330) takes a value that parses as a UUID into
    /// `m_fullid`, and 1110 writes `item.AssetID = asset.FullID`. So the posted
    /// item names the id the service **accepted**. The reply's `new_asset` is a
    /// different field: 2511 answers `newAssetID.ToString()`, the id
    /// `CreateAsset` drew and handed to the handler, and it keeps the drawn one
    /// when the service replaced it.
    ///
    /// Before this fix the success condition took any returned UUID and the item
    /// was written from `pending.asset_id`, so a charged upload posted an item
    /// naming an asset the service never took — the review's own probe saw the
    /// drawn id posted with the charge taken and the reply answered complete.
    #[tokio::test]
    async fn a_replaced_asset_id_reaches_the_item_of_a_charged_upload() {
        let agent = Uuid::from_u128(9);
        // What the store was asked for, and the valid UUID of its own it
        // answered instead.
        let exchange = Arc::new(std::sync::Mutex::new(Vec::<(Uuid, Uuid)>::new()));
        let recorded = Arc::clone(&exchange);
        let items = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let recorded_items = Arc::clone(&items);
        let assets = axum::Router::new()
            .route(
                "/assets/",
                axum::routing::post(move |body: axum::body::Bytes| {
                    let recorded = Arc::clone(&recorded);
                    async move {
                        let text = String::from_utf8_lossy(&body);
                        let drawn = text
                            .split("<ID>")
                            .nth(1)
                            .and_then(|rest| rest.split("</ID>").next())
                            .and_then(|id| Uuid::parse_str(id.trim()).ok())
                            .unwrap_or_default();
                        // 368's `newID != asset.ID` true and 372's assignment:
                        // a UUID that parses and is not the one sent. XOR with a
                        // non-zero value keeps the answer different from any id
                        // the region could have drawn, and from the nil UUID a
                        // version 4 never is.
                        let accepted = Uuid::from_u128(drawn.as_u128() ^ 0x911);
                        recorded.lock().unwrap().push((drawn, accepted));
                        (
                            StatusCode::OK,
                            crate::remote_asset::serializer_document(&accepted.to_string()),
                        )
                    }
                }),
            )
            .route(
                "/xinventory",
                axum::routing::post(move |body: axum::body::Bytes| {
                    let recorded_items = Arc::clone(&recorded_items);
                    async move {
                        recorded_items
                            .lock()
                            .unwrap()
                            .push(String::from_utf8_lossy(&body).into_owned());
                        r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT></ServerResponse>"#
                    }
                }),
            );
        let asset_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let asset_base = format!("http://{}", asset_listener.local_addr().unwrap());
        let assets_task = tokio::spawn(async move {
            axum::serve(asset_listener, assets).await.unwrap();
        });
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let calls = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let money: Arc<dyn UploadMoney> = Arc::new(UploadDouble {
            charge: 7,
            covered: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            calls: Arc::clone(&calls),
        });
        let caps = Arc::new(FetchCaps {
            inventory: crate::inventory::InventoryClient::new(&asset_base, http.clone()),
            assets: crate::remote_asset::AssetClient::new(&asset_base, http.clone()),
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: Some(money),
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let mut grants = ferroan_client::CapGrantSet::default();
        grants.grant("NewFileAgentInventory", ferroan_client::CapTarget::Local);
        let registry = ferroan_client::CapsRegistry::with_grants(
            &format!("{caps_base}/"),
            grants,
            Some(caps.service()),
        )
        .unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let seed = "/CAPS/000000000000000000000000000000090000/";
        registry.register_agent(seed, agent).unwrap();
        let app = registry.router();
        let caps_task = tokio::spawn(async move { axum::serve(caps_listener, app).await.unwrap() });

        let cap = seed_cap(&http, &caps_base, seed).await;
        let offer = post_llsd(&http, &cap, &offer_body("cloth")).await;
        assert_eq!(offer.get("state").as_str(), "upload");
        assert_eq!(offer.get("upload_price").as_i32(), 7, "the offer priced it");
        let uploader = offer.get("uploader").as_str().to_owned();

        let (status, bytes) = post_bytes(&http, &uploader, b"cloth-bytes").await;
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
        let complete = from_xml(&bytes).unwrap();
        assert_eq!(complete.get("state").as_str(), "complete");

        let swaps = exchange.lock().unwrap().clone();
        assert_eq!(swaps.len(), 1, "one store per upload");
        let (drawn, accepted) = swaps[0];
        assert_ne!(drawn, accepted, "the service answered a UUID of its own");

        // 591 then 593: the charge is taken after the stored bytes and before
        // the item add, so a charged upload has charged.
        let taken: Vec<String> = calls
            .lock()
            .unwrap()
            .iter()
            .filter(|call| call.starts_with("charge "))
            .cloned()
            .collect();
        assert_eq!(
            taken.len(),
            1,
            "ApplyUploadCharge runs once, saw {:?}",
            calls.lock().unwrap()
        );
        assert_eq!(
            taken[0],
            format!("charge {agent} 7 Asset upload"),
            "the charge the offer priced"
        );

        // 1110's `asset.FullID` after the store: the accepted id, and not the
        // one `CreateAsset` drew.
        let posted = items.lock().unwrap().clone();
        assert_eq!(posted.len(), 1, "one item add per upload");
        assert_eq!(
            Uuid::parse_str(&form_field(&posted[0], "AssetID")).ok(),
            Some(accepted),
            "the item names the asset the service accepted"
        );
        assert_eq!(
            form_field(&posted[0], "Name"),
            "cloth",
            "and its own name from the offer"
        );

        // 2511's `new_asset` is a different field and keeps the drawn id.
        assert_eq!(
            complete.get("new_asset").as_uuid(),
            drawn,
            "2511 answers the id CreateAsset drew and handed to the handler"
        );
        assert_eq!(
            complete.get("new_inventory_item").as_uuid(),
            Uuid::parse_str(&form_field(&posted[0], "ID")).unwrap_or_default(),
            "453 answers the item that was posted"
        );
        caps_task.abort();
        assets_task.abort();
    }

    // ---- Q857: the two agent-inventory savers ----

    /// The agent every saver test acts as, with the ids around it. Every one
    /// is fixed so an assertion can name it.
    fn save_agent() -> Uuid {
        Uuid::from_u128(0x857)
    }

    fn save_stranger() -> Uuid {
        Uuid::from_u128(0x858)
    }

    fn save_item_id() -> Uuid {
        Uuid::from_u128(0x857_0001)
    }

    fn save_old_asset() -> Uuid {
        Uuid::from_u128(0x857_0002)
    }

    fn save_folder() -> Uuid {
        Uuid::from_u128(0x857_0003)
    }

    fn save_experience() -> Uuid {
        Uuid::from_u128(0x857_0004)
    }

    /// Modify and Copy both set: `CanEditNotecard`'s and `CanViewScript`'s
    /// agent-inventory arm asks for both.
    const SAVE_EDIT_MASK: u32 = PERM_MODIFY | PERM_COPY;

    /// What the mock inventory answers `GETITEM` with. A save reads the item
    /// twice — at the offer (`UpdateItemAsset.cs` 145-155 through
    /// `ItemAssetType`) and at the save (`InventoryAccessModule.cs` 324-334) —
    /// and a third time when the offer named a compile target, because
    /// `StoreScriptCompileTarget` (`Scene.Inventory.cs` 723) re-reads it to put
    /// the target in its flags. So the harness answers a queue and a test can
    /// make the reads differ.
    #[derive(Clone, Copy, Debug)]
    enum SaveItem {
        /// The agent's own notecard: asset type and inventory type both 7, and
        /// no flags.
        Notecard,
        /// The agent's own script: both 10, and no flags — the shape both
        /// recorded script cases carry.
        Script,
        /// A script a previous save already marked Lua: the subtype 1 in the low
        /// byte (`ScriptCompileTarget.Luau`), which a save naming "luau" again
        /// leaves as it is (727-728).
        ScriptLuau,
        /// A script carrying a saved engine choice: `ScriptEngineChoices`
        /// number 1 — YEngine — in bits 25 to 27, which a save naming a Lua
        /// target clears and one naming an engine replaces.
        ScriptEngine,
        /// A script's asset type under the recording's own inventory type 6,
        /// which no arm of the switch at 337 matches: the script cap admits it
        /// on the asset type alone, `StoreScriptCompileTarget` (724-725) leaves
        /// it alone because 6 is not a script's, and the store takes it with no
        /// permission check and no alert. `an-inconsistent-item`
        /// (`fixtures/viewer-bakes/cases.json` 3579-3580) carries that same 6
        /// against a notecard's asset type, and both of its alert lists are
        /// empty (3595-3598, 3628-3631).
        ScriptOfAnotherType,
        /// An item another agent owns, which the owner filter refuses as a
        /// missing one (`UpdateItemAsset.cs` 150).
        OtherOwned,
        /// An item of a type neither cap offers.
        WrongType,
        /// An item the agent owns but may not edit.
        NoEdit,
        /// A locked script: the same bits as `NoEdit` under the type whose arm
        /// reads the configured editor set and the administrator override.
        NoEditScript,
        /// `RESULT False` and no `item` element, which the connector answers
        /// null for (`XInventoryServicesConnector.cs` 536-561).
        Refused,
    }

    /// `ScriptEngineChoices.YEngine` shifted into the choice bits: the flags a
    /// script carries once a save named that engine.
    const SCRIPT_ENGINE_FLAGS: u32 = 1 << 25;
    /// The Lua subtype in the low byte, `ScriptCompileTargets.SubtypeMask`'s
    /// only value a Lua script takes.
    const SCRIPT_LUAU_FLAGS: u32 = 1;

    /// One `GETITEM` answer. The two type fields stand at the pin's own
    /// numbers — `AssetType.Notecard` and `InventoryItemBase.Notecard` 7,
    /// `AssetType.LSLText` and `InventoryItemBase.LSL` 10 — so the cap's type
    /// check and the save's switch read what the pin would.
    fn save_item_row(kind: SaveItem) -> String {
        let (asset_type, inv_type, owner, permissions, name, description, flags) = match kind {
            SaveItem::Notecard => (
                7,
                7,
                save_agent(),
                SAVE_EDIT_MASK,
                "the notecard",
                "what it says",
                0,
            ),
            SaveItem::Script => (
                10,
                10,
                save_agent(),
                SAVE_EDIT_MASK,
                "the script",
                "what it does",
                0,
            ),
            SaveItem::ScriptLuau => (
                10,
                10,
                save_agent(),
                SAVE_EDIT_MASK,
                "the script",
                "what it does",
                SCRIPT_LUAU_FLAGS,
            ),
            SaveItem::ScriptEngine => (
                10,
                10,
                save_agent(),
                SAVE_EDIT_MASK,
                "the script",
                "what it does",
                SCRIPT_ENGINE_FLAGS,
            ),
            // `inv_type` 6 is the recording's own value, neither a notecard's 7
            // nor a script's 10, so the switch at 337 has no arm for it.
            SaveItem::ScriptOfAnotherType => (
                10,
                6,
                save_agent(),
                SAVE_EDIT_MASK,
                "the script",
                "what it does",
                0,
            ),
            SaveItem::OtherOwned => (
                7,
                7,
                save_stranger(),
                SAVE_EDIT_MASK,
                "a stranger's notecard",
                "not ours",
                0,
            ),
            SaveItem::WrongType => (
                6,
                6,
                save_agent(),
                SAVE_EDIT_MASK,
                "an object",
                "not a note",
                0,
            ),
            // A notecard of the agent's own, without `Modify` or `Copy`: the
            // type the notecard cap offers, which the offer admits and
            // `CanEditNotecard` (1466-1471) then refuses.
            SaveItem::NoEdit => (
                7,
                7,
                save_agent(),
                ferroan_types::PERM_TRANSFER,
                "a locked notecard",
                "read only",
                0,
            ),
            // The same locked item as a script, which is the shape
            // `CanViewScript`'s bits (2122-2124) refuse and its administrator
            // override (2089-2090) admits: one item, two roles, two answers.
            SaveItem::NoEditScript => (
                10,
                10,
                save_agent(),
                ferroan_types::PERM_TRANSFER,
                "a locked script",
                "read only",
                0,
            ),
            // `Refused` never reaches a row: the mock answers it with a false
            // result and no `item` element.
            SaveItem::Refused => (7, 7, save_agent(), SAVE_EDIT_MASK, "", "", 0),
        };
        save_item_xml(
            save_old_asset(),
            save_item_id(),
            asset_type,
            inv_type,
            owner,
            permissions,
            name,
            description,
            flags,
        )
    }

    /// The item a recorded case seeded, in the fields the reads use. The
    /// old asset id is not in the recording — the oracle labels it — so the
    /// replay hands the row one of its own, and nothing compared depends on
    /// which. The flags are the recording's own: every recorded case carries 0,
    /// which is why both recorded script cases start and finish with no target
    /// in them.
    #[derive(Clone, Debug)]
    struct RecordedItem {
        id: Uuid,
        asset_type: i8,
        inv_type: i8,
        owner: Uuid,
        permissions: u32,
        name: String,
        description: String,
        flags: u32,
    }

    /// A `GETITEM` answer: one of the kinds above, or a row of the pinned
    /// recording.
    #[derive(Clone, Debug)]
    enum SaveAnswer {
        Kind(SaveItem),
        Recorded(RecordedItem),
    }

    #[allow(clippy::too_many_arguments)]
    fn save_item_xml(
        old: Uuid,
        item: Uuid,
        asset_type: i8,
        inv_type: i8,
        owner: Uuid,
        permissions: u32,
        name: &str,
        description: &str,
        flags: u32,
    ) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List"><AssetID>{old}</AssetID><AssetType>{asset_type}</AssetType><BasePermissions>1</BasePermissions><CreationDate>1700000000</CreationDate><CreatorId>the creator</CreatorId><CreatorData>creator-data</CreatorData><CurrentPermissions>{permissions}</CurrentPermissions><Description>{description}</Description><EveryOnePermissions>4</EveryOnePermissions><ExperienceID>{experience}</ExperienceID><Flags>{flags}</Flags><Folder>{folder}</Folder><GroupID>00000000-0000-0000-0000-000000000000</GroupID><GroupOwned>False</GroupOwned><GroupPermissions>8</GroupPermissions><ID>{item}</ID><InvType>{inv_type}</InvType><Name>{name}</Name><NextPermissions>16</NextPermissions><Owner>{owner}</Owner><SalePrice>0</SalePrice><SaleType>0</SaleType></item></ServerResponse>"#,
            experience = save_experience(),
            folder = save_folder(),
        )
    }

    fn save_result_reply(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    /// One form field's value, searching every pair: the requests lead with
    /// `METHOD`, so a first-pair-only read returns the empty string for the
    /// rest. Only ids and numbers are read back out of these, never text a
    /// query string would percent-encode.
    fn form_field(body: &str, key: &str) -> String {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.to_owned())
            .unwrap_or_default()
    }

    /// The LLSD `UpdateInventoryItemAsset` posts at the offer
    /// (`UpdateItemAsset.cs` 61-70): `item_id`, `task_id` and, for a script,
    /// the compile `target`.
    fn save_request(item: Uuid, task: Uuid, target: &str) -> Vec<u8> {
        let mut map = Llsd::new_map();
        map.insert("item_id", item);
        map.insert("task_id", task);
        map.insert("target", target);
        to_xml(&map)
    }

    /// `exchange` with the peer the pin's `RemoteIPEndPoint` would carry.
    fn save_exchange(
        agent: Uuid,
        name: &str,
        path: &str,
        body: Vec<u8>,
        peer: Option<std::net::IpAddr>,
    ) -> CapExchange {
        CapExchange {
            peer,
            ..exchange(agent, name, path, body)
        }
    }

    fn save_http() -> reqwest::Client {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap()
    }

    /// The two services a save reads and writes, on one listener: the
    /// inventory forms and the asset document.
    struct SaveMock {
        /// The `GETITEM` answers in order. An exhausted queue answers a
        /// refusal, so a further read fails the way the pin's service would.
        answers: std::sync::Mutex<Vec<SaveAnswer>>,
        /// What the asset service does with a stored document. Only `Admits`
        /// echoes back the id the region sent, which reads as `Ok(Some(id))`
        /// from `AssetClient::store` (`remote_asset.rs` 119-132); `Refuses`
        /// answers as `AssetService.Store` does when the database could not
        /// take it, with that zero as an id of its own, which reads as
        /// `Ok(None)` (134-148), while `Fails` answers the status the pin's
        /// fault leaves behind HTTP and reads as that client's `Err`.
        store: AssetStore,
        /// What `UPDATEITEM` does with the write: `Admits` and `Refuses` answer
        /// `True` and `False`, which `check_return` reports as `Ok`, and
        /// `Fails` answers a status that is not a success, which `post_raw`
        /// reports as `Err`.
        update: InventoryWrite,
        recorded: std::sync::Mutex<Vec<(String, Vec<u8>)>>,
    }

    impl SaveMock {
        fn record(&self, path: &str, body: Vec<u8>) {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push((path.to_owned(), body));
        }

        /// Every route a save reached, in order.
        fn paths(&self) -> Vec<String> {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .map(|(path, _)| path.clone())
                .collect()
        }

        /// Every `xinventory` form, in the order the save made them.
        fn forms(&self) -> Vec<String> {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .filter(|(path, _)| path == "/xinventory")
                .map(|(_, body)| String::from_utf8_lossy(body).into_owned())
                .collect()
        }

        /// The `UPDATEITEM` forms, in the order the save made them: the
        /// repointing at 416 and, when the offer named a compile target the
        /// item's flags did not already carry, the write
        /// `StoreScriptCompileTarget` (730) makes after it.
        fn writes(&self) -> Vec<String> {
            self.forms()
                .into_iter()
                .filter(|form| form_field(form, "METHOD") == "UPDATEITEM")
                .collect()
        }

        /// The one asset document the store posted.
        fn stored_asset(&self) -> Asset {
            let bodies: Vec<Vec<u8>> = self
                .recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .filter(|(path, _)| path == "/assets/")
                .map(|(_, body)| body.clone())
                .collect();
            assert_eq!(bodies.len(), 1, "one store per save");
            ferroan_services::decode_asset(&bodies[0]).unwrap().asset
        }

        /// The next `GETITEM` answer, or a refusal once the queue is empty.
        /// Answers are handed out in the order they were queued: one save
        /// reads the same item more than once, and each read is a different
        /// question about it.
        fn answer(&self) -> String {
            let kind = {
                let mut answers = self
                    .answers
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                if answers.is_empty() {
                    None
                } else {
                    Some(answers.remove(0))
                }
            };
            match kind {
                Some(SaveAnswer::Kind(SaveItem::Refused)) | None => save_result_reply(false),
                Some(SaveAnswer::Kind(kind)) => save_item_row(kind),
                Some(SaveAnswer::Recorded(row)) => save_item_xml(
                    save_old_asset(),
                    row.id,
                    row.asset_type,
                    row.inv_type,
                    row.owner,
                    row.permissions,
                    &row.name,
                    &row.description,
                    row.flags,
                ),
            }
        }

        /// Replaces the `GETITEM` queue, so one rig replays every recorded
        /// case in turn instead of a new rig per case.
        fn requeue(&self, answers: Vec<SaveAnswer>) {
            let mut queue = self
                .answers
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            queue.clear();
            queue.extend(answers);
        }

        /// Forgets what has been recorded, so each case is compared on its own
        /// routes and forms.
        fn forget(&self) {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clear();
        }
    }

    /// The six cap paths one seed exchange answers, in the order
    /// `BunchOfCaps.RegisterInventoryServiceHandlers` (240-300) registers them:
    /// the notecard saver (253), the anim-set name (257), the script saver
    /// (261), and the three Q929 adds — settings (265), material (269) and
    /// gesture (273).
    struct SavePaths {
        notecard: String,
        anim_set: String,
        script: String,
        settings: String,
        material: String,
        gesture: String,
    }

    impl SavePaths {
        /// The path a recorded case's own cap name maps to. A name the seed
        /// exchange did not answer stops the test rather than resolving to one
        /// of the six by accident, which is what the two-way choice this
        /// replaced did to the four caps Q929 added.
        fn path(&self, cap: &str) -> &str {
            match cap {
                "UpdateNotecardAgentInventory" => &self.notecard,
                "UpdateAnimSetAgentInventory" => &self.anim_set,
                "UpdateScriptAgent" => &self.script,
                "UpdateSettingsAgentInventory" => &self.settings,
                "UpdateMaterialAgentInventory" => &self.material,
                "UpdateGestureAgentInventory" => &self.gesture,
                other => panic!("the recording POSTs to a cap the seed never answered: {other}"),
            }
        }
    }

    /// A saver rig: the real capability listener carrying the six agent names
    /// the pin registers for the agent's own inventory (`BunchOfCaps.cs` 253,
    /// 257, 261, 265, 269 and 273, all `addToListener: true`) and, on the one
    /// rig that holds prims, the object arm's notecard name (254, the pin's own
    /// "// a object inv" registered `false`, which advertises nothing and
    /// leaves the name invokable), and the inventory and asset services behind
    /// it. [`Self::names`] exchanges the six and [`Self::object_name`] the
    /// seventh.
    struct SaveRig {
        caps: Arc<FetchCaps>,
        mock: Arc<SaveMock>,
        base: String,
        seed: String,
        /// The frame the save's presence lookup reads, with `save_agent()`
        /// seated unless the test unseated it.
        frame: Arc<ferroan_scene::TerrainFrame>,
        /// The agent's viewer feed, which is where the module's alerts land.
        feed: Arc<ferroan_scene::terse::ViewerFeed>,
        /// The other registered agent's feed, which carries none of them: the
        /// module sends to the saving avatar and to nobody else.
        stranger_feed: Arc<ferroan_scene::terse::ViewerFeed>,
        /// The staff gate the script arm's administrator read answers from, and
        /// the one the cap holds: a test notes an account level here and the
        /// save sees it, the estate identities and the level cache living behind
        /// the gate's own locks.
        gate: StaffGate,
    }

    impl SaveRig {
        /// The six cap paths a viewer's seed exchange answers.
        async fn names(&self, http: &reqwest::Client) -> SavePaths {
            let (status, bytes) = post_bytes_type(
                http,
                &format!("{}{}", self.base, self.seed),
                "application/llsd+xml",
                &to_xml(&{
                    let mut names = Llsd::new_array();
                    for name in [
                        "UpdateNotecardAgentInventory",
                        "UpdateAnimSetAgentInventory",
                        "UpdateScriptAgent",
                        "UpdateSettingsAgentInventory",
                        "UpdateMaterialAgentInventory",
                        "UpdateGestureAgentInventory",
                    ] {
                        names.push(name);
                    }
                    names
                }),
            )
            .await;
            assert_eq!(status, 200);
            let reply = from_xml(&bytes).unwrap();
            let path = |cap: &str| -> String {
                // `Llsd::get` answers `Undef` for a key the reply does not hold
                // and `as_str` answers empty for anything but a string or a URI,
                // so a cap the seed left out would otherwise resolve to an empty
                // path and POST to the rig's own base URL.
                let found = reply.get(cap).as_str();
                assert!(
                    !found.is_empty(),
                    "the seed exchange answered no path for {cap}"
                );
                found.to_owned()
            };
            SavePaths {
                notecard: path("UpdateNotecardAgentInventory"),
                anim_set: path("UpdateAnimSetAgentInventory"),
                script: path("UpdateScriptAgent"),
                settings: path("UpdateSettingsAgentInventory"),
                material: path("UpdateMaterialAgentInventory"),
                gesture: path("UpdateGestureAgentInventory"),
            }
        }

        /// The path the object arm's notecard cap answers
        /// (`BunchOfCaps.cs` 254, the pin's own "// a object inv", on the same
        /// handler and delegate as the agent name above). Exchanged beside
        /// [`Self::names`] and not in place of it: the nine `an-object-*` cases
        /// name this one cap and the agent arm's cases name the other, so a rig
        /// that holds prims asks for both.
        async fn object_name(&self, http: &reqwest::Client) -> String {
            let (status, bytes) = post_bytes_type(
                http,
                &format!("{}{}", self.base, self.seed),
                "application/llsd+xml",
                &to_xml(&{
                    let mut names = Llsd::new_array();
                    names.push("UpdateNotecardTaskInventory");
                    names
                }),
            )
            .await;
            assert_eq!(status, 200);
            from_xml(&bytes)
                .unwrap()
                .get("UpdateNotecardTaskInventory")
                .as_str()
                .to_owned()
        }

        /// How many uploaders are waiting for a completion: the pin's
        /// `m_simpleStreamHandlers` count the recording reads as
        /// `uploaders_added`.
        fn waiting(&self) -> usize {
            self.caps
                .save
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .len()
        }

        /// Drops the agent's presence, so the next completion meets the
        /// `TryGetScenePresence` failure `Scene.CapsUpdateItemAsset` (745-749)
        /// answers. The seed exchange that answers a cap's names and the offer
        /// behind it read no presence, so a rig can be unseated after its names
        /// were exchanged and still hold working paths. Only the completion
        /// reads it, which is what the recorded `absent-presence` case is for.
        async fn unseat(&self, agent: Uuid) {
            self.frame
                .remove(agent)
                .expect("a frame that is up takes a request")
                .wait()
                .await
                .expect("the frame answers the removal");
        }

        /// Every alert packet the save queued on the agent's viewer, in the
        /// order the frame sent them.
        ///
        /// It waits, because the frame sends an alert on its own thread.
        /// `TerrainFrame::viewer_alert` posts onto the request channel and the
        /// frame's loop answers it with a scene send, so the packet is on the
        /// feed only once that thread has run it, while the cap has already
        /// answered its caller. Reading the feed straight after the answer raced
        /// it: it repeatedly found an empty feed, here and in the replay of the
        /// recorded cases below, and a refusal read as no alert at all.
        async fn alerts(&self) -> Vec<ferroan_scene::AvatarPacket> {
            self.settled().await;
            queued_alerts(&self.feed)
        }

        /// The other registered agent's alerts, which the save must leave alone.
        /// Waits as [`Self::alerts`] does: an empty read is the one a race
        /// produces, so this one has to be settled before it can mean anything.
        async fn stranger_alerts(&self) -> Vec<ferroan_scene::AvatarPacket> {
            self.settled().await;
            queued_alerts(&self.stranger_feed)
        }

        /// Asks the frame one read-only question and waits for the answer, which
        /// settles every request queued before it.
        ///
        /// The frame's request channel is ordered and its loop takes one request
        /// and answers it before it takes the next, so an answer to a question
        /// sent after the alert is proof the alert was answered first.
        /// [`TerrainFrame::frames`] is the question: it replies with the frame's
        /// own tick count, changes nothing and reaches no viewer, so settling
        /// costs one reply and leaves the feeds holding exactly what the save
        /// queued. It does not block this thread, which is a current-thread
        /// runtime.
        async fn settled(&self) {
            self.frame
                .frames()
                .expect("a frame that is up takes a request")
                .wait()
                .await
                .expect("the frame answers the question");
        }
    }

    /// The alert packets on one viewer's feed, in the order the frame sent them,
    /// and nothing else.
    fn queued_alerts(feed: &ferroan_scene::terse::ViewerFeed) -> Vec<ferroan_scene::AvatarPacket> {
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .filter(|packet| {
                matches!(
                    packet,
                    ferroan_scene::AvatarPacket::Alert(_)
                        | ferroan_scene::AvatarPacket::AgentAlert(_)
                        | ferroan_scene::AvatarPacket::AgentAlertModal(_, _)
                )
            })
            .collect()
    }

    /// The eight fields of the document the save stored, against what the
    /// recording says the pin stored under the id it named. Both arms reach
    /// `AssetService.Store` — the object branch at `Scene.Inventory.cs`
    /// 852-854 through the scene itself and the inventory module's at 412-414 —
    /// and both mint it from the item's own name, description and **asset** type
    /// with the saving agent as creator, so one comparison serves the two and
    /// neither arm's store is witnessed by the other's case.
    fn assert_stored_document(name: &str, recorded: &serde_json::Value, asset: &Asset) {
        use sha2::{Digest, Sha256};

        assert_eq!(
            asset.type_code,
            recorded["type"].as_i64().unwrap() as i8,
            "{name}: the stored asset's type"
        );
        assert_eq!(
            asset.name,
            recorded["name"].as_str().unwrap(),
            "{name}: the stored asset's name"
        );
        assert_eq!(
            asset.description,
            recorded["description"].as_str().unwrap(),
            "{name}: the stored asset's description"
        );
        assert!(!asset.local, "{name}: a local asset is not stored");
        assert!(!asset.temporary, "{name}: a temporary asset is not stored");
        assert_eq!(
            asset.flags,
            recorded["flags"].as_i64().unwrap() as i32,
            "{name}: the stored asset's flags"
        );
        assert_eq!(
            asset.creator_id,
            pin_agent(recorded["creator"].as_str().unwrap()).to_string(),
            "{name}: the stored asset's creator is the agent whose cap it was"
        );
        assert_eq!(
            asset.data.len(),
            recorded["data_len"].as_u64().unwrap() as usize,
            "{name}: the stored asset's length"
        );
        assert_eq!(
            format!("{:x}", Sha256::digest(&asset.data)),
            recorded["data_sha256"].as_str().unwrap(),
            "{name}: the stored asset's bytes"
        );
    }

    /// Seat `agent` and open its viewer circuit, and hand back the feed the
    /// module's alerts land on. `Scene::send` (`frame.rs` 18094) reaches the
    /// feed of the agent's own viewer, so an agent with no circuit open is the
    /// pin's send to a closed client, which reaches nobody. The attach's own
    /// full update is drained, so a test reads only what the save queued.
    async fn save_viewer(
        frame: &Arc<ferroan_scene::TerrainFrame>,
        agent: Uuid,
        name: &str,
    ) -> Arc<ferroan_scene::terse::ViewerFeed> {
        frame
            .post_login(agent, save_presence(), agent)
            .expect("a frame that is up takes a request")
            .wait()
            .await
            .expect("the frame answers the login pose");
        let feed = frame.new_feed();
        frame
            .attach(
                agent,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        outfit: Default::default(),
                        first_name: name.to_owned(),
                        last_name: "Resident".to_owned(),
                        title: String::new(),
                        visual_params: vec![1, 2, 3],
                        texture: vec![4, 5],
                        height: 1.9,
                        hover: 0.0,
                    }),
                    teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
                    rights: ferroan_scene::DeleteRights::default(),
                    god: ferroan_scene::GodController::default(),
                },
            )
            .expect("a frame that is up takes a request")
            .wait()
            .await
            .expect("the frame answers the attach");
        feed.take_avatar_packets(usize::MAX);
        feed
    }

    /// The pose `post_login` stores. The frame's presence map keys on the
    /// agent and holds the pose, so a seated agent is one the map answers a
    /// pose for (`frame.rs` 12629, read at 12739).
    fn save_presence() -> ferroan_scene::Presence {
        ferroan_scene::Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 16.0,
        }
    }

    /// What the rig's asset service does with a stored document: the answer a
    /// region gives, and the one the recording's own cases name.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum AssetStore {
        /// `AssetService.Store` (`AssetService.cs` 170-189) takes the document
        /// and the service echoes back the id that was sent, so
        /// `AssetClient::store` answers `Ok(Some(id))` of that id
        /// (`remote_asset.rs` 119-132).
        Admits,
        /// The database could not take the document and `Store` answers
        /// `UUID.Zero` (177-180) — a normal reply carrying that zero as its
        /// `<string>`, which parses as a UUID and is the zero, so
        /// `AssetClient::store` answers `Ok(None)` (`remote_asset.rs`
        /// 134-148) and the asset stays on the id that was sent. The reply is
        /// a **200**: `AssetServerPostHandler.cs` 106-112 serializes `Store`'s
        /// answer and sets no status of its own on that path.
        Refuses,
        /// Nothing answers the request at all, which is what a throw inside
        /// `Store` (172 or 177) leaves its caller: `store` answers `Err`.
        Unreachable,
        /// The service answered with a status that is not a success and no
        /// document, which is the wire form of the same throw once the service
        /// is behind HTTP: the pin's handler catches nothing around `Store`
        /// (108, over `BaseStreamHandler.cs` 71), so a fault leaves the method
        /// and the server's catch-all sets 500 (`BaseHttpServer.cs` 870-880),
        /// while an outage, a proxy or a listener that is shutting down answers
        /// with a status of its own. `store` answers `Err` for either, and the
        /// request **did reach** the service, which is what tells this apart
        /// from [`AssetStore::Unreachable`]: the document was posted and no
        /// write followed it.
        Fails,
        /// No asset client at all, which is a shipped configuration rather than
        /// a broken one: `AssetClient::new` (`remote_asset.rs` 63-70) answers
        /// `None` for an empty base, and the two bases come from their own keys
        /// — `[AssetService] AssetServerURI` and `[InventoryService]
        /// InventoryServerURI`, read apart at `config.rs` 989-990 — so a region
        /// that names one and not the other has an inventory service to write to
        /// and nothing to store from. There is no request to fail, so the store
        /// did not happen and the two writes the failure takes with it never run.
        Absent,
    }

    /// What the rig's inventory service does with an `UPDATEITEM` write. The
    /// service answers its reads whichever state this is in, so unlike
    /// [`AssetStore`] there is no "nothing is listening" state: the write is
    /// the one request that fails.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum InventoryWrite {
        /// `XInventoryService.UpdateItem` (657-709) takes the item and answers
        /// `True`, which `check_return` (`inventory.rs` 532) reads as
        /// `Ok(true)`.
        Admits,
        /// The write was refused: a normal reply carrying `False`, which
        /// `check_return` reads as `Ok(false)` — the answer `UpdateItem` gives
        /// when the database could not take the item (659-675, 678-704). 412-420
        /// reads the result neither way, so the item is left as the service
        /// holds it and the save goes on to 755-756.
        Refuses,
        /// The write request itself failed, which is what a throw inside
        /// `UpdateItem`'s `StoreItem` (709) leaves its caller: the client
        /// answers `Err`. The rig's mock answers a non-success status for the
        /// write alone, which `post_raw` (`inventory.rs` 504-505) reports as the
        /// transport `Err` a service that could not answer produces.
        Fails,
    }

    /// The configuration a save rig is built with. Every field is the shipped
    /// region's answer, so a test names only what it changes.
    #[derive(Clone)]
    struct SaveRigOptions {
        /// What the asset service does with a store.
        store: AssetStore,
        /// What the inventory service does with an `UPDATEITEM` write.
        update: InventoryWrite,
        /// `m_bypassPermissions` (483).
        bypass: bool,
        /// The configured editor set the script arm reads.
        script_editors: ScriptEditors,
        /// Whether an inventory-access module is registered (753).
        inventory_access: bool,
        /// `[Startup] ScriptEngineChoice`, whose shipped answer is `true`
        /// (`RegionServerDefaults.ini` 336).
        engine_choice: bool,
        /// The prims the region holds, admitted before the first avatar attaches
        /// (`scene_open.rs` 50). Empty for every case but the object arm's six,
        /// and a rig with none is built exactly as it was before: `with_objects`
        /// over no groups is `start_without_map`'s own call (`scene_open.rs`
        /// 27-29 and 40-49), so no case this row did not add changes region under
        /// it.
        objects: Vec<ferroan_scene::ObjectGroup>,
    }

    impl Default for SaveRigOptions {
        fn default() -> Self {
            Self {
                store: AssetStore::Admits,
                update: InventoryWrite::Admits,
                bypass: false,
                script_editors: ScriptEditors::All,
                inventory_access: true,
                engine_choice: true,
                objects: Vec::new(),
            }
        }
    }

    async fn save_rig(answers: Vec<SaveItem>) -> SaveRig {
        save_rig_full(
            answers.into_iter().map(SaveAnswer::Kind).collect(),
            SaveRigOptions::default(),
        )
        .await
    }

    /// `save_rig` with the flags that turn a save down: the asset store, the
    /// inventory write, and `m_bypassPermissions`. The configured editor set
    /// stays at the shipped default, which admits everyone.
    async fn save_rig_with(
        answers: Vec<SaveAnswer>,
        store: bool,
        update: InventoryWrite,
        bypass: bool,
    ) -> SaveRig {
        save_rig_full(
            answers,
            SaveRigOptions {
                store: if store {
                    AssetStore::Admits
                } else {
                    AssetStore::Refuses
                },
                update,
                bypass,
                ..SaveRigOptions::default()
            },
        )
        .await
    }

    /// `save_rig_with` with the configured editor set the script arm reads
    /// (`PermissionsModule.cs` 177-178, applied at 1426), for a test that has
    /// to tell an administrator from everybody else.
    async fn save_rig_editors(
        answers: Vec<SaveAnswer>,
        bypass: bool,
        script_editors: ScriptEditors,
    ) -> SaveRig {
        save_rig_full(
            answers,
            SaveRigOptions {
                bypass,
                script_editors,
                ..SaveRigOptions::default()
            },
        )
        .await
    }

    /// `save_rig_with` with no inventory-access module: the pin's
    /// `RequestModuleInterface<IInventoryAccessModule>()` (`Scene.Inventory.cs`
    /// 753) answers null when `BasicInventoryAccessModule.Initialise` (76-91)
    /// did not pass the `[Server]` comparison, so `AddRegion` (107-117) never
    /// registered one and the completion answers zero without reading the item.
    async fn save_rig_no_module(answers: Vec<SaveAnswer>) -> SaveRig {
        save_rig_full(
            answers,
            SaveRigOptions {
                inventory_access: false,
                ..SaveRigOptions::default()
            },
        )
        .await
    }

    /// A staff gate whose only administrator is whoever an account level of
    /// `GOD_USER_LEVEL` names: a fixture `[Permissions]` section carrying
    /// `allow_grid_gods` and nothing else, so `StaffPermissions::read` answers
    /// `Enforce` — the one setting that reaches the script arm's reads at all —
    /// and `StaffGate::is_god` refuses both estate paths, the fixture naming
    /// no owner and no manager.
    fn save_gate() -> StaffGate {
        let base = "http://127.0.0.1:9";
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n[GridService]\nGridServerURI={base}\n[PresenceService]\nPresenceServerURI={base}\n[GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n[Permissions]\nallow_grid_gods=true\n"
        ))
        .expect("the save fixture server config parses");
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\nLocation=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n",
        )
        .expect("the save fixture region config parses");
        let config = crate::config::RegionConfig::from_configs(&server, &regions)
            .expect("the save fixture region config builds");
        StaffGate::from_config(&config)
    }

    async fn save_rig_full(answers: Vec<SaveAnswer>, options: SaveRigOptions) -> SaveRig {
        let SaveRigOptions {
            store,
            update,
            bypass,
            script_editors,
            inventory_access,
            engine_choice,
            objects,
        } = options;
        let mock = Arc::new(SaveMock {
            answers: std::sync::Mutex::new(answers),
            store,
            update,
            recorded: std::sync::Mutex::new(Vec::new()),
        });
        let asset_mock = Arc::clone(&mock);
        let inventory_mock = Arc::clone(&mock);
        let services = axum::Router::new()
            .route(
                "/assets/",
                axum::routing::post(move |request: axum::extract::Request| {
                    let mock = asset_mock;
                    async move {
                        let bytes = axum::body::to_bytes(request.into_body(), 32 * 1024 * 1024)
                            .await
                            .unwrap();
                        mock.record("/assets/", bytes.to_vec());
                        let sent = ferroan_services::decode_asset(&bytes)
                            .map(|decoded| decoded.asset.id)
                            .unwrap_or_default();
                        // `Fails` answers the status a fault leaves once the
                        // service is behind HTTP: the pin's handler catches
                        // nothing around `Store` (108, over
                        // `BaseStreamHandler.cs` 71), so a throw reaches the
                        // server's catch-all, which sets 500
                        // (`BaseHttpServer.cs` 870-880), and an outage, a proxy
                        // or a listener that is shutting down answers with a
                        // status of its own and no document at all. 503 is the
                        // review's own probe and stands for either. The POST was
                        // recorded above, so the row still witnesses 414 posting
                        // the document the service did not take.
                        if mock.store == AssetStore::Fails {
                            return (StatusCode::SERVICE_UNAVAILABLE, String::new());
                        }
                        // `Refuses` answers as `AssetService.Store` does when
                        // the database could not take the document: a normal
                        // reply carrying `UUID.Zero` (177-180) instead of the id
                        // that was sent, which is what `AssetClient::store`
                        // reads as a store that did not take the asset. Its
                        // status is 200, which `AssetServerPostHandler.cs`
                        // 106-112 leaves, and that is the whole of what tells a
                        // refusal from the status above.
                        let echoed = match mock.store {
                            AssetStore::Refuses => Uuid::nil(),
                            _ => sent,
                        };
                        (
                            StatusCode::OK,
                            crate::remote_asset::serializer_document(&echoed.to_string()),
                        )
                    }
                }),
            )
            .route(
                "/xinventory",
                axum::routing::post(move |request: axum::extract::Request| {
                    let mock = inventory_mock;
                    async move {
                        let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                            .await
                            .unwrap();
                        let body = String::from_utf8_lossy(&bytes).into_owned();
                        mock.record("/xinventory", bytes.to_vec());
                        let (status, reply) = if body.contains("METHOD=GETITEM") {
                            (StatusCode::OK, mock.answer())
                        } else if body.contains("METHOD=UPDATEITEM") {
                            match mock.update {
                                // A write that fails answers a status that is
                                // not a success and carries no `<RESULT>` at
                                // all, which `post_raw` reports as the transport
                                // `Err` a service that could not answer produces.
                                InventoryWrite::Fails => {
                                    (StatusCode::INTERNAL_SERVER_ERROR, String::new())
                                }
                                verdict => (
                                    StatusCode::OK,
                                    save_result_reply(verdict == InventoryWrite::Admits),
                                ),
                            }
                        } else {
                            (StatusCode::OK, save_result_reply(true))
                        };
                        (status, reply)
                    }
                }),
            );
        let services_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let services_base = format!("http://{}", services_listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(services_listener, services).await.unwrap();
        });
        let caps_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let caps_base = format!("http://{}", caps_listener.local_addr().unwrap());
        let http = save_http();
        let inventory = crate::inventory::InventoryClient::new(&services_base, http.clone())
            .expect("the mock's own address builds an inventory client");
        // `Unreachable` gives the asset client an address nothing listens on,
        // which is what a throw inside `AssetService.Store` leaves its caller:
        // the request never answers and `store` answers `Err`. `Absent` builds
        // no client at all, which is the region whose `[AssetService]` names no
        // URI while `[InventoryService]` names one. Every other shape is the
        // mock's own listener, which answers whatever the service would.
        let assets = match store {
            AssetStore::Absent => None,
            _ => Some(
                crate::remote_asset::AssetClient::new(
                    &match store {
                        AssetStore::Unreachable => "http://127.0.0.1:9".to_owned(),
                        _ => services_base.clone(),
                    },
                    http,
                )
                .expect("the asset client's own address builds a client"),
            ),
        };
        // The frame the completion reads the agent's presence from
        // (`Scene.Inventory.cs` 745). Both agents carry a viewer circuit, so a
        // test can tell the saver's alerts from a stranger's. A rig with prims
        // admits them before the first avatar attaches and is the region the six
        // `an-object-*` cases were recorded on, and it is the only kind whose
        // region this call changes: the object arm's two gates are the scene's own
        // (`CanEditObjectInventory` and `CanEditNotecard`,
        // `PermissionsModule.cs` 1390-1403 and 1443-1518), both of which read
        // `m_bypassPermissions` first, and every one of the six ran with it off.
        // A rig with none keeps the store's own default, because the agent arm's
        // two gates are the cap's and not the scene's (the two `save_offer` guard
        // arms read `permissions_bypass`) and no case this row did not add would
        // answer differently under it.
        let held_objects = !objects.is_empty();
        let frame = Arc::new(
            ferroan_scene::TerrainFrame::with_objects(None, Arc::new(objects), None)
                .expect("a region with no heightmap still starts a frame"),
        );
        if held_objects {
            frame.set_bypass_permissions(bypass);
        }
        let feed = save_viewer(&frame, save_agent(), "Saver").await;
        let stranger_feed = save_viewer(&frame, save_stranger(), "Stranger").await;
        let caps = Arc::new(FetchCaps {
            inventory: Some(inventory),
            assets,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: bypass,
            script_editors,
            script_engine_choice: engine_choice,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: caps_base.clone(),
            frame: std::sync::OnceLock::new(),
            inventory_access,
        });
        caps.bind_frame(Arc::clone(&frame));
        let gate = save_gate();
        caps.bind_staff(gate.clone());
        // The nine saver names `caps_policy::cap_grants` grants from the block,
        // in the pin's own order: Q857's two agent names, Q929's four and Q896's
        // three task names. A rig that granted only the two Q857 built would
        // answer a seed with two paths and send every case on one of the four
        // caps Q929 added to whichever of those two it picked. The two
        // script-task names are granted although this row refuses what they
        // reach, so that the rig's region and the shipped one answer the same
        // seed: a seed that refused them would answer at the listener rather
        // than at the cap, and the refusal the recording carries would be the
        // wrong one's.
        let mut grants = ferroan_client::CapGrantSet::default();
        for name in [
            "UpdateNotecardAgentInventory",
            "UpdateNotecardTaskInventory",
            "UpdateAnimSetAgentInventory",
            "UpdateScriptAgent",
            "UpdateSettingsAgentInventory",
            "UpdateMaterialAgentInventory",
            "UpdateGestureAgentInventory",
            "UpdateScriptTask",
            "UpdateScriptTaskInventory",
        ] {
            grants.grant(name, ferroan_client::CapTarget::Local);
        }
        let registry = ferroan_client::CapsRegistry::with_grants(
            &format!("{caps_base}/"),
            grants,
            Some(caps.service()),
        )
        .unwrap();
        caps.bind_uploader_routes(registry.uploader_routes());
        let seed = "/CAPS/00000008570000/";
        registry.register_agent(seed, save_agent()).unwrap();
        // The second agent has to be registered too: a waiting-saver path is
        // granted against the agent's own seed, so one agent's bound cannot be
        // told from an unregistered one without it.
        registry
            .register_agent("/CAPS/00000008580000/", save_stranger())
            .unwrap();
        let app = registry.router();
        // The peer the completion is matched against comes from the
        // connection, so the rig has to install it the way the region's own
        // server does.
        tokio::spawn(async move {
            axum::serve(
                caps_listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap();
        });
        SaveRig {
            caps,
            mock,
            base: caps_base,
            seed: seed.to_owned(),
            frame,
            feed,
            stranger_feed,
            gate,
        }
    }

    /// The offer at `cap`, and the uploader path it named. The path comes
    /// from this handler's own answer; the test uses it as a request address,
    /// never as an expected value.
    async fn offered_save(rig: &SaveRig, cap: &str, peer: Option<std::net::IpAddr>) -> String {
        offered_save_request(
            rig,
            cap,
            peer,
            save_request(save_item_id(), Uuid::nil(), ""),
        )
        .await
    }

    /// [`offered_save`] for a request the test builds itself, which is how a
    /// test names a compile target: `offered_save` always names the empty one.
    async fn offered_save_request(
        rig: &SaveRig,
        cap: &str,
        peer: Option<std::net::IpAddr>,
        request: Vec<u8>,
    ) -> String {
        let answer = rig
            .caps
            .handle(save_exchange(save_agent(), cap, "/seed", request, peer))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let reply = from_xml(&answer.body).unwrap();
        assert_eq!(reply.get("state").as_str(), "upload");
        let url = reply.get("uploader").as_str().to_owned();
        url.strip_prefix(&rig.base)
            .unwrap_or_else(|| panic!("the offer names a path under its own base: {url}"))
            .to_owned()
    }

    /// The bytes to the uploader path an offer named, and the save's completion.
    /// The peer is the address the offer came from, which
    /// `UpdateItemAsset.process` (398-402) compares against
    /// `uploader.m_remoteAdress` (125), so it has to be the same one.
    async fn saved(rig: &SaveRig, path: &str) -> Llsd {
        let answer = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                path,
                b"llsl text".to_vec(),
                Some(std::net::IpAddr::from([127, 0, 0, 1])),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        from_xml(&answer.body).unwrap()
    }

    /// The whole path over the wire for a notecard: the offer names a fresh
    /// uploader path, the bytes go to it, and the answer is the save's own
    /// completion (`UpdateItemAsset.cs` 116-138, then 416-465 behind
    /// `InventoryAccessModule.cs` 322-420).
    #[tokio::test]
    async fn a_saved_notecard_stores_its_asset_and_repoints_the_item() {
        let rig = save_rig(vec![SaveItem::Notecard, SaveItem::Notecard]).await;
        let http = save_http();
        let paths = rig.names(&http).await;
        assert_ne!(
            paths.script, paths.notecard,
            "each name gets its own path (166-169)"
        );

        let offer = post_llsd(
            &http,
            &paths.notecard,
            &save_request(save_item_id(), Uuid::nil(), ""),
        )
        .await;
        assert_eq!(
            offer.len(),
            3,
            "uploader, state and upload_price: `data` and `error` stay null and \
             SerialiseLLSDReply omits them (LLSDHelpers.cs 82, 108-113)"
        );
        assert_eq!(offer.get("state").as_str(), "upload");
        assert_eq!(
            offer.get("upload_price").as_i32(),
            0,
            "the class default: 120-122 sets only uploader and state"
        );
        let uploader = offer.get("uploader").as_str().to_owned();
        assert!(
            uploader.starts_with(&rig.base),
            "the URL is the cap's own host and port plus the path (118-119)"
        );
        let offered: Uuid = uploader[rig.base.len()..]
            .trim_start_matches('/')
            .parse()
            .unwrap();
        assert_ne!(
            offered,
            Uuid::nil(),
            "GetNewCapPath mints UUID.Random() (166-169)"
        );

        let (status, bytes) = post_bytes(&http, &uploader, b"the saved bytes").await;
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
        let complete = from_xml(&bytes).unwrap();
        assert_eq!(
            complete.len(),
            7,
            "LLSDAssetUploadComplete's seven fields (LLSDAssetUploadComplete.cs \
             34-50), `error` skipped as null"
        );
        assert_eq!(complete.get("state").as_str(), "complete");
        let new_asset = complete.get("new_asset").as_uuid();
        assert_ne!(new_asset, Uuid::nil());
        assert_ne!(
            new_asset,
            save_old_asset(),
            "Scene.CreateAsset mints UUID.Random() (Scene.Inventory.cs 1650-1657)"
        );
        assert_eq!(
            complete.get("new_inventory_item").as_uuid(),
            save_item_id(),
            "453 answers the item the save repointed"
        );
        assert_eq!(complete.get("new_next_owner_mask").as_i32(), 0);
        assert_eq!(complete.get("new_group_mask").as_i32(), 0);
        assert_eq!(complete.get("new_everyone_mask").as_i32(), 0);
        assert_eq!(complete.get("inventory_item_flags").as_i32(), 0);

        let stored = rig.mock.stored_asset();
        assert_eq!(
            stored.id, new_asset,
            "the store carries the id the reply answers"
        );
        assert_eq!(
            stored.name, "the notecard",
            "CreateAsset takes the item's own name (Scene.Inventory.cs 1652)"
        );
        assert_eq!(
            stored.description, "what it says",
            "and its own description (1654)"
        );
        assert_eq!(
            stored.type_code, 7,
            "and its own asset type, not the cap's (412)"
        );
        assert_eq!(
            stored.creator_id,
            save_agent().to_string(),
            "and the saving agent as creator (412)"
        );
        assert_eq!(stored.data, b"the saved bytes".as_slice());
        assert!(
            !stored.local && !stored.temporary,
            "a stored asset is neither (412)"
        );
        assert_eq!(stored.upload_attempts, 0);

        assert_eq!(
            rig.mock.paths(),
            ["/xinventory", "/xinventory", "/assets/", "/xinventory"],
            "the offer's read, the save's read (324), the store (414) and the \
             write (416)"
        );
        let forms = rig.mock.forms();
        assert_eq!(form_field(&forms[0], "METHOD"), "GETITEM");
        assert_eq!(
            form_field(&forms[0], "PRINCIPAL"),
            save_agent().to_string(),
            "324 reads under the agent"
        );
        assert_eq!(
            form_field(&forms[0], "ID"),
            save_item_id().to_string(),
            "and for the item the cap named"
        );
        assert_eq!(form_field(&forms[2], "METHOD"), "UPDATEITEM");
        assert_eq!(form_field(&forms[2], "ID"), save_item_id().to_string());
        assert_eq!(
            form_field(&forms[2], "AssetID"),
            new_asset.to_string(),
            "413 repoints the item at the new asset"
        );
        assert_eq!(
            form_field(&forms[2], "AssetType"),
            "7",
            "416 writes the item back with its own type"
        );
    }

    /// The script cap runs the same two phases and stores an `LSLText` asset
    /// (`UpdateItemAsset.cs` 31-34 passes `AssetType.LSLText`).
    #[tokio::test]
    async fn a_saved_script_stores_an_lsl_text_asset() {
        let rig = save_rig(vec![SaveItem::Script, SaveItem::Script]).await;
        let http = save_http();
        let paths = rig.names(&http).await;
        let offer = post_llsd(
            &http,
            &paths.script,
            &save_request(save_item_id(), Uuid::nil(), "mono"),
        )
        .await;
        assert_eq!(offer.get("state").as_str(), "upload");
        let uploader = offer.get("uploader").as_str().to_owned();
        let (status, bytes) = post_bytes(&http, &uploader, b"llsl text").await;
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
        let complete = from_xml(&bytes).unwrap();
        assert_eq!(complete.get("state").as_str(), "complete");
        let stored = rig.mock.stored_asset();
        assert_eq!(stored.type_code, 10, "AssetType.LSLText");
        assert_eq!(stored.name, "the script");
        assert_eq!(stored.description, "what it does");
        assert_eq!(complete.get("new_asset").as_uuid(), stored.id);
        assert_eq!(complete.get("new_inventory_item").as_uuid(), save_item_id());
    }

    /// The compile target a script save named, kept in the item's flags
    /// (`Scene.Inventory.cs` 721-731 over `ScriptCompileTarget.cs` 99-120).
    ///
    /// Both recorded script cases miss this. `script` names "mono", which
    /// `Parse` (123-133) reads as no target and `WithTarget` (156-165) leaves the
    /// flags at what they were; `script-without-a-target` names none at all, so
    /// 101-102 returns. Each starts and finishes with flags 0 and 727-728
    /// answers before either writes. The targets below are the ones the
    /// editor's Lua entries send, and they change the flags.
    ///
    /// The mock answers `GETITEM` from a queue of seeded rows, so the re-read at
    /// 723 hands back the item as it was seeded rather than as 416 repointed it,
    /// and the second write carries the old asset id where the pin's service —
    /// which stores at 416 before 723 reads — would carry the new one. The flags
    /// are the field under test, and they are the item's own.
    #[tokio::test]
    async fn a_script_save_keeps_the_compile_target_the_editor_named() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        for (target, flags) in [
            ("luau", 1u32),
            ("lsl-luau", 0x0100_0000),
            ("LUAU", 1),
            ("  lsl-luau  ", 0x0100_0000),
        ] {
            let rig = save_rig(vec![SaveItem::Script; 3]).await;
            let path = offered_save_request(
                &rig,
                "UpdateScriptAgent",
                Some(loopback),
                save_request(save_item_id(), Uuid::nil(), target),
            )
            .await;
            let complete = saved(&rig, &path).await;
            assert_eq!(complete.get("state").as_str(), "complete", "{target:?}");
            let writes = rig.mock.writes();
            assert_eq!(
                writes.len(),
                2,
                "{target:?}: 416 repoints the item and 730 keeps its target"
            );
            assert_eq!(
                form_field(&writes[0], "Flags"),
                "0",
                "{target:?}: 416 writes the flags the item had"
            );
            assert_eq!(
                form_field(&writes[1], "ID"),
                save_item_id().to_string(),
                "{target:?}: 723 re-read the item the save repointed"
            );
            assert_eq!(
                form_field(&writes[1], "Flags"),
                flags.to_string(),
                "{target:?}: 726 applied the rule and 729 stored what it gave"
            );
            // 449-456 answers the class default and reads neither the item nor
            // its flags, so the completion names no target either.
            assert_eq!(complete.get("inventory_item_flags").as_u64(), 0);
        }
    }

    /// 416's own throw: the item's write failing takes 755-756 with it, the way
    /// 414's does. A script saved under a target that moves a bit, with the
    /// inventory service answering the `UPDATEITEM` at 416 with a request that
    /// fails rather than a value. The document is stored, the repointing is made
    /// and fails, and because nothing between 416 and the caller catches the
    /// throw the scene never reaches `StoreScriptCompileTarget` — so the
    /// repointing is the only `UPDATEITEM` that reaches the service, carrying the
    /// new asset id 413 put on the item and the flags the item had, and the 723
    /// re-read a compile target would cost never happens.
    ///
    /// The other two rows are the control. A **refusal** is a value the service
    /// returns, not a throw: `UpdateItem` answers `False`, `check_return` reads
    /// it as `Ok(false)`, and 412-420 reads the result neither way, so 416 ran
    /// and 755-756 follows it exactly as it does under an admitted write. One
    /// that skipped the compile target for a refusal as well would pass the
    /// first row and fail these; one that discarded the failure — the shape this
    /// test was written against — would pass the last two and fail the first.
    #[tokio::test]
    async fn a_script_save_whose_inventory_write_fails_stores_no_compile_target() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        for (write, expected) in [
            (InventoryWrite::Fails, 1usize),
            (InventoryWrite::Refuses, 2),
            (InventoryWrite::Admits, 2),
        ] {
            let rig = save_rig_full(
                vec![SaveAnswer::Kind(SaveItem::Script); 3],
                SaveRigOptions {
                    update: write,
                    ..SaveRigOptions::default()
                },
            )
            .await;
            let path = offered_save_request(
                &rig,
                "UpdateScriptAgent",
                Some(loopback),
                save_request(save_item_id(), Uuid::nil(), "luau"),
            )
            .await;
            let complete = saved(&rig, &path).await;
            // D-Q857: the completion is answered whatever the write returned,
            // and 419's id goes out either way.
            assert_eq!(complete.get("state").as_str(), "complete", "{write:?}");
            let new_asset = complete.get("new_asset").as_uuid();
            assert_ne!(new_asset, Uuid::nil(), "{write:?}");
            let writes = rig.mock.writes();
            assert_eq!(
                writes.len(),
                expected,
                "{write:?}: 416's throw takes 755-756 with it, a refusal does not"
            );
            assert_eq!(
                form_field(&writes[0], "AssetID"),
                new_asset.to_string(),
                "{write:?}: 413 repointed the item before 416 wrote it"
            );
            assert_eq!(
                form_field(&writes[0], "Flags"),
                "0",
                "{write:?}: 416 writes the flags the item had, not a target's"
            );
            if write == InventoryWrite::Fails {
                // The failed 416 write is the last call the save made: the offer's
                // read, the module's, the store and the write that took 755-756
                // with it, and no third read for a compile target never stored.
                assert_eq!(
                    rig.mock.paths(),
                    vec!["/xinventory", "/xinventory", "/assets/", "/xinventory"],
                    "the throw at 416 skips the 723 re-read"
                );
            }
        }
    }

    /// A script a previous save already marked Lua, saved as Lua again: 726 gives
    /// the flags the item has and 727-728 returns, so the repointing is the only
    /// write.
    #[tokio::test]
    async fn a_compile_target_an_item_already_carries_writes_nothing_a_second_time() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let rig = save_rig(vec![SaveItem::ScriptLuau; 3]).await;
        let path = offered_save_request(
            &rig,
            "UpdateScriptAgent",
            Some(loopback),
            save_request(save_item_id(), Uuid::nil(), "luau"),
        )
        .await;
        let complete = saved(&rig, &path).await;
        assert_eq!(complete.get("state").as_str(), "complete");
        assert_eq!(rig.mock.writes().len(), 1, "726 changed no bit");
    }

    /// A script carrying a saved engine choice, over the rule's three outcomes
    /// on a real item: a Lua target is kept and the choice goes with it
    /// (115-119), an engine target replaces the choice and clears any Lua target
    /// (104-113), and an engine target naming the engine the item already carries
    /// changes nothing (727-728).
    #[tokio::test]
    async fn a_saved_engine_choice_is_cleared_replaced_or_already_there() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        for (target, flags) in [
            // The Lua subtype survives the choice being cleared out of bits 25
            // to 27, so the item ends at 1 rather than at nothing.
            ("luau", Some("1")),
            ("engine:InWorldz.Phlox", Some("67108864")),
            ("engine:YEngine", None),
        ] {
            let rig = save_rig(vec![SaveItem::ScriptEngine; 3]).await;
            let path = offered_save_request(
                &rig,
                "UpdateScriptAgent",
                Some(loopback),
                save_request(save_item_id(), Uuid::nil(), target),
            )
            .await;
            let complete = saved(&rig, &path).await;
            assert_eq!(complete.get("state").as_str(), "complete", "{target}");
            let writes = rig.mock.writes();
            match flags {
                Some(flags) => {
                    assert_eq!(writes.len(), 2, "{target}: 730 wrote the flags");
                    assert_eq!(form_field(&writes[1], "Flags"), flags, "{target}");
                }
                None => assert_eq!(writes.len(), 1, "{target}: 727-728 returned"),
            }
        }
    }

    /// A script's asset type under an inventory type no arm matches. The offer
    /// admits it, because `ItemAssetType` (145-155) reads the asset type alone;
    /// the save's switch falls through to the store with no permission check and
    /// no alert (337); and `StoreScriptCompileTarget` (724-725) leaves the item
    /// alone, because its `InvType` is not a script's. One write, the
    /// repointing, and an empty feed: the recording's `an-inconsistent-item`
    /// carries both of its alert lists empty as well.
    #[tokio::test]
    async fn a_compile_target_is_left_alone_on_an_item_that_is_not_a_script() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let rig = save_rig(vec![SaveItem::ScriptOfAnotherType; 3]).await;
        let path = offered_save_request(
            &rig,
            "UpdateScriptAgent",
            Some(loopback),
            save_request(save_item_id(), Uuid::nil(), "luau"),
        )
        .await;
        let complete = saved(&rig, &path).await;
        assert_eq!(complete.get("state").as_str(), "complete");
        let writes = rig.mock.writes();
        assert_eq!(writes.len(), 1, "724-725 returned before 726");
        assert_eq!(form_field(&writes[0], "Flags"), "0");
        // The fall-through the doc above claims, read off the feed rather than
        // asserted in prose: at `inv_type` 7 the notecard arm would run, pass
        // `can_edit_item` and send "Notecard updated", so this is the assertion
        // that tells the two seeds apart.
        assert!(
            rig.alerts().await.is_empty(),
            "337 has no arm for 6, so neither the check nor an alert runs"
        );
    }

    /// The offer reads `target` for a script only (68) and the save keeps it for
    /// a script item alone (724-725), so at the notecard cap the two gates point
    /// the same way and this witnesses the outcome — a notecard save stores no
    /// target — rather than which of the two answered.
    #[tokio::test]
    async fn a_notecard_save_stores_no_compile_target() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let rig = save_rig(vec![SaveItem::Notecard; 3]).await;
        let path = offered_save_request(
            &rig,
            "UpdateNotecardAgentInventory",
            Some(loopback),
            save_request(save_item_id(), Uuid::nil(), "luau"),
        )
        .await;
        let complete = saved(&rig, &path).await;
        assert_eq!(complete.get("state").as_str(), "complete");
        assert_eq!(rig.mock.writes().len(), 1, "416 wrote and nothing followed");
    }

    /// One row of the offer's refusal table: the cap name, the items the mock
    /// serves, the request body, how far the item is read before the refusal,
    /// the message the pin answers and what the case is called.
    type SaveRefusal = (
        &'static str,
        Vec<SaveItem>,
        Vec<u8>,
        usize,
        &'static str,
        &'static str,
    );

    /// The refusals the offer makes before it mints a path
    /// (`UpdateItemAsset.cs` 73-80 and 107-114). Each answers the bare
    /// `LLSDAssetUploadError` map with `UUID.Zero` as its identifier, and no
    /// path is left waiting.
    #[tokio::test]
    async fn an_offer_refuses_what_it_cannot_save() {
        let cases: Vec<SaveRefusal> = vec![
            (
                "UpdateNotecardAgentInventory",
                vec![],
                save_request(Uuid::nil(), Uuid::nil(), ""),
                0,
                "failed to recode request",
                "a request that names no item",
            ),
            (
                "UpdateNotecardAgentInventory",
                vec![SaveItem::Refused],
                save_request(save_item_id(), Uuid::nil(), ""),
                1,
                "item not found",
                "an item the service will not answer",
            ),
            (
                "UpdateNotecardAgentInventory",
                vec![SaveItem::OtherOwned],
                save_request(save_item_id(), Uuid::nil(), ""),
                1,
                "item not found",
                "an item another agent owns",
            ),
            (
                "UpdateNotecardAgentInventory",
                vec![SaveItem::WrongType],
                save_request(save_item_id(), Uuid::nil(), ""),
                1,
                "item is not of this type",
                "an item of another type",
            ),
            (
                "UpdateScriptAgent",
                vec![SaveItem::Notecard],
                save_request(save_item_id(), Uuid::nil(), "mono"),
                1,
                "item is not of this type",
                "a notecard offered at the script cap",
            ),
        ];
        for (cap, items, body, reads, message, why) in cases {
            let rig = save_rig(items).await;
            let answer = rig
                .caps
                .handle(save_exchange(save_agent(), cap, "/seed", body, None))
                .await;
            assert_eq!(answer.status, StatusCode::OK, "{why}");
            let reply = from_xml(&answer.body).unwrap();
            assert_eq!(reply.len(), 2, "{why}");
            assert_eq!(reply.get("message").as_str(), message, "{why}");
            assert_eq!(
                reply.get("identifier").as_uuid(),
                Uuid::nil(),
                "{why}: every offer refusal carries UUID.Zero (77, 89, 98, 111)"
            );
            assert!(
                rig.caps.save.lock().unwrap().is_empty(),
                "{why}: no path waits behind a refusal"
            );
            assert_eq!(
                rig.mock.paths().len(),
                reads,
                "{why}: the item is read only as far as the refusal needs"
            );
        }
    }

    /// The three refusals the handler makes before the delegate runs
    /// (`SimpleOSDMapHandler.Handle`): a body it will not deserialize and a
    /// body that is not a map each answer a bare 400 with no body of its own,
    /// and a verb other than the one it registered answers the 404 the
    /// listener answers. None of the three reads the item or mints a path.
    #[tokio::test]
    async fn an_offer_the_handler_refuses_never_reaches_the_delegate() {
        let cases: Vec<(&str, &str, Vec<u8>, StatusCode)> = vec![
            (
                "a body that will not deserialize",
                "POST",
                b"not llsd at all".to_vec(),
                StatusCode::BAD_REQUEST,
            ),
            (
                "a body that deserializes to no map",
                "POST",
                b"<llsd><array><integer>1</integer></array></llsd>".to_vec(),
                StatusCode::BAD_REQUEST,
            ),
            (
                "a verb the handler did not register",
                "GET",
                b"<llsd><map/></llsd>".to_vec(),
                StatusCode::NOT_FOUND,
            ),
        ];
        for (why, method, body, status) in cases {
            let rig = save_rig(vec![SaveItem::Notecard]).await;
            let answer = rig
                .caps
                .handle(CapExchange {
                    method: method.to_owned(),
                    ..save_exchange(
                        save_agent(),
                        "UpdateNotecardAgentInventory",
                        "/seed",
                        body,
                        None,
                    )
                })
                .await;
            assert_eq!(answer.status, status, "{why}");
            assert!(answer.body.is_empty(), "{why}: no body of its own");
            assert!(
                rig.caps.save.lock().unwrap().is_empty(),
                "{why}: no path waits"
            );
            assert!(
                rig.mock.paths().is_empty(),
                "{why}: the delegate never ran, so the item was never read"
            );
        }
    }

    /// Serialises the three tests that share the process-global
    /// `region.save-task-requests` counter, which `limit_hits` documents as a
    /// floor and never as an exact count. One of them needs the exact count and
    /// has no other witness for it: `unserved_task_request` answers the same 200
    /// and the same `object not found` as the frame's own refusal does, so a
    /// status, a body and an empty uploader list cannot tell the two apart, and
    /// the counter alone witnesses that the read reached the frame.
    /// `the_script_task_name_is_refused_and_counted` and its legacy twin raise
    /// that counter by design, Cargo runs one binary's tests on parallel threads,
    /// and an increment landing between the two reads fails the exact assertion.
    /// `AGENT_UPLOAD_PROOF` and this crate's `estate_fanout.rs` `DIAG_SERIAL` are
    /// the same guard for the same reason. This one is `tokio`'s mutex and not
    /// `std`'s because the critical section holds the cap's await point, which is
    /// the reason `DIAG_SERIAL` gives for its own shape.
    static SAVE_TASK_REQUEST_PROOF: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// The four encodings `OSDParser.Deserialize(httpRequest.InputStream)`
    /// dispatches on, each spelling the same offer and all reaching the
    /// delegate (Q880). The offer read XML alone, so headered notation,
    /// headered binary and LLSD JSON were a bare 400 where the pin casts the
    /// value to a map and takes it through to the offer. The routing is
    /// `fixtures/region-write/cases/sniff.txt`, which records the pin answering
    /// `parsed=Map` to each of the three and to the XML control beside them.
    ///
    /// The binary arm is spliced and not written by `to_binary_framed`, whose
    /// header is the **unspaced** `<?llsd/binary?>` the pin's own serializer
    /// emits and which names no arm on either side; `binary-framed` in that
    /// table is the row recording it, and `binary-spaced-header` the one
    /// parsing.
    #[tokio::test]
    async fn a_save_offer_in_any_of_the_four_encodings_reaches_the_delegate() {
        let item = save_item_id();
        let mut offer = Llsd::new_map();
        offer.insert("item_id", item);
        let mut binary = b"<? llsd/binary ?>\n".to_vec();
        binary.extend_from_slice(&ferroan_llsd::to_binary(&offer));
        let bodies = [
            ("xml", to_xml(&offer)),
            (
                "notation",
                ferroan_llsd::to_notation_full(&offer).into_bytes(),
            ),
            ("binary", binary),
            // The fourth arm reads what a viewer sends and this crate writes no
            // JSON, so the body is spelled the way `object_costs`' own four
            // encoding rows spell theirs: the dashed uuid in quotes.
            ("json", format!("{{\"item_id\":\"{item}\"}}").into_bytes()),
        ];
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        for (name, body) in bodies {
            let rig = save_rig(vec![SaveItem::Notecard]).await;
            let path =
                offered_save_request(&rig, "UpdateNotecardAgentInventory", Some(loopback), body)
                    .await;
            assert!(
                !path.is_empty(),
                "{name}: the offer named an uploader behind its own base"
            );
            assert!(
                !rig.caps.save.lock().unwrap().is_empty(),
                "{name}: and the path it named is waiting"
            );
        }
    }

    /// A JSON body the sniff frames no reader for is read by LitJson, and `{}`
    /// is the map the handler casts at `SimpleOSDMapHandler.cs` 99: the offer
    /// runs, reads no item id, and its own refusal — `failed to recode request`
    /// against `UUID.Zero` (`UpdateItemAsset.cs` 57-61, 73-80) — goes out as a
    /// 200. An XML-only reader answers the same body a bare 400, which is Q880's
    /// first ground; `sniff json-empty-object` is the pin's half of it.
    ///
    /// A JSON value that is not a map answers the same bare 400 from two
    /// routes, and the table names both. `sniff json-list` parses to an
    /// Array, so the cast at 99 throws on it; `sniff json-bare-string`
    /// raises a `JsonException` inside `Deserialize`, so the cast never
    /// runs. Both land in the handler's `catch` at 101-105, which sets no
    /// body, and that is the 400 both readers give.
    #[tokio::test]
    async fn a_json_offer_that_is_a_map_is_read_and_one_that_is_not_is_refused() {
        let rig = save_rig(vec![SaveItem::Notecard]).await;
        for body in [r#"{"a": 1}"#.to_owned(), "{}".to_owned()] {
            let answer = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "UpdateNotecardAgentInventory",
                    "/seed",
                    body.clone().into_bytes(),
                    None,
                ))
                .await;
            assert_eq!(answer.status, StatusCode::OK, "{body}");
            let reply = from_xml(&answer.body).unwrap();
            assert_eq!(
                reply.get("message").as_str(),
                "failed to recode request",
                "{body}"
            );
            assert_eq!(
                reply.get("identifier").as_uuid(),
                Uuid::nil(),
                "{body}: every offer refusal carries UUID.Zero (77, 89, 98, 111)"
            );
            assert!(
                rig.caps.save.lock().unwrap().is_empty(),
                "{body}: no path waits behind a refusal"
            );
            assert!(
                rig.mock.paths().is_empty(),
                "{body}: the item is never read, because the refusal precedes the read"
            );
        }
        for body in ["[]".to_owned(), "\"a string\"".to_owned()] {
            let answer = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "UpdateNotecardAgentInventory",
                    "/seed",
                    body.clone().into_bytes(),
                    None,
                ))
                .await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{body}");
            assert!(answer.body.is_empty(), "{body}: no body of its own");
        }
    }

    /// A `task_id` belongs to the object arm (`UpdateItemAsset.cs` 66-104 and
    /// `Scene.Inventory.cs` 760-772), and Q896 serves its notecard half. The
    /// rig's frame holds no such prim, so the gate answers the refusal the pin
    /// answers for one it cannot find: "object not found" with a zero
    /// identifier, a 200 and not a miss, because the pin answers every one of
    /// these refusals 200 with an `LLSDAssetUploadError`. It answers it without
    /// reporting under `region.save-task-requests`, which is the readout for a
    /// request the region could not carry to the frame at all, and this one was
    /// carried.
    #[tokio::test]
    async fn a_task_bearing_save_reaches_the_frames_gate() {
        let rig = save_rig(vec![SaveItem::Notecard]).await;
        let _proof = SAVE_TASK_REQUEST_PROOF.lock().await;
        let before = limit_hits(ferroan_diag::REGION_SAVE_TASK_REQUESTS);
        let answer = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "UpdateNotecardAgentInventory",
                "/seed",
                save_request(save_item_id(), Uuid::from_u128(0x7e5), ""),
                None,
            ))
            .await;
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            "<llsd><map><key>message</key><string>object not found</string>\
             <key>identifier</key>\
             <uuid>00000000-0000-0000-0000-000000000000</uuid></map></llsd>"
        );
        assert!(
            rig.caps.save.lock().unwrap().is_empty(),
            "nothing waits behind a refused request"
        );
        assert!(
            rig.mock.paths().is_empty(),
            "and the item is never read, because the object arm is the one that \
             would save it"
        );
        assert_eq!(
            limit_hits(ferroan_diag::REGION_SAVE_TASK_REQUESTS),
            before,
            "the frame served the read, so there is no unserved request to report"
        );
    }

    /// The same request under the name Q896 grants for it, and the same answer:
    /// `UpdateNotecardTaskInventory` (254) and `UpdateNotecardAgentInventory`
    /// (253) are one `SimpleOSDMapHandler` and one delegate at the pin, and the
    /// arm is chosen by the `task_id` and not by the name.
    #[tokio::test]
    async fn the_task_inventory_notecard_name_reaches_the_same_arm() {
        let rig = save_rig(vec![SaveItem::Notecard]).await;
        let answer = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "UpdateNotecardTaskInventory",
                "/seed",
                save_request(save_item_id(), Uuid::from_u128(0x7e5), ""),
                None,
            ))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert!(String::from_utf8_lossy(&answer.body).contains("object not found"));
        assert!(rig.caps.save.lock().unwrap().is_empty());
    }

    /// The two script-task names this row grants and does not serve
    /// (`BunchOfCaps.cs` 277-281 register them behind
    /// `TaskScriptUpdatedCall`, whose save ends in `CreateScriptInstanceEr`).
    /// One is [`a_script_task_name_is_refused_and_counted`] under each name,
    /// because the two are separate registrations at the pin and a name that
    /// lost its grant would answer at the listener and not at the cap.
    #[tokio::test]
    async fn the_script_task_name_is_refused_and_counted() {
        a_script_task_name_is_refused_and_counted("UpdateScriptTask").await;
    }

    #[tokio::test]
    async fn the_legacy_script_task_name_is_refused_and_counted() {
        a_script_task_name_is_refused_and_counted("UpdateScriptTaskInventory").await;
    }

    /// A request under either name is answered the way the pin answers a
    /// `GetSceneObjectPart` that finds no part: a 200 carrying an
    /// `LLSDAssetUploadError` "object not found" and a zero identifier
    /// (`UpdateItemAsset.cs` 84-86, 269-272), and never a status of its own.
    /// Nothing waits behind it — no uploader is minted — and the item is never
    /// read, because the refusal happens before the frame is asked.
    ///
    /// `region.save-task-requests` is the readout for a request Ferroan did not
    /// carry to the frame at all, which is what these two are. The counter is
    /// process-wide, so this takes `SAVE_TASK_REQUEST_PROOF` before reading it
    /// and the assertion stays a floor: the one test that needs an exact count is
    /// `a_task_bearing_save_reaches_the_frames_gate`, and this lock is what makes
    /// its exactness sound rather than a race against these two.
    async fn a_script_task_name_is_refused_and_counted(name: &str) {
        let rig = save_rig(vec![SaveItem::Notecard]).await;
        let _proof = SAVE_TASK_REQUEST_PROOF.lock().await;
        let before = limit_hits(ferroan_diag::REGION_SAVE_TASK_REQUESTS);
        let answer = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                name,
                "/seed",
                save_request(save_item_id(), Uuid::from_u128(0x7e5), ""),
                None,
            ))
            .await;
        assert!(
            answer.handled,
            "{name}: a granted name is answered at the cap, not missed at the listener"
        );
        assert_eq!(answer.status, StatusCode::OK, "{name}");
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            "<llsd><map><key>message</key><string>object not found</string>\
             <key>identifier</key>\
             <uuid>00000000-0000-0000-0000-000000000000</uuid></map></llsd>",
            "{name}: the refusal the pin answers for a part it cannot find"
        );
        assert!(
            rig.caps.save.lock().unwrap().is_empty(),
            "{name}: nothing waits behind a refused request"
        );
        assert!(
            rig.mock.paths().is_empty(),
            "{name}: the item is never read, the arm refusing before the frame"
        );
        assert!(
            limit_hits(ferroan_diag::REGION_SAVE_TASK_REQUESTS) > before,
            "{name}: the readout names a request the region did not serve"
        );
    }

    /// The compile target the offer retains is bounded, and the bound refuses
    /// rather than cuts. [`MAX_SAVE_TARGET_UNITS`] holds why: the rule reads the
    /// whole text to decide a script's engine, so cutting one short decides a
    /// different engine, and an `engine:` target whose name falls past the bound
    /// names none where the pin names it. The bound measures the trimmed text,
    /// which is the text the rule reads, so a target whose only excess is
    /// whitespace is served as the pin serves it.
    #[tokio::test]
    async fn a_save_target_past_its_own_bound_is_refused_and_counted() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        // At the bound: the 21 units an engine name needs and 43 of padding,
        // which the trim leaves off.
        let padded = format!("engine:InWorldz.Phlox{}", " ".repeat(43));
        assert_eq!(
            padded.encode_utf16().count(),
            64,
            "the case is at the bound"
        );
        let rig = save_rig(vec![SaveItem::Script; 3]).await;
        let path = offered_save_request(
            &rig,
            "UpdateScriptAgent",
            Some(loopback),
            save_request(save_item_id(), Uuid::nil(), &padded),
        )
        .await;
        assert!(
            !rig.caps.save.lock().unwrap().is_empty(),
            "a target at the bound is retained and the offer is served"
        );
        assert_eq!(
            saved(&rig, &path).await.get("state").as_str(),
            "complete",
            "and the save it named runs"
        );

        // Past the bound, three ways, and each refuses before the item is read.
        // The label stands in for the text in the message: the first two are
        // long and the last is not printable on one line.
        for (label, target) in [
            (
                "an engine name the table cannot hold, past padding that keeps \
                 the prefix, which is the case a cut would answer with no engine",
                format!("engine:InWorldz.Phlox{}", "x".repeat(64)),
            ),
            ("a run of text no rule can read", "x".repeat(65)),
            (
                // U+1F600 sits outside the basic plane, so it counts two units a
                // character and 33 of them are 66.
                "a non-ASCII run that counts two units a character",
                "\u{1f600}".repeat(33),
            ),
        ] {
            assert!(
                target.encode_utf16().count() > MAX_SAVE_TARGET_UNITS,
                "{label}: the case has to be past the bound to be one"
            );
            let rig = save_rig(vec![SaveItem::Script; 3]).await;
            let before = limit_hits("region.save-compile-target");
            let answer = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "UpdateScriptAgent",
                    "/seed",
                    save_request(save_item_id(), Uuid::nil(), &target),
                    Some(loopback),
                ))
                .await;
            assert!(
                !answer.handled,
                "{label}: the miss, which the listener answers 404"
            );
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{label}");
            assert!(answer.body.is_empty(), "{label}");
            assert!(
                rig.caps.save.lock().unwrap().is_empty(),
                "{label}: nothing waits behind a refused offer"
            );
            assert!(
                rig.mock.paths().is_empty(),
                "{label}: the item is never read, the bound running first"
            );
            assert!(
                limit_hits("region.save-compile-target") > before,
                "{label}: the refusal reports through its own limit id"
            );
        }
    }

    /// The upload must arrive from the address the offer came from
    /// (`UpdateItemAsset.cs` 420-424). A different address, or none at all,
    /// is an empty 401, the item is never read, and the path is consumed as
    /// `Stop()` 418 already consumed it.
    #[tokio::test]
    async fn a_save_from_another_address_is_unauthorized() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let elsewhere = std::net::IpAddr::from([10, 0, 0, 1]);
        for (stored, arriving) in [
            (Some(loopback), Some(elsewhere)),
            (Some(loopback), None),
            (None, Some(loopback)),
            (None, None),
        ] {
            let rig = save_rig(vec![SaveItem::Notecard]).await;
            let path = offered_save(&rig, "UpdateNotecardAgentInventory", stored).await;
            let answer = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "",
                    &path,
                    b"bytes".to_vec(),
                    arriving,
                ))
                .await;
            assert_eq!(
                answer.status,
                StatusCode::UNAUTHORIZED,
                "{stored:?} against {arriving:?} (420-424)"
            );
            assert!(answer.body.is_empty(), "{stored:?} against {arriving:?}");
            assert_eq!(
                rig.mock.paths(),
                ["/xinventory"],
                "{stored:?} against {arriving:?}: only the offer's own read, and \
                 the save reaches no service"
            );
            let again = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "",
                    &path,
                    b"bytes".to_vec(),
                    stored,
                ))
                .await;
            // 418's `Stop()` runs before the address check, so the 401 above
            // already consumed the path and what answers now is the miss.
            assert_eq!(
                again.status,
                StatusCode::NOT_FOUND,
                "{stored:?} against {arriving:?}: Stop() 418 consumed the path"
            );
        }
    }

    /// A method other than POST against an outstanding uploader, read at the
    /// listener and not at the handler, because the two answers a listener can
    /// give differ on the wire and the recording cannot tell them apart.
    /// `SimpleBinaryHandler.Handle` (88-152) checks its method first and answers
    /// a bare 404, leaving the type null for `HttpResponse` to fill with its
    /// default (10, read at 262); the path is kept, because `Stop()` runs in
    /// `process` (418) and `process` never runs. A route miss answers the
    /// listener's own no-handler branch instead, which the same request with a
    /// content type reaches as a 200, so the status and the header together are
    /// what tell the handler's 404 apart from that branch. The offer route's own
    /// 404 for a wrong method is the recording's `get-offer` case, which carries
    /// no content type and so cannot make this distinction either.
    #[tokio::test]
    async fn a_wrong_method_against_an_outstanding_uploader_is_answered_by_the_handler() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let rig = save_rig(vec![SaveItem::Notecard, SaveItem::Notecard]).await;
        let http = save_http();
        let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
        let url = format!("{}{path}", rig.base);
        assert_eq!(
            rig.waiting(),
            1,
            "the uploader the two requests below are answered against"
        );

        // 91: the method is the handler's first check, so neither GET nor PUT
        // reaches `process` and neither consumes the path.
        for method in ["get", "put"] {
            let response = if method == "get" {
                http.get(&url)
            } else {
                http.put(&url)
            }
            .header("content-type", "application/octet-stream")
            .send()
            .await
            .unwrap();
            let (status, wire) = wire_of(&response);
            let bytes = response.bytes().await.unwrap().to_vec();
            assert_eq!(status, 404, "{method} against an outstanding uploader");
            assert_eq!(
                wire.as_deref(),
                Some("text/html;charset=UTF-8"),
                "{method}: the handler's own 404, which is the type the pin leaves \
                 null and `HttpResponse` fills"
            );
            assert!(bytes.is_empty(), "{method}: the 404 carries no body");
        }
        assert_eq!(rig.waiting(), 1, "and neither request consumed the path");

        // 418's `Stop()` never ran, so the save the two above refused to start
        // still completes on the same path.
        let (status, bytes, wire) =
            post_and_type(&http, &url, "application/octet-stream", b"llsl text").await;
        assert_eq!(
            status, 200,
            "the path the 404 kept is the path the save answers"
        );
        assert_eq!(
            wire.as_deref(),
            Some("text/html;charset=UTF-8"),
            "and the completion carries the same type"
        );
        assert_eq!(from_xml(&bytes).unwrap().get("state").as_str(), "complete");
        assert_eq!(rig.waiting(), 0, "which consumed it");
    }

    /// `SimpleBinaryHandler.Handle` (88-152) is the transport the uploader's
    /// `process` runs behind: `MaxDataSize = 10000000` (131) bounds it, a body
    /// of no bytes answers a bare 400 and one past the bound a bare 413, and
    /// both are answered before `process`, whose first act is `Stop()`. So
    /// neither consumes the path, and a body at the bound is saved, which is
    /// what tells the bound apart from a refusal of the save itself.
    #[tokio::test]
    async fn a_save_is_bounded_by_its_own_byte_count() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let rig = save_rig(vec![SaveItem::Notecard, SaveItem::Notecard]).await;
        let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
        let over = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                vec![0u8; MAX_SAVE_BODY + 1],
                Some(loopback),
            ))
            .await;
        assert_eq!(
            over.status,
            StatusCode::PAYLOAD_TOO_LARGE,
            "the transport answers 413 before the uploader runs"
        );
        assert!(
            over.body.is_empty(),
            "and the 413 carries no reply of its own"
        );
        assert_eq!(
            rig.mock.paths(),
            ["/xinventory"],
            "a body past the bound reaches no service beyond the offer's own read"
        );
        assert!(
            ferroan_diag::metrics().contains("region.save-upload-bytes"),
            "the bound reports through its own id"
        );
        let after = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                b"the bytes that follow".to_vec(),
                Some(loopback),
            ))
            .await;
        assert_eq!(after.status, StatusCode::OK, "the 413 left the path there");
        assert_eq!(
            from_xml(&after.body).unwrap().get("state").as_str(),
            "complete",
            "and the save that follows it is the pin's own"
        );

        let rig = save_rig(vec![SaveItem::Notecard, SaveItem::Notecard]).await;
        let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
        let none = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                Vec::new(),
                Some(loopback),
            ))
            .await;
        assert_eq!(none.status, StatusCode::BAD_REQUEST);
        assert!(none.body.is_empty(), "the 400 carries no reply of its own");
        let again = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                b"the bytes that follow".to_vec(),
                Some(loopback),
            ))
            .await;
        assert_eq!(again.status, StatusCode::OK, "the 400 left the path there");
        assert_eq!(
            from_xml(&again.body).unwrap().get("state").as_str(),
            "complete"
        );

        let rig = save_rig(vec![SaveItem::Notecard, SaveItem::Notecard]).await;
        let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
        let at = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                vec![0u8; MAX_SAVE_BODY],
                Some(loopback),
            ))
            .await;
        assert_eq!(at.status, StatusCode::OK);
        assert_eq!(
            from_xml(&at.body).unwrap().get("state").as_str(),
            "complete",
            "a body of exactly MaxDataSize is the pin's own limit and is saved"
        );
        assert_eq!(
            rig.mock.stored_asset().data.len(),
            MAX_SAVE_BODY,
            "and the store carries all of it"
        );
    }

    /// The save's own refusals, and only those three: no item (326-331), an
    /// item the agent does not own (333-334), and an item whose arm of the
    /// switch at 337 refuses it behind `m_bypassPermissions` (341-345 for a
    /// notecard, 352-356 for a script). Each answers the one error the pin
    /// writes when `OnUpLoad` returned `UUID.Zero` (`UpdateItemAsset.cs`
    /// 442-448), with the item's id as its identifier, and each consumes the
    /// path. A fourth gate the offer runs — the item's asset type — is not
    /// re-run here; `a_save_stores_an_item_whose_type_is_neither_caps_own`
    /// covers it.
    #[tokio::test]
    async fn a_save_refuses_what_the_item_is_not() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let cases: Vec<(Vec<SaveItem>, bool, InventoryWrite, &str)> = vec![
            (
                vec![SaveItem::Notecard, SaveItem::Refused],
                true,
                InventoryWrite::Admits,
                "the item is gone by the save",
            ),
            (
                vec![SaveItem::Notecard, SaveItem::OtherOwned],
                true,
                InventoryWrite::Admits,
                "the item is another agent's by the save",
            ),
            (
                vec![SaveItem::NoEdit, SaveItem::NoEdit],
                true,
                InventoryWrite::Admits,
                "the agent may not edit it",
            ),
        ];
        for (items, store, update, why) in cases {
            let rig = save_rig_with(
                items.into_iter().map(SaveAnswer::Kind).collect(),
                store,
                update,
                false,
            )
            .await;
            let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
            let answer = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "",
                    &path,
                    b"bytes".to_vec(),
                    Some(loopback),
                ))
                .await;
            assert_eq!(answer.status, StatusCode::OK, "{why}");
            let reply = from_xml(&answer.body).unwrap();
            assert_eq!(reply.len(), 2, "{why}");
            assert_eq!(
                reply.get("message").as_str(),
                "Failed to update inventory item asset",
                "{why}"
            );
            assert_eq!(
                reply.get("identifier").as_uuid(),
                save_item_id(),
                "{why}: 446 carries the item's id"
            );
            assert!(
                rig.caps.save.lock().unwrap().is_empty(),
                "{why}: the path is consumed"
            );
        }
    }

    /// What 412-419 answers when a service refuses (`InventoryAccessModule.cs`
    /// 412-419). The asset is created and the item repointed at it (413), then
    /// `Store` (414) and `UpdateItem` (416) run and **neither result is read**:
    /// 419 answers `asset.FullID` whatever either returned. A save whose store
    /// refused still answers `complete` with the asset id, and so does one whose
    /// inventory write did — which is why the item can keep pointing at the
    /// asset it had while the viewer is told the save completed.
    ///
    /// The mock's refusal is the one the pin's two services return when they
    /// refuse (`AssetService.cs` 177-180, `XInventoryService.cs` 659-675 and
    /// 678-704), which the region's clients report as `Ok(false)`, and the
    /// repoint stands: that is the pin's own outcome and the row compares
    /// against it. A refusal is a **200 carrying the service's own answer** —
    /// `AssetServerPostHandler.cs` 106-112 serializes `Store` and sets no status
    /// on that path — and the row that drives it is what keeps the two from
    /// collapsing: read a refusal as a failure and this row's fourth route and
    /// its `AssetID` go, and read a failure as a refusal and the three failure
    /// rows' two assertions go with it.
    ///
    /// A service that *fails* is a different outcome, and the last three rows
    /// here drive it. At the pin a database fault throws past 419 and past
    /// `process`'s unguarded `OnUpLoad` (440) to `SimpleBinaryHandler.Handle`
    /// 147-150, which answers a bare 500 with the path already consumed by
    /// `Stop()` (418) — and 416 never ran, so the item keeps the reference it
    /// had. Ferroan's client reports the failure as `Err`, and the row keeps the
    /// half of that the pin keeps: **no write reaches the inventory service at
    /// all**, so the persisted reference is the item's own. The status is the one
    /// place the two still differ and it is asserted as Ferroan's answer rather
    /// than compared.
    ///
    /// The three shapes of that failure are told apart because they reach the
    /// region differently, and only the middle one is a wire form of the pin's
    /// throw. `Unreachable` is an address nothing listens on, so the request
    /// never leaves. `Fails` is the service answering with a status and no
    /// document, which is what the pin's own fault looks like once the service
    /// sits behind HTTP: its handler catches nothing around `Store` (108, over
    /// `BaseStreamHandler.cs` 71), so the throw reaches the server's catch-all
    /// and sets 500 (`BaseHttpServer.cs` 870-880), and an outage, a proxy or a
    /// listener that is shutting down answers the same way. That row's POST is
    /// recorded, so it witnesses 414 posting a document the service never took
    /// **and** 416 never following — the reference the last working save left is
    /// the one kept, which is the loss the pin's throw avoids. `Absent` is the
    /// region with no asset client, which is a shipped configuration and not a
    /// broken one — `[AssetService]` naming no URI while `[InventoryService]`
    /// names one — and it reaches the same two writes and the same reference
    /// without a request to fail. The recording carries both pin shapes as
    /// `an-asset-store-that-refuses` and `an-asset-store-that-throws`, each with
    /// the reference the item was left pointing at, and
    /// `every_pinned_saved_item_case_replays_over_the_listener` replays the first
    /// and names the second for its status alone.
    /// [D-Q857](../../../docs/decisions/D-Q857-a-save-the-services-refuse-still-answers-the-new-asset-id.md)
    /// is the record of the decision.
    #[tokio::test]
    async fn a_save_answers_the_asset_id_whether_the_services_admit_it_or_not() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let cases: Vec<(AssetStore, InventoryWrite, &str)> = vec![
            (
                AssetStore::Admits,
                InventoryWrite::Admits,
                "the asset store admits the document",
            ),
            (
                AssetStore::Refuses,
                InventoryWrite::Admits,
                "the asset store refuses",
            ),
            (
                AssetStore::Admits,
                InventoryWrite::Refuses,
                "the inventory write refuses",
            ),
            (
                AssetStore::Refuses,
                InventoryWrite::Refuses,
                "and both at once",
            ),
            (
                AssetStore::Unreachable,
                InventoryWrite::Admits,
                "the asset service throws: the pin answers 500 and writes nothing, \
                 and this answers the completion and writes nothing",
            ),
            (
                AssetStore::Fails,
                InventoryWrite::Admits,
                "the asset service answered 503 with no document while the inventory \
                 service was reachable: the pin's throw behind HTTP, so 414 posted \
                 and 416 never ran",
            ),
            (
                AssetStore::Absent,
                InventoryWrite::Admits,
                "the region has an inventory service and no asset service URI at all",
            ),
        ];
        for (store, update, why) in cases {
            let rig = save_rig_full(
                vec![
                    SaveAnswer::Kind(SaveItem::Notecard),
                    SaveAnswer::Kind(SaveItem::Notecard),
                ],
                SaveRigOptions {
                    store,
                    update,
                    ..SaveRigOptions::default()
                },
            )
            .await;
            let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
            let answer = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "",
                    &path,
                    b"bytes".to_vec(),
                    Some(loopback),
                ))
                .await;
            assert_eq!(answer.status, StatusCode::OK, "{why}");
            let reply = from_xml(&answer.body).unwrap();
            assert_eq!(
                reply.get("state").as_str(),
                "complete",
                "{why}: 419 answers the id whatever either write returned"
            );
            let new_asset = reply.get("new_asset").as_uuid();
            assert_ne!(new_asset, Uuid::nil(), "{why}");
            // 414 posted the document the reply answers unless nothing answered
            // the request at all, and 416 ran only where the store took the
            // document or answered a refusal of its own. The last three rows are
            // the failure, and there the two writes it took with it are the point
            // of the row: the offer's read and the upload's re-read are the only
            // calls, no `UPDATEITEM` reaches the service, and so the reference
            // the service holds is the one the item was created with. That is the
            // half of the pin's throw at 414 that Ferroan keeps; the status above
            // is the half it does not. `Fails` is the row that tells the throw's
            // wire form from the refusal, so it carries both halves: the POST is
            // recorded, and the write is not.
            let posted = match store {
                AssetStore::Unreachable | AssetStore::Absent => false,
                AssetStore::Admits | AssetStore::Refuses | AssetStore::Fails => true,
            };
            let wrote = match store {
                AssetStore::Admits | AssetStore::Refuses => true,
                AssetStore::Unreachable | AssetStore::Fails | AssetStore::Absent => false,
            };
            if posted {
                assert_eq!(
                    rig.mock.stored_asset().id,
                    new_asset,
                    "{why}: 414 posted the document the reply answers"
                );
            }
            let mut routes = vec!["/xinventory", "/xinventory"];
            if posted {
                routes.push("/assets/");
            }
            if wrote {
                routes.push("/xinventory");
            }
            assert_eq!(
                rig.mock.paths(),
                routes,
                "{why}: 414 and 416 are reached, in that order"
            );
            let forms = rig.mock.forms();
            if wrote {
                assert_eq!(
                    form_field(&forms[2], "AssetID"),
                    new_asset.to_string(),
                    "{why}: 413 repointed the item before either write"
                );
            } else {
                assert_eq!(
                    forms.len(),
                    2,
                    "{why}: the offer's read and the upload's re-read, and nothing else"
                );
                assert!(
                    !forms.iter().any(|form| form.contains("METHOD=UPDATEITEM")),
                    "{why}: 416 never ran, so the item keeps the reference it had"
                );
            }
            assert!(
                rig.caps.save.lock().unwrap().is_empty(),
                "{why}: the path is consumed"
            );
        }
    }

    /// A save that arrives after the avatar left, and one that arrives with no
    /// inventory-access module registered. Both are refused by
    /// `Scene.CapsUpdateItemAsset` (743-758) before it reaches the module, and
    /// both answer the `UUID.Zero` that `ItemUpdater.process` (437-444) turns
    /// into the error map — the same map an item the agent does not own gets,
    /// so neither is a status of its own and neither writes an asset. The offer
    /// reads neither gate: `UpdateInventoryItemAsset` (51-140) asks
    /// `ItemAssetType` (145-155) for the item's asset type and nothing else, so
    /// the viewer is still handed an uploader and a price of 0.
    #[tokio::test]
    async fn a_save_needs_a_presence_and_an_inventory_access_module() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let left = save_rig(vec![SaveItem::Notecard, SaveItem::Notecard]).await;
        left.unseat(save_agent()).await;
        let no_module = save_rig_no_module(vec![
            SaveAnswer::Kind(SaveItem::Notecard),
            SaveAnswer::Kind(SaveItem::Notecard),
        ])
        .await;
        for (rig, why) in [
            (left, "the agent left the scene"),
            (no_module, "no inventory access module is registered"),
        ] {
            let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
            let answer = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "",
                    &path,
                    b"bytes".to_vec(),
                    Some(loopback),
                ))
                .await;
            assert_eq!(answer.status, StatusCode::OK, "{why}");
            let reply = from_xml(&answer.body).unwrap();
            assert_eq!(
                reply.get("message").as_str(),
                "Failed to update inventory item asset",
                "{why}: 441-447 answer a zero id with the error map"
            );
            assert_eq!(
                reply.get("identifier").as_uuid(),
                save_item_id(),
                "{why}: and name the item the offer was for"
            );
            assert_eq!(
                rig.mock.paths(),
                ["/xinventory"],
                "{why}: only the offer's own read of the item, so 412-416 never run"
            );
            assert!(
                rig.caps.save.lock().unwrap().is_empty(),
                "{why}: 418's `Stop()` ran before the gate, so the path is consumed"
            );
        }
    }

    /// A save whose item is of a type neither cap offers by the second read
    /// (`InventoryAccessModule.cs` 326-334 and the defaultless switch at 337).
    /// The asset-type gate runs at the offer alone: `ItemAssetType`
    /// (`UpdateItemAsset.cs` 145-155) is called from `UpdateInventoryItemAsset`
    /// (51-140) and nowhere else, and `CapsUpdateInventoryItemAsset` re-reads
    /// the item at the save without re-checking its type. An item whose
    /// inventory type is neither notecard nor script therefore falls straight
    /// through the switch to 412, with no permission check and no alert, and
    /// the save stores it. What it stores carries the item's **own** asset type,
    /// which is what 412 passes to `CreateAsset` — not the cap's. The recording's
    /// `an-inconsistent-item` case is this shape with the two type fields
    /// disagreeing (`fixtures/viewer-bakes/cases.json` 3579-3580, an inventory
    /// type of 6 against a notecard's asset type); no viewer sends one, since
    /// the pin's own inventory service restores both from what is already stored
    /// (`XInventoryService.cs` 677-704).
    #[tokio::test]
    async fn a_save_stores_an_item_whose_type_is_neither_caps_own() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let rig = save_rig_with(
            vec![
                SaveAnswer::Kind(SaveItem::Notecard),
                SaveAnswer::Kind(SaveItem::WrongType),
            ],
            true,
            InventoryWrite::Admits,
            false,
        )
        .await;
        let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
        let answer = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                b"bytes".to_vec(),
                Some(loopback),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let reply = from_xml(&answer.body).unwrap();
        assert_eq!(
            reply.get("state").as_str(),
            "complete",
            "the switch has no default, so an item of another type is stored"
        );
        assert_eq!(
            reply.get("new_inventory_item").as_uuid(),
            save_item_id(),
            "and the item it stored for is the one the cap named"
        );
        assert_eq!(
            rig.mock.stored_asset().type_code,
            6,
            "412 passes the item's own asset type, not the cap's 7"
        );
        assert!(
            rig.caps.save.lock().unwrap().is_empty(),
            "the path is consumed"
        );
    }

    /// `m_bypassPermissions` (`PermissionsModule.cs` 1446 and 2086): while
    /// server-side object permissions are off both agent-arm checks answer
    /// `m_bypassPermissionsValue`, whose field default is true (82), so an
    /// item the agent may not edit is saved anyway.
    #[tokio::test]
    async fn a_bypassed_region_saves_an_item_it_may_not_edit() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let rig = save_rig_with(
            vec![
                SaveAnswer::Kind(SaveItem::NoEdit),
                SaveAnswer::Kind(SaveItem::NoEdit),
            ],
            true,
            InventoryWrite::Admits,
            true,
        )
        .await;
        let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
        let answer = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                b"bytes".to_vec(),
                Some(loopback),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            from_xml(&answer.body).unwrap().get("state").as_str(),
            "complete"
        );
        assert_eq!(rig.mock.stored_asset().name, "a locked notecard");
    }

    /// What the module answers a save: the completion behind 412-419, or the
    /// error map behind 337 with the module's own alert text ahead of it.
    #[derive(Clone, Copy, Debug)]
    enum SaveDecision {
        Admit,
        Refuse(&'static str),
    }

    /// The two arms ask different questions, and this is the difference.
    /// `CanEditNotecard` (1443-1518) reads nothing but the item's Modify and
    /// Copy bits. `CanEditScript` (1421-1433) first applies the configured
    /// editor set (1426-1427, read from `[Permissions] allowed_script_editors`
    /// at 177-178, whose key is the script editor list at 102) and then
    /// `CanViewScript` (1432), which opens with an administrator override
    /// (2089-2090) before the same two bits (2122-2124). One item's permissions
    /// therefore earn the opposite decision from the two inventory types, from
    /// the configured editor set, and from the saving avatar's role, and a
    /// region that tests the bits once for both types answers wrong in all
    /// three.
    ///
    /// The administrator is the region's own `StaffGate`, bound at startup
    /// (`crates/ferroan-region/src/startup.rs`), so the level a case notes is
    /// the one `IsAdministrator` (617-631) reads. Both roles are in the table
    /// because the override is a role read and not an item read, and neither
    /// role can be left to the other's case.
    ///
    /// Every expected text and type number below is a literal, never one of the
    /// module's own constants: the four alerts are the strings
    /// `InventoryAccessModule.cs` 343, 347, 354 and 358 send, and the two asset
    /// types are `AssetType.Notecard` and `AssetType.LSLText`, which the
    /// recording's `constants` block carries as 7 and 10. A constant that says
    /// something else than the pin does therefore reddens here, where the other
    /// save tests read their expectations off the recording.
    ///
    /// The editor-set and administrator rows have a recorded witness too:
    /// `a-script-the-configured-editor-set-refuses`,
    /// `a-notecard-the-configured-editor-set-does-not-refuse`,
    /// `a-script-an-administrator-saves-what-the-bits-refuse` and
    /// `a-notecard-an-administrator-cannot-save-what-the-bits-refuse`, which
    /// `every_pinned_saved_item_case_replays_over_the_listener` replays over
    /// rigs the oracle configured with `allowed_script_editors` and a god's
    /// account level.
    #[tokio::test]
    async fn a_save_asks_the_permission_its_inventory_type_asks_for() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let cases: Vec<(SaveItem, &str, ScriptEditors, bool, SaveDecision, &str)> = vec![
            (
                SaveItem::NoEditScript,
                "UpdateScriptAgent",
                ScriptEditors::All,
                false,
                SaveDecision::Refuse("Insufficient permissions to edit script"),
                "the bits refuse and nothing else is read",
            ),
            (
                SaveItem::NoEditScript,
                "UpdateScriptAgent",
                ScriptEditors::All,
                true,
                SaveDecision::Admit,
                "2089-2090: the administrator override runs before the bits",
            ),
            (
                SaveItem::NoEditScript,
                "UpdateScriptAgent",
                ScriptEditors::Administrators,
                false,
                SaveDecision::Refuse("Insufficient permissions to edit script"),
                "1426-1427: the configured set admits no one but an administrator",
            ),
            (
                SaveItem::NoEditScript,
                "UpdateScriptAgent",
                ScriptEditors::Administrators,
                true,
                SaveDecision::Admit,
                "the configured set and the override agree",
            ),
            (
                SaveItem::Script,
                "UpdateScriptAgent",
                ScriptEditors::Administrators,
                false,
                SaveDecision::Refuse("Insufficient permissions to edit script"),
                "1426-1427 overrides the bits, which one bit test would admit",
            ),
            (
                SaveItem::NoEdit,
                "UpdateNotecardAgentInventory",
                ScriptEditors::All,
                true,
                SaveDecision::Refuse("Insufficient permissions to edit notecard"),
                "1443-1518 reads the bits alone: no override reaches this arm",
            ),
            (
                SaveItem::NoEdit,
                "UpdateNotecardAgentInventory",
                ScriptEditors::Administrators,
                true,
                SaveDecision::Refuse("Insufficient permissions to edit notecard"),
                "the configured set is a script setting (102)",
            ),
            (
                SaveItem::Notecard,
                "UpdateNotecardAgentInventory",
                ScriptEditors::Administrators,
                false,
                SaveDecision::Admit,
                "the case above's arm on the other item's bits: 1443-1518 admits",
            ),
        ];
        for (item, cap, editors, administrator, decision, why) in cases {
            let rig = save_rig_editors(
                vec![SaveAnswer::Kind(item), SaveAnswer::Kind(item)],
                false,
                editors,
            )
            .await;
            if administrator {
                rig.gate
                    .note_level(save_agent(), crate::staff::GOD_USER_LEVEL);
            }
            let path = offered_save(&rig, cap, Some(loopback)).await;
            let answer = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "",
                    &path,
                    b"bytes".to_vec(),
                    Some(loopback),
                ))
                .await;
            assert_eq!(answer.status, StatusCode::OK, "{why}");
            let reply = from_xml(&answer.body).unwrap();
            let alerts = rig.alerts().await;
            match decision {
                SaveDecision::Admit => {
                    assert_eq!(reply.get("state").as_str(), "complete", "{why}");
                    let text = match item {
                        SaveItem::Script | SaveItem::NoEditScript => "Script updated",
                        _ => "Notecard updated",
                    };
                    assert_eq!(
                        alerts,
                        vec![ferroan_scene::AvatarPacket::Alert(text.to_owned())],
                        "{why}: 347 and 358 send the item's own alert and nothing else"
                    );
                    assert_eq!(
                        rig.mock.stored_asset().type_code,
                        match item {
                            SaveItem::Script | SaveItem::NoEditScript => 10,
                            _ => 7,
                        },
                        "{why}: 412 stores under the item's own asset type"
                    );
                }
                SaveDecision::Refuse(text) => {
                    assert_eq!(
                        reply.get("message").as_str(),
                        "Failed to update inventory item asset",
                        "{why}"
                    );
                    assert_eq!(
                        alerts,
                        vec![ferroan_scene::AvatarPacket::AgentAlertModal(
                            text.to_owned(),
                            false,
                        )],
                        "{why}: 341-345 and 352-356 send the refusal and nothing else"
                    );
                    assert!(
                        !rig.mock.paths().iter().any(|path| path == "/assets/"),
                        "{why}: 412 never runs behind a refusal"
                    );
                }
            }
            assert!(
                rig.caps.save.lock().unwrap().is_empty(),
                "{why}: the path is consumed"
            );
        }
    }

    /// `Stop()` (418) runs before the save, so a second POST at the same path
    /// finds no handler and answers the miss — the same answer an expired
    /// saver gives, whose handler `ExpiringCapBase.Start(30000)` (406) has
    /// already removed from the listener.
    #[tokio::test]
    async fn a_consumed_or_expired_uploader_path_is_gone() {
        let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
        let rig = save_rig(vec![SaveItem::Notecard, SaveItem::Notecard]).await;
        let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
        let first = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                b"bytes".to_vec(),
                Some(loopback),
            ))
            .await;
        assert!(first.handled, "the first save runs");
        let second = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                b"bytes".to_vec(),
                Some(loopback),
            ))
            .await;
        assert!(!second.handled, "the path is consumed");
        assert_eq!(second.status, StatusCode::NOT_FOUND);
        assert_eq!(
            rig.mock.paths(),
            ["/xinventory", "/xinventory", "/assets/", "/xinventory"],
            "and the consumed path runs the save once: the offer's read, the \
             save's read, the store, the write"
        );

        let rig = save_rig(vec![SaveItem::Notecard]).await;
        let path = offered_save(&rig, "UpdateNotecardAgentInventory", Some(loopback)).await;
        {
            let mut slots = rig.caps.save.lock().unwrap();
            slots[0].expires = Instant::now() - Duration::from_secs(1);
        }
        let expired = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "",
                &path,
                b"bytes".to_vec(),
                Some(loopback),
            ))
            .await;
        assert!(!expired.handled, "an expired saver answers the miss");
        assert!(
            rig.caps.save.lock().unwrap().is_empty(),
            "and leaves no path behind"
        );
        assert_eq!(
            rig.mock.paths(),
            ["/xinventory"],
            "and the save reads nothing: the offer's own read is all there was"
        );
    }

    /// The per-agent waiting-saver bound (`region.save-agent-uploads`): a
    /// ninth offer for one agent is refused with the upload cap's own string,
    /// while another agent is still offered a path.
    #[tokio::test]
    async fn the_agent_bound_refuses_a_ninth_offer() {
        // One answer per offer, the last for the stranger whose item the
        // owner filter admits once the agent's own bound is full.
        let mut answers = vec![SaveItem::Notecard; MAX_AGENT_SAVES + 1];
        answers.push(SaveItem::OtherOwned);
        let rig = save_rig(answers).await;
        for _ in 0..MAX_AGENT_SAVES {
            let answer = rig
                .caps
                .handle(save_exchange(
                    save_agent(),
                    "UpdateNotecardAgentInventory",
                    "/seed",
                    save_request(save_item_id(), Uuid::nil(), ""),
                    None,
                ))
                .await;
            assert_eq!(
                from_xml(&answer.body).unwrap().get("state").as_str(),
                "upload"
            );
        }
        let ninth = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "UpdateNotecardAgentInventory",
                "/seed",
                save_request(save_item_id(), Uuid::nil(), ""),
                None,
            ))
            .await;
        assert_eq!(
            from_xml(&ninth.body).unwrap().get("message").as_str(),
            "uploader limit reached for this agent"
        );
        assert!(
            ferroan_diag::metrics().contains("region.save-agent-uploads"),
            "the bound reports through its own id"
        );
        let stranger = rig
            .caps
            .handle(save_exchange(
                save_stranger(),
                "UpdateNotecardAgentInventory",
                "/seed",
                save_request(save_item_id(), Uuid::nil(), ""),
                None,
            ))
            .await;
        assert_eq!(
            from_xml(&stranger.body).unwrap().get("state").as_str(),
            "upload",
            "one agent's bound does not close the route for another"
        );
    }

    /// The region's waiting-saver bound (`region.save-pending-uploads`). The
    /// list is filled directly because the bound counts entries and not
    /// agents: a hundred and twenty-eight real offers would need that many
    /// registered agents, and the guard reads the list alone.
    #[tokio::test]
    async fn the_region_bound_refuses_a_further_offer() {
        let rig = save_rig(vec![SaveItem::Notecard; 2]).await;
        {
            let mut slots = rig.caps.save.lock().unwrap();
            for index in 0..MAX_PENDING_SAVES {
                slots.push(PendingSave {
                    agent_id: Uuid::from_u128(0x900 + index as u128),
                    path: format!("/{}", Uuid::from_u128(0x900_0000 + index as u128)),
                    asset_id: Uuid::nil(),
                    item_id: Uuid::nil(),
                    peer: None,
                    expires: Instant::now() + SAVE_TTL,
                    storing: false,
                    compile_target: None,
                    object: None,
                });
            }
        }
        let answer = rig
            .caps
            .handle(save_exchange(
                save_agent(),
                "UpdateNotecardAgentInventory",
                "/seed",
                save_request(save_item_id(), Uuid::nil(), ""),
                None,
            ))
            .await;
        assert_eq!(
            from_xml(&answer.body).unwrap().get("message").as_str(),
            "uploader limit reached"
        );
        assert!(
            ferroan_diag::metrics().contains("region.save-pending-uploads"),
            "the bound reports through its own id"
        );
        assert_eq!(
            rig.caps.save.lock().unwrap().len(),
            MAX_PENDING_SAVES,
            "and the refused offer leaves the list as it found it"
        );
    }

    /// The count a limit id has reached in the readout `/metrics` renders, over
    /// every action it reports. The counter is process-wide and other tests in
    /// the crate hit the same ids, so a test deltas it and reads the difference
    /// as a floor, never as an exact count. The one test that reads an exact
    /// count takes `SAVE_TASK_REQUEST_PROOF` first, which serialises every test
    /// that raises the id it reads.
    fn limit_hits(id: &str) -> u64 {
        let needle = format!("limit=\"{id}\",");
        ferroan_diag::metrics()
            .lines()
            .filter(|line| line.contains(&needle))
            .filter_map(|line| line.rsplit(' ').next())
            .filter_map(|count| count.parse::<u64>().ok())
            .sum()
    }

    /// One form field's value, decoded. `form_field` leaves a query string as
    /// it stands because every field it is read for elsewhere is an id or a
    /// number; a name and a description are text, and a query string writes a
    /// space as `+` and percent-encodes the rest.
    fn form_text(body: &str, key: &str) -> String {
        let raw = form_field(body, key).into_bytes();
        let mut out = Vec::with_capacity(raw.len());
        let mut at = 0;
        while at < raw.len() {
            match raw[at] {
                b'+' => {
                    out.push(b' ');
                    at += 1;
                }
                b'%' if at + 2 < raw.len() => {
                    let hex = std::str::from_utf8(&raw[at + 1..at + 3]).unwrap_or("");
                    match u8::from_str_radix(hex, 16) {
                        Ok(byte) => {
                            out.push(byte);
                            at += 3;
                        }
                        Err(_) => {
                            out.push(raw[at]);
                            at += 1;
                        }
                    }
                }
                byte => {
                    out.push(byte);
                    at += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// The two fields of a pinned reply that are fresh per run, and the
    /// literals the recording put in their place.
    const UPLOADER_FIELD: &str = "<key>uploader</key><string>";
    const UPLOADER_LITERAL: &str = "http://127.0.0.1:9000/UPLOADER";
    const NEW_ASSET_FIELD: &str = "<key>new_asset</key><string>";
    const NEW_ASSET_LITERAL: &str = "NEW-ASSET";

    /// A pinned reply with its one per-run field replaced by the literal the
    /// recording carries, so the rest can be compared as it stands. `None` when
    /// the reply names no such field, which is how a refusal differs from a
    /// completion. `base` is checked when the field is a URL under it.
    fn pinned_reply(body: &[u8], field: &str, literal: &str, base: Option<&str>) -> Option<String> {
        let text = String::from_utf8_lossy(body).into_owned();
        let at = text.find(field)?;
        let start = at + field.len();
        let end = start + text[start..].find("</string>")?;
        if let Some(base) = base {
            assert!(
                text[start..end].starts_with(base),
                "the reply names a path under its own base: {}",
                &text[start..end]
            );
        }
        Some(format!("{}{literal}{}", &text[..start], &text[end..]))
    }

    /// The URL a reply named, as it stands: this is the address the test sends
    /// the bytes to, never an expected value.
    fn named_uploader(body: &[u8]) -> Option<String> {
        let text = String::from_utf8_lossy(body).into_owned();
        let at = text.find(UPLOADER_FIELD)?;
        let start = at + UPLOADER_FIELD.len();
        let end = start + text[start..].find("</string>")?;
        Some(text[start..end].to_owned())
    }

    /// The body a case was sent, rebuilt from the length and the digest the
    /// recording carries: the fifteen bytes are the text every case that reached
    /// a store used, and a longer body is only ever zeros. The digest is
    /// compared below, so a wrong rebuild fails rather than passes quietly.
    fn recorded_body(len: usize) -> Vec<u8> {
        if len == 0 {
            Vec::new()
        } else if len == 15 {
            b"the saved bytes".to_vec()
        } else {
            vec![0u8; len]
        }
    }

    /// The pin's own agent and stranger, as the recording names them.
    const PIN_AGENT: &str = "00000000-0000-0000-0000-000000000001";
    const PIN_STRANGER: &str = "00000000-0000-0000-0000-000000000003";

    /// One of the two agents the recording names, mapped onto this rig's. The
    /// pin's own agent and stranger are ids of its own; a rig serves the cap as
    /// an agent of its own, so every id the recording carries for one is mapped
    /// through here before it is compared.
    fn pin_agent(id: &str) -> Uuid {
        match id {
            PIN_AGENT => save_agent(),
            PIN_STRANGER => save_stranger(),
            other => panic!("the recording names an agent neither rig knows: {other}"),
        }
    }

    /// The item a case seeded, in the fields the two reads use.
    fn recorded_row(item: &serde_json::Value) -> RecordedItem {
        let owner = pin_agent(item["owner"].as_str().unwrap_or_default());
        RecordedItem {
            id: item["id"]
                .as_str()
                .unwrap()
                .parse()
                .expect("the recording's item id"),
            asset_type: item["asset_type"].as_i64().unwrap() as i8,
            inv_type: item["inv_type"].as_i64().unwrap() as i8,
            owner,
            permissions: item["permissions"].as_u64().unwrap() as u32,
            name: item["name"].as_str().unwrap().to_owned(),
            description: item["description"].as_str().unwrap().to_owned(),
            flags: item["flags"].as_u64().unwrap() as u32,
        }
    }

    /// The asset id a recorded object row is seeded with. The pin's rig stores a
    /// document of its own and then records `OldAsset` for whatever id came back,
    /// so a replay has to seed one id it can name and read the label back off the
    /// row the save leaves.
    const RECORDED_OLD_ASSET: u128 = 0x0857_900F;

    /// The label the recording gives that seeded asset, the pair
    /// [`NEW_ASSET_LITERAL`] gives the one a store minted.
    const RECORDED_OLD_ASSET_LABEL: &str = "OLD-ASSET";

    /// One recorded object row, in the fields the object arm's gates and its write
    /// read.
    ///
    /// Everything the recording carries is read off it and nothing else is
    /// invented: the four permission columns and `running` are `blank_item`'s own
    /// defaults, which are the pin's constructor defaults — `ITEM_PERM` at
    /// `xml_read.rs` 67 is `FULL_MASK_PERMISSIONS_GENERAL` (`TaskInventoryItem.cs`
    /// 118-122) and `blank_item`'s `running` is the `true` its constructor sets at
    /// 172-176 whatever the item's type, as [`RecordedItem`]'s sibling below
    /// records for the oracle's row too.
    fn recorded_object_row(item: &serde_json::Value) -> InventoryItem {
        let mut row = blank_item(0);
        row.item_id = item["id"]
            .as_str()
            .expect("the recording's row id")
            .parse()
            .expect("the recording's row id is a uuid");
        row.asset_id = Uuid::from_u128(RECORDED_OLD_ASSET);
        row.name = item["name"].as_str().expect("a row name").to_owned();
        row.description = item["description"]
            .as_str()
            .expect("a row description")
            .to_owned();
        row.inv_type = item["inv_type"].as_i64().expect("an inv type") as i32;
        row.asset_type = item["asset_type"].as_i64().expect("an asset type") as i32;
        row.owner_id = pin_agent(item["owner"].as_str().expect("a row owner"));
        row.current_permissions = item["permissions"].as_u64().expect("the row's own bits") as u32;
        row.flags = item["flags"].as_u64().expect("the row's flags") as u32;
        row
    }

    /// The prims the recorded object cases name, admitted into one region before
    /// the first avatar attaches (`scene_open.rs` 50): one group per distinct
    /// `prim_id` the recording carries, each holding the rows it carries for that
    /// prim and owned by the `prim_owner` it names. A `prim_owner` of `null` names
    /// no prim at all, which is `an-object-that-is-not-there`'s figure — a
    /// `prim_id` the region was never told about, and the case's own `object not
    /// found`.
    ///
    /// Two figures here are the region's and not the recording's, and both are
    /// premises rather than results. The part's masks are the owner's-own-prim
    /// masks, because `CanEditObjectInventory` (`PermissionsModule.cs` 1390-1403)
    /// asks `GetObjectPermissions(userID, sog, true)` of the prim and a prim whose
    /// owner may edit nothing would refuse every case, including the one that is
    /// recorded as admitting; a stranger's prim carries the same masks and the
    /// agent still gets nobody's bits from them, which is what
    /// `an-object-a-stranger-owns` is recorded on. The position is arbitrary and
    /// distinct per prim, because no recorded figure reads one and two prims
    /// sharing a point would be a linkset the region's own physics did not ask
    /// for.
    fn recorded_object_groups(cases: &[serde_json::Value]) -> Vec<ObjectGroup> {
        let mut prims: Vec<(Uuid, Uuid, Vec<InventoryItem>)> = Vec::new();
        for case in cases {
            if !case["in_prim"].as_bool().unwrap_or(false) {
                continue;
            }
            let Some(owner) = case["prim_owner"].as_str() else {
                continue;
            };
            let prim = case["prim_id"]
                .as_str()
                .expect("an in-prim case names its prim")
                .parse()
                .expect("the recording's prim id is a uuid");
            let owner = pin_agent(owner);
            let index = match prims.iter().position(|(known, _, _)| *known == prim) {
                Some(index) => index,
                None => {
                    prims.push((prim, owner, Vec::new()));
                    prims.len() - 1
                }
            };
            assert_eq!(
                prims[index].1, owner,
                "the recording names two owners for one prim"
            );
            if case["item"].is_object() {
                prims[index].2.push(recorded_object_row(&case["item"]));
            }
        }
        prims
            .into_iter()
            .enumerate()
            .map(|(index, (prim, owner, items))| ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![recorded_object_part(prim, owner, items, index)],
            })
            .collect()
    }

    /// The prim itself: the owner the recording names, the default shape's masks
    /// and no contents but the rows the recording carries.
    fn recorded_object_part(
        prim: Uuid,
        owner: Uuid,
        items: Vec<InventoryItem>,
        index: usize,
    ) -> ObjectPart {
        let mut part = blank_part();
        part.uuid = prim;
        part.owner_id = owner;
        part.name = "the prim".to_owned();
        part.description = "what it holds".to_owned();
        part.group_position = [128.0 + 2.0 * index as f32, 128.0, 25.0];
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.next_owner_mask = PERM_ALL_EFFECTIVE;
        part.items = items;
        part
    }

    /// The viewer-bakes recording, read from the tree. The replay below and the
    /// store shapes in
    /// [`an_object_save_whose_asset_service_does_not_take_it_is_said_and_completed`]
    /// both read it, and the object region's prims and rows come out of it and
    /// not out of a figure a test chose.
    fn recorded_document() -> serde_json::Value {
        let document = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/viewer-bakes/cases.json"
        ))
        .expect("the viewer-bakes fixture is in the tree");
        serde_json::from_str(&document).expect("the fixture is json")
    }

    /// The object arm's two store shapes that take the 856 repoint with them, and
    /// what the region says when they do.
    ///
    /// `an-object-notecard` is the recorded case that runs to 852-856, and this
    /// sends its own request, to its own prim, over the row the recording seeded,
    /// on two regions whose asset service does not take the document: one naming a
    /// URI nothing answers ([`AssetStore::Unreachable`], the shape a throw inside
    /// `Store` leaves its caller) and one naming no URI at all
    /// ([`AssetStore::Absent`], `AssetClient::new` answering `None` for an empty
    /// base). Both take 856 with them, as
    /// [D-Q857](../../../docs/decisions/D-Q857-a-save-the-services-refuse-still-answers-the-new-asset-id.md)
    /// decides, and both used to take it in silence: the row kept the asset it was
    /// seeded with, the viewer was answered `state=complete` with an id no row
    /// points at, and nothing named the object, the item or the failure.
    ///
    /// The recording carries no case for either shape on the object arm — the pin
    /// discards 854's answer and runs 856 whatever it said — so what is compared
    /// here is not a recording but the two halves the decision separates, and
    /// neither is assumed: the answer is the recording's own seven-field
    /// completion, the row is read back out of the frame, and the readout is
    /// captured from the run. A store whose failure went unreported reddens the
    /// capture; a repoint made after a failure reddens the row's asset id; a
    /// failure answered as an error reddens the status; and a completion naming
    /// the asset the row holds reddens the recording's `NEW-ASSET` slot.
    #[tokio::test]
    async fn an_object_save_whose_asset_service_does_not_take_it_is_said_and_completed() {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let _guard = ferroan_testkit::log_capture::set_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_writer(CapturedLines(Arc::clone(&lines)))
                .finish(),
        );
        let fixture = recorded_document();
        let cases = fixture["saved_item_asset"]["cases"]
            .as_array()
            .expect("the recording");
        let case = cases
            .iter()
            .find(|case| case["name"].as_str() == Some("an-object-notecard"))
            .expect("the recording carries the case that runs to 852-856");
        let request = case["request"].as_str().expect("the request");
        let prim = case["prim_id"]
            .as_str()
            .expect("the case names its prim")
            .parse()
            .expect("the recording's prim id is a uuid");
        let item = case["item"]["id"]
            .as_str()
            .expect("the case names its row")
            .parse()
            .expect("the recording's row id is a uuid");
        let payload = recorded_body(case["body_len"].as_u64().expect("a length") as usize);
        let http = save_http();
        for (shape, reason) in [
            (AssetStore::Unreachable, "asset service request failed"),
            (AssetStore::Absent, "no asset service is configured"),
        ] {
            let rig = save_rig_full(
                Vec::new(),
                SaveRigOptions {
                    store: shape,
                    objects: recorded_object_groups(cases),
                    ..SaveRigOptions::default()
                },
            )
            .await;
            let path = rig.object_name(&http).await;
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clear();
            let (status, body, _) =
                post_and_type(&http, &path, "application/llsd+xml", request.as_bytes()).await;
            assert_eq!(status, 200, "{shape:?}: the offer's status");
            let uploader = named_uploader(&body).expect("the offer named an uploader");
            let (status, body, _) =
                post_and_type(&http, &uploader, "application/octet-stream", &payload).await;
            assert_eq!(
                status, 200,
                "{shape:?}: a store that did not take the document is answered the way the \
                 pin's refusal at 854 is, and not as an error"
            );
            let completion = pinned_reply(&body, NEW_ASSET_FIELD, NEW_ASSET_LITERAL, None)
                .unwrap_or_else(|| {
                    panic!(
                        "{shape:?}: the upload answered {}",
                        String::from_utf8_lossy(&body)
                    )
                });
            assert_eq!(
                completion,
                case["upload_body"]
                    .as_str()
                    .expect("the recording's completion"),
                "{shape:?}: the completion is the pin's own, and names the id it minted"
            );
            let row = rig
                .frame
                .object_item_row(prim, item)
                .expect("the frame takes a row request")
                .wait()
                .await
                .expect("the frame answers the row")
                .unwrap_or_else(|| panic!("{shape:?}: the scene holds no such row"));
            assert_eq!(
                row.asset_id,
                Uuid::from_u128(RECORDED_OLD_ASSET),
                "{shape:?}: 856 did not run, so the row keeps the asset it was seeded with"
            );
            let said = String::from_utf8(
                lines
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .clone(),
            )
            .expect("the captured lines are utf-8");
            for named in [
                prim.to_string(),
                item.to_string(),
                reason.to_owned(),
                "WARN".to_owned(),
            ] {
                assert!(
                    said.contains(&named),
                    "{shape:?}: the readout names {named:?} and holds {said}"
                );
            }
        }
    }

    /// Every recorded case, replayed over the real listener.
    ///
    /// Each expected value is the pinned code's own: `tools/viewer-bakes-oracle`
    /// drives `BunchOfCaps.RegisterInventoryServiceHandlers` (240-300),
    /// `UpdateInventoryItemAsset` (51-139) and `ItemAssetType` (145-155),
    /// `ItemUpdater.process` (387-466) behind `SimpleBinaryHandler.Handle`
    /// (88-152), `Scene.CapsUpdateItemAsset` (743-800) and
    /// `BasicInventoryAccessModule.CapsUpdateInventoryItemAsset` (322-420) at
    /// Pin10, and writes what they answered. Nothing below is produced by
    /// Ferroan's own encoder, so nothing here proves Ferroan to itself.
    ///
    /// Every divergence `docs/found/Q857.md` recorded is compared against the
    /// recording here rather than skipped. Four were ported by this row:
    /// `absent-presence`, whose scene presence the frame's queued lookup now
    /// answers (`Scene.Inventory.cs` 745-749); `an-inconsistent-item`, whose
    /// inventory type the defaultless switch at 337 stores;
    /// `at-the-bound` and `one-byte-over-the-bound`, whose bodies the listener
    /// now reads past this cap's ten-million-byte bound so that the handler
    /// answers each side of it; and the four viewer alerts, compared as the
    /// recipient, the text and the modal flag the recording names. The compile
    /// target is ported with them: `Scene.StoreScriptCompileTarget`
    /// (`Scene.Inventory.cs` 721-731) keeps the editor's target in the item's
    /// flags, and the recording carries two cases whose target moves a bit —
    /// `an-engine-target-on-a-region-that-keeps-choices` and
    /// `a-luau-target-on-a-region-that-keeps-no-choices` — alongside the two
    /// whose rule finds nothing to change. A case that moved a bit is compared
    /// against the second write 730 makes and the flags it ends at; a case that
    /// moved none against the one write 727-728 leaves.
    /// `a-task-item` is the row's second part rather than a divergence. Four
    /// cases cannot be replayed at all. `another-address` and `mapped-address`
    /// carry a connection's source address, which is the one the listener
    /// records, and `a_save_from_another_address_is_unauthorized` covers both
    /// through `Caps::handle` with the peer the recording names.
    /// `an-asset-store-that-throws` and `an-inventory-write-that-throws` each
    /// record a write that raised rather than refused, and the two now agree on
    /// every part of them the replay compares except the status: the alert has
    /// gone out in both, the item is left on the reference it had in both — the
    /// pin's throw at 414 skips 416 and 755-756, its throw at 416 skips
    /// 755-756, and Ferroan's `Err` from either client skips them too — and
    /// neither stored a compile target. The pin answers a bare 500 at
    /// `SimpleBinaryHandler.cs` 147-150 and Ferroan answers the completion, which
    /// [D-Q857](../../../docs/decisions/D-Q857-a-save-the-services-refuse-still-answers-the-new-asset-id.md)
    /// decides; that status is the one field the cases are skipped for, and
    /// `a_save_answers_the_asset_id_whether_the_services_admit_it_or_not` and
    /// `a_script_save_whose_inventory_write_fails_stores_no_compile_target` drive
    /// the shapes and state the difference rather than replaying them.
    #[tokio::test]
    async fn every_pinned_saved_item_case_replays_over_the_listener() {
        use sha2::{Digest, Sha256};

        let fixture = recorded_document();
        let section = &fixture["saved_item_asset"];
        let cases = section["cases"].as_array().expect("the recording");
        assert!(cases.len() >= 56, "every recorded case is replayed");
        let bound = section["max_data_size"].as_u64().expect("a bound") as usize;
        assert_eq!(
            bound, MAX_SAVE_BODY,
            "the pin's `MaxDataSize` (UpdateItemAsset.cs 131) is the bound"
        );
        // The ten type numbers the save sends, read off the recording rather
        // than typed here. Neither enum is in the pin's tree — the two custom
        // members are `CustomTypes.cs` 30-40 and the rest come from the viewer's
        // own tables the oracle's assemblies carry — so the recording is the
        // only place in the tree where a Rust constant can be checked against a
        // number the pin actually sent. The anim-set pair (96 and 96) has no
        // constant of its own to check: `UpdateAnimSetItemAsset` is one
        // commented-out call (`UpdateItemAsset.cs` 26-29), so the anim-set case
        // witnesses the cap answering nothing rather than a type.
        for (rust, key) in [
            (SAVE_ASSET_NOTECARD as i64, "asset_type_notecard"),
            (SAVE_ASSET_LSL_TEXT as i64, "asset_type_lsl_text"),
            (SAVE_ASSET_GESTURE as i64, "asset_type_gesture"),
            (SAVE_ASSET_SETTINGS as i64, "asset_type_settings"),
            (SAVE_ASSET_MATERIAL as i64, "asset_type_material"),
            (SAVE_INV_NOTECARD as i64, "inventory_type_notecard"),
            (SAVE_INV_LSL as i64, "inventory_type_lsl"),
            (SAVE_INV_GESTURE as i64, "inventory_type_gesture"),
            (SAVE_INV_SETTINGS as i64, "inventory_type_settings"),
            (SAVE_INV_MATERIAL as i64, "inventory_type_material"),
        ] {
            assert_eq!(
                rust,
                section["constants"][key].as_i64().expect("a recorded type"),
                "{key}: the number Ferroan sends is the number the pin's enum holds"
            );
        }

        let http = save_http();
        let served = save_rig(Vec::new()).await;
        let bypassed = save_rig_with(Vec::new(), true, InventoryWrite::Admits, true).await;
        // `absent-presence` runs against a rig whose agent has left. The seed
        // exchange that answers the two cap names reads no presence, so the rig
        // is unseated after its names were exchanged and before any upload.
        let unseated = save_rig(Vec::new()).await;
        unseated.unseat(save_agent()).await;
        // The two rigs the script arm's other two reads need, each built the way
        // the oracle built its own: a region whose `allowed_script_editors` is
        // `Administrators` and whose agent is not one, and one whose agent's
        // account level is a god's, which is the level `IsGridAdministrator`
        // (`PermissionsModule.cs` 648-652) compares against 200 under
        // `allow_grid_gods`. Both run with permissions enforced, so neither
        // decision can come from the bypass flag.
        let editors = save_rig_editors(Vec::new(), false, ScriptEditors::Administrators).await;
        let administrator =
            save_rig_editors(Vec::new(), false, ScriptEditors::Administrators).await;
        administrator
            .gate
            .note_level(save_agent(), crate::staff::GOD_USER_LEVEL);
        // The two rigs the recording's other two reads need. The first is a
        // region that keeps no engine choice (`[Startup] ScriptEngineChoice =
        // false`, `Scene.cs` 1079), on which `SaveTargetHere`
        // (`Scene.Inventory.cs` 314-315) answers no target for an "engine:" save;
        // the second is one whose asset service refuses the document, which
        // `an-asset-store-that-refuses` records and `AssetService.Store`
        // (`AssetService.cs` 177-180) answers with `UUID.Zero`.
        let no_choices = save_rig_full(
            Vec::new(),
            SaveRigOptions {
                engine_choice: false,
                ..SaveRigOptions::default()
            },
        )
        .await;
        let refusing = save_rig_full(
            Vec::new(),
            SaveRigOptions {
                store: AssetStore::Refuses,
                ..SaveRigOptions::default()
            },
        )
        .await;
        let served_paths = served.names(&http).await;
        let bypassed_paths = bypassed.names(&http).await;
        let unseated_paths = unseated.names(&http).await;
        let editors_paths = editors.names(&http).await;
        let administrator_paths = administrator.names(&http).await;
        let no_choices_paths = no_choices.names(&http).await;
        let refusing_paths = refusing.names(&http).await;
        // The region the nine `an-object-*` cases were recorded on: the prims they
        // name, admitted before the first avatar attaches, and nothing else in it.
        // Its rows come out of the recording and not out of a figure this test
        // chose, so a save is replayed against the row the pin's own rig held.
        let objects = save_rig_full(
            Vec::new(),
            SaveRigOptions {
                objects: recorded_object_groups(cases),
                ..SaveRigOptions::default()
            },
        )
        .await;
        let object_path = objects.object_name(&http).await;
        // The grammar the recording captured of the pin's own parse
        // (`user_set_parse.values`), so a case whose `script_editors` is the
        // number the enum declares `Administrators` as selects the rig that
        // parse would have selected rather than one this test guessed. All 64
        // values are distinct, so a lookup cannot find two verdicts for one
        // value.
        let grammar: Vec<(&str, bool)> = fixture["user_set_parse"]["values"]
            .as_array()
            .expect("the recorded grammar")
            .iter()
            .map(|row| {
                (
                    row["permissions"].as_str().expect("a value"),
                    row["administrators"].as_bool().expect("a verdict"),
                )
            })
            .collect();
        let mut replayed = 0usize;
        let mut skipped = 0usize;

        for case in cases {
            let name = case["name"].as_str().expect("a case name");
            if matches!(
                name,
                "another-address"
                    | "mapped-address"
                    | "an-asset-store-that-throws"
                    | "an-inventory-write-that-throws"
            ) {
                skipped += 1;
                continue;
            }
            replayed += 1;
            // The rig a case runs on is the one its own recorded configuration
            // names — the bypass flag, whether the agent is seated, the account
            // level, the configured editor set, whether the region keeps an
            // engine choice and what the asset service does — and not its name,
            // so a case the oracle adds on another configuration cannot run on
            // the wrong region and pass. A configuration no rig here was built
            // for stops the test rather than falling back to the default region,
            // which is the one region every decision could come from by accident.
            let bypass = case["bypass"].as_bool().unwrap_or(false);
            let seated = case["seated"].as_bool().unwrap_or(true);
            let god =
                case["account_level"].as_i64().unwrap_or(0) >= crate::staff::GOD_USER_LEVEL as i64;
            let engine_choice = case["script_engine_choice"].as_bool().unwrap_or(true);
            let editor_set = case["script_editors"].as_str().map(|raw| {
                grammar
                    .iter()
                    .find(|(value, _)| *value == raw)
                    .map(|(_, administrators)| {
                        if *administrators {
                            ScriptEditors::Administrators
                        } else {
                            ScriptEditors::All
                        }
                    })
                    .unwrap_or_else(|| {
                        panic!("{name}: `user_set_parse` recorded no verdict for {raw:?}")
                    })
            });
            let store = match case["asset_store"].as_str() {
                None => AssetStore::Admits,
                Some("refuses") => AssetStore::Refuses,
                Some(other) => panic!(
                    "{name}: the recording names {other:?} as its asset store, and no rig here \
                     was built for it"
                ),
            };
            // Both names the pin ships register an inventory-access module
            // (`BasicInventoryAccessModule.Initialise` 76-91,
            // `HGInventoryAccessModule.Initialise` 81-118) and the hypergrid one's
            // own save (289-291) runs the base first, so the two answer a save
            // alike and one rig carries both. A third name would need one of its
            // own.
            match case["inventory_access_module"].as_str() {
                Some("BasicInventoryAccessModule") | Some("HGInventoryAccessModule") => {}
                Some(other) => panic!(
                    "{name}: the recording names {other:?} as its inventory access module, and \
                     no rig here was built for it"
                ),
                None => panic!("{name}: the recording names no inventory access module"),
            }
            // Whether the case saves inside a prim rather than into the agent's own
            // inventory. `UpdateInventoryItemAsset` branches on whether the request
            // named a task and not on the cap's name (`UpdateItemAsset.cs` 51 and
            // on, read at `Scene.Inventory.cs` 751-758), so the recording carries
            // the flag beside the two ids it names and the six run on the one
            // region that holds those prims.
            let in_prim = case["in_prim"].as_bool().unwrap_or(false);
            let cap = case["cap"].as_str().expect("a cap name");
            let (rig, paths): (&SaveRig, Option<&SavePaths>) = if in_prim {
                // The object arm's six run on the region built for them and on no
                // other configuration: one recorded on a region without its prim
                // would meet `object not found` for the wrong reason, and the six
                // were all recorded on this one with permissions enforced.
                assert!(
                    !bypass
                        && seated
                        && !god
                        && engine_choice
                        && editor_set.is_none()
                        && store == AssetStore::Admits,
                    "{name}: the recording names an object case on a configuration the \
                     object region was not built for"
                );
                (&objects, None)
            } else {
                match (bypass, seated, god, engine_choice, editor_set, store) {
                    (_, false, _, _, _, _) => (&unseated, Some(&unseated_paths)),
                    (true, _, _, _, _, _) => (&bypassed, Some(&bypassed_paths)),
                    (
                        false,
                        true,
                        false,
                        true,
                        None | Some(ScriptEditors::All),
                        AssetStore::Admits,
                    ) => (&served, Some(&served_paths)),
                    (
                        false,
                        true,
                        false,
                        true,
                        Some(ScriptEditors::Administrators),
                        AssetStore::Admits,
                    ) => (&editors, Some(&editors_paths)),
                    (
                        false,
                        true,
                        true,
                        true,
                        Some(ScriptEditors::Administrators),
                        AssetStore::Admits,
                    ) => (&administrator, Some(&administrator_paths)),
                    (false, true, false, false, None, AssetStore::Admits) => {
                        (&no_choices, Some(&no_choices_paths))
                    }
                    (false, true, false, true, None, AssetStore::Refuses) => {
                        (&refusing, Some(&refusing_paths))
                    }
                    _ => panic!(
                        "{name}: the recording names a configuration no rig was built for, \
                         and the case would run on the wrong region"
                    ),
                }
            };
            let row = case
                .get("item")
                .filter(|item| !item.is_null())
                .map(recorded_row);
            rig.mock.forget();
            // What the previous case queued on the viewer, so this case
            // compares only the alerts of its own. Settle before draining: the
            // previous case's alerts sit on the frame's request channel until
            // its loop has sent them, and a drain of the feed alone misses one
            // still queued there -- this case's own first settled read would
            // then deliver it into this case's window and read it as this case's
            // alert. The frame's channel is ordered and answered one request at
            // a time, so settling here proves every request the previous case
            // queued was sent before the feeds are cleared, as the rig's own
            // `settled` helper documents.
            rig.settled().await;
            rig.feed.take_avatar_packets(usize::MAX);
            rig.stranger_feed.take_avatar_packets(usize::MAX);
            // The offer reads the item, the module reads it again at 324-334, and
            // 723 reads it a third time when the request named a compile target,
            // `StoreScriptCompileTarget` re-reading from the service rather than
            // reusing the copy the save just wrote. A queue that ran out answers a
            // refusal, so an extra read fails the way the pin's service would
            // rather than passing on an answer nobody asked for.
            let reads = 2 + usize::from(
                case["request"]
                    .as_str()
                    .expect("the request")
                    .contains("<key>target</key>"),
            );
            rig.mock.requeue(match (in_prim, &row) {
                // The object arm reads the prim's own row and never reaches the
                // agent's inventory, so its queue is left empty and any read of
                // the agent's rows answers a refusal and fails the case, as the
                // three reads above fail one that asks twice.
                (true, _) => Vec::new(),
                (false, Some(row)) => vec![SaveAnswer::Recorded(row.clone()); reads],
                (false, None) => vec![SaveAnswer::Kind(SaveItem::Refused); reads],
            });

            // ---- the offer ----
            // The object arm's own cap path, which no agent case asks for and so
            // no agent rig's seed answers; every other case reads the paths its own
            // rig exchanged, by the name the recording gives.
            let path: &str = if in_prim {
                object_path.as_str()
            } else {
                paths
                    .expect("an agent case runs on a rig that answered the paths")
                    .path(cap)
            };
            let before = rig.waiting();
            let request = case["request"].as_str().expect("the request");
            let (status, body, wire) = if case["offer_method"].as_str().unwrap() == "GET" {
                get_and_type(&http, path).await
            } else {
                post_and_type(&http, path, "application/llsd+xml", request.as_bytes()).await
            };
            assert_eq!(
                wire.as_deref(),
                Some("text/html;charset=UTF-8"),
                "{name}: the offer's reply on the wire. The recording reads the \
                 handler's own header, which `SimpleOSDMapHandler.Handle` leaves \
                 null, and `HttpResponse` sends `DefaultContentType` in its place \
                 (10, read at 262)"
            );
            assert_eq!(
                status,
                case["offer_status"].as_u64().expect("a status") as u16,
                "{name}: the offer's status"
            );
            assert_eq!(
                rig.waiting() as i64 - before as i64,
                case["uploaders_added"].as_u64().expect("a count") as i64,
                "{name}: the uploaders the offer added"
            );
            match case["offer_body"].as_str() {
                Some(recorded) => {
                    let mine =
                        pinned_reply(&body, UPLOADER_FIELD, UPLOADER_LITERAL, Some(&rig.base));
                    if case["uploaders_added"].as_u64().unwrap() == 0 {
                        // A refusal carries no uploader, so it compares as it
                        // stands and must carry no body of its own.
                        assert!(mine.is_none(), "{name}: a refusal offers no uploader path");
                        assert_eq!(
                            String::from_utf8_lossy(&body),
                            recorded,
                            "{name}: the offer's body"
                        );
                    } else {
                        assert_eq!(
                            mine.expect("the offer named an uploader"),
                            recorded,
                            "{name}: the offer's body"
                        );
                        assert_eq!(
                            case["max_data_size"].as_u64().expect("a bound") as usize,
                            bound,
                            "{name}: the handler's own bound"
                        );
                    }
                }
                None => assert!(body.is_empty(), "{name}: a refusal carries no body"),
            }

            // ---- the upload ----
            // A case whose offer wrote no uploader path has no upload to run: a
            // refusal at the offer, or a cap whose delegate answers nothing at
            // all, which is the anim-set's shape. The outcome comparisons below
            // run for it as well, because for such a case they are the whole of
            // what was witnessed — the item standing as it was seeded, no asset
            // document and no write — and for the anim-set that is the witness
            // that a delegate which is one commented-out call
            // (`UpdateItemAsset.cs` 26-29) wrote nothing either.
            let uploader = named_uploader(&body);
            if let Some(url) = uploader.as_deref() {
                let len = case["body_len"].as_u64().expect("a length") as usize;
                let payload = recorded_body(len);
                assert_eq!(payload.len(), len, "{name}: the body's length");
                assert_eq!(
                    format!("{:x}", Sha256::digest(&payload)),
                    case["body_sha256"].as_str().expect("a digest"),
                    "{name}: the bytes the pin was sent"
                );
                let (status, body, wire) = if case["upload_method"].as_str().unwrap() == "GET" {
                    get_and_type(&http, url).await
                } else {
                    post_and_type(&http, url, "application/octet-stream", &payload).await
                };
                assert_eq!(
                    wire.as_deref(),
                    Some("text/html;charset=UTF-8"),
                    "{name}: the upload's reply on the wire. `SimpleBinaryHandler.Handle` \
                     sets no type either, and the listener's no-handler branch answers \
                     the same default, so every reply on these two routes carries it"
                );
                assert_eq!(
                    status,
                    case["upload_status"].as_u64().expect("a status") as u16,
                    "{name}: the upload's status"
                );
                match case["upload_body"].as_str() {
                    // A refusal the handler itself answers — a method mismatch, a
                    // body of no bytes, one past `MaxDataSize` — carries no body at
                    // all. `at-the-bound` and `one-byte-over-the-bound` are the two
                    // sides of 10,000,000 (`UpdateItemAsset.cs` 131,
                    // `SimpleBinaryHandler.cs` 103-107): the listener reads a save
                    // uploader's body past that bound, because the pin carries the
                    // limit on the handler rather than on the transport, so the
                    // handler is what answers the 413 and what stores the bytes at
                    // the bound.
                    None => assert!(
                        body.is_empty(),
                        "{name}: the transport's refusal carries no body"
                    ),
                    Some(recorded) => {
                        // A completion compares with its fresh asset id in the
                        // recording's place; a refusal compares as it stands, which
                        // is how `absent-presence` now compares too.
                        match pinned_reply(&body, NEW_ASSET_FIELD, NEW_ASSET_LITERAL, None) {
                            Some(mine) => assert_eq!(mine, recorded, "{name}: the completion"),
                            None => assert_eq!(
                                String::from_utf8_lossy(&body),
                                recorded,
                                "{name}: the refusal the upload answered"
                            ),
                        }
                    }
                }
            }

            // ---- the alerts the module sent the saving avatar ----
            // 341-358: `SendAgentAlertMessage(text, false)` on a permission
            // refusal, before the zero it answers, and `SendAlertMessage(text)`
            // on an item whose permissions carry the bit, before 412 stores.
            // The recording carries both lists in order for every case, including
            // the ones that refuse at the offer and the one whose delegate is
            // commented out: all of them recorded empty, which is the witness that
            // the module never ran for them rather than that nothing was read.
            if let Some(recorded) = case.get("alerts") {
                let queued = rig.alerts().await;
                let chat: Vec<String> = queued
                    .iter()
                    .filter_map(|packet| match packet {
                        ferroan_scene::AvatarPacket::Alert(text) => Some(text.clone()),
                        _ => None,
                    })
                    .collect();
                let dialogs: Vec<String> = queued
                    .iter()
                    .filter_map(|packet| match packet {
                        ferroan_scene::AvatarPacket::AgentAlertModal(text, modal) => {
                            Some(format!("{text} modal={modal}"))
                        }
                        ferroan_scene::AvatarPacket::AgentAlert(text) => {
                            Some(format!("{text} modal=false"))
                        }
                        _ => None,
                    })
                    .collect();
                let expected = |key: &str, read: fn(&serde_json::Value) -> String| -> Vec<String> {
                    recorded
                        .get(key)
                        .and_then(|list| list.as_array())
                        .map(|list| list.iter().map(read).collect())
                        .unwrap_or_default()
                };
                assert_eq!(
                    chat,
                    expected("alerts", |alert| alert
                        .as_str()
                        .unwrap_or_default()
                        .to_owned()),
                    "{name}: the SendAlertMessage texts"
                );
                assert_eq!(
                    dialogs,
                    expected("agent_alerts", |alert| format!(
                        "{} modal={}",
                        alert["message"].as_str().unwrap_or_default(),
                        alert["modal"].as_bool().unwrap_or_default()
                    )),
                    "{name}: the SendAgentAlertMessage texts, none of them modal"
                );
            }
            // The recipient: `remoteClient` is the saving avatar's own client
            // (341-358), and the other registered agent's circuit carries none
            // of it.
            assert!(
                rig.stranger_alerts().await.is_empty(),
                "{name}: the module sends to the saving avatar and to nobody else"
            );

            // ---- what the two services were asked to do ----
            let writes = rig.mock.writes();
            let stored = rig
                .mock
                .paths()
                .iter()
                .filter(|path| *path == "/assets/")
                .count();
            if in_prim {
                // The object arm writes the prim's own row and never reaches the
                // inventory service: `Scene.CapsUpdateItemAsset`'s object branch
                // assigns `item.AssetID` on the part it holds and hands it to
                // `sop.Inventory.UpdateInventoryItem` (`Scene.Inventory.cs`
                // 852-856), and the form writes at 416 belong to the agent
                // branch's `ItemUpdater` alone. So nothing was written here, and
                // what the recording witnesses of the write is the row it left
                // behind and not a form.
                assert!(
                    writes.is_empty(),
                    "{name}: the object arm writes the prim's row, and not the \
                     inventory service"
                );
                // Two of the nine leave no row behind after the offer — one
                // because its item is not there and one because its prim is not
                // — and the other seven do. Three of those seven are rows the
                // offer's own gates left exactly as they were seeded, because
                // 760-786 answers before 852 stores anything; a fourth reached
                // the write and was refused at 782; three ran to 852-856 and name
                // the asset they stored.
                if let Some(recorded) = case.get("object_after").filter(|row| !row.is_null()) {
                    let prim = case["prim_id"]
                        .as_str()
                        .expect("an object case names its prim")
                        .parse()
                        .expect("the recording's prim id is a uuid");
                    let item = case["item"]["id"]
                        .as_str()
                        .expect("an object case that wrote names its row")
                        .parse()
                        .expect("the recording's row id is a uuid");
                    let row = rig
                        .frame
                        .object_item_row(prim, item)
                        .expect("the frame takes a row request")
                        .wait()
                        .await
                        .expect("the frame answers the row")
                        .unwrap_or_else(|| {
                            panic!("{name}: the scene holds no such row after the save")
                        });
                    // The asset the recording labels, named here in the region's own
                    // words: `NEW-ASSET` is the document 854 stored and
                    // `OLD-ASSET` the one the row was seeded with. A case that
                    // refused at 782 stored nothing, so only the cases that
                    // reached 852-856 may name a stored asset, and
                    // `stored_asset` is the one store's own answer.
                    let label = recorded["asset_id"].as_str().expect("the row's asset");
                    let expected = match label {
                        NEW_ASSET_LITERAL => rig.mock.stored_asset().id,
                        RECORDED_OLD_ASSET_LABEL => Uuid::from_u128(RECORDED_OLD_ASSET),
                        other => panic!(
                            "{name}: the recording names {other:?} as the row's asset after the \
                             save, and neither figure here stands for it"
                        ),
                    };
                    assert_eq!(
                        row.asset_id, expected,
                        "{name}: the asset the save left the row on"
                    );
                    // 852-856 assigns the asset on the row and no other field
                    // of it, so every other field is the row it was seeded
                    // with: the name and the description the asset was minted
                    // from, the two types, the flags, and the two the pin's own
                    // constructor defaults and leaves alone
                    // (`TaskInventoryItem.cs` 172-176). 856 is not the whole of
                    // the write — `UpdateInventoryItem` also steps
                    // `m_inventorySerial` and fires `Changed.INVENTORY`
                    // (`SceneObjectPartInventory.cs` 1439-1441) — but neither
                    // of those is a field of the row this compares.
                    assert_eq!(
                        row.name,
                        recorded["name"].as_str().expect("a row name"),
                        "{name}: the save left the row's name"
                    );
                    assert_eq!(
                        row.description,
                        recorded["description"].as_str().expect("a row description"),
                        "{name}: the save left the row's description"
                    );
                    assert_eq!(
                        row.inv_type,
                        recorded["inv_type"].as_i64().expect("an inv type") as i32,
                        "{name}: the save left the row's inventory type"
                    );
                    assert_eq!(
                        row.asset_type,
                        recorded["type"].as_i64().expect("an asset type") as i32,
                        "{name}: the save left the row's asset type"
                    );
                    assert_eq!(
                        row.flags,
                        recorded["flags"].as_u64().expect("the row's flags") as u32,
                        "{name}: the save left the row's flags"
                    );
                    assert_eq!(
                        row.running,
                        recorded["running"].as_bool().expect("a running flag"),
                        "{name}: 852-856 writes the asset and not the row's running flag, which \
                         `TaskInventoryItem`'s constructor set at 172-176"
                    );
                    assert_eq!(
                        row.experience_id,
                        Uuid::parse_str(
                            recorded["experience_id"]
                                .as_str()
                                .expect("an experience id")
                        )
                        .expect("the recording's experience id is a uuid"),
                        "{name}: the save left the row's experience"
                    );
                }
                // 853-854 stores the document 852 minted from the row's own
                // words, and the recording now carries it: 856 assigns the asset
                // id on the row and no other field of it, so the row above
                // witnesses the repoint and not the asset. The cases that were
                // refused or minted no uploader name none, and `stored` counts
                // the store's own POSTs, so this match is the recording and the
                // run agreeing about how many documents were stored and, where
                // one was, what it holds.
                match (case.get("stored").filter(|row| !row.is_null()), stored) {
                    (Some(recorded), 1) => {
                        assert_stored_document(name, recorded, &rig.mock.stored_asset());
                    }
                    (None, 0) => {}
                    (recorded, count) => panic!(
                        "{name}: the recording says {} and the run says {count} stored",
                        if recorded.is_some() {
                            "one asset"
                        } else {
                            "no asset"
                        }
                    ),
                }
            } else {
                match (case.get("stored").filter(|s| !s.is_null()), stored) {
                    (Some(recorded), 1) => {
                        let asset = rig.mock.stored_asset();
                        assert_stored_document(name, recorded, &asset);
                        let before = case["item"]
                            .as_object()
                            .expect("the item the save read before it wrote");
                        let after = case["item_after"]
                            .as_object()
                            .expect("a stored save leaves an item behind");
                        // 416 repoints the item and writes it as 413 left it, so the
                        // first write carries the flags the item had *before* the
                        // save. 730 writes it again when the rule the offer's target
                        // named moved a bit, and that write carries the flags the
                        // recording ends at; 727-728 answers before it when the rule
                        // changed nothing. Comparing the first write against the
                        // second's flags would pass on a region that never applied the
                        // rule at all, so the two are compared against the two rows
                        // the recording carries.
                        let moved = before["flags"] != after["flags"];
                        assert_eq!(
                            writes.len(),
                            usize::from(moved) + 1,
                            "{name}: 416 repoints the item, and 730 {}",
                            if moved {
                                "stored the flags the target moved"
                            } else {
                                "found no bit to move"
                            }
                        );
                        let text = |value: &serde_json::Value| match value {
                            serde_json::Value::String(text) => text.clone(),
                            serde_json::Value::Number(number) => number.to_string(),
                            other => panic!("{name}: {other} is not a value a form carries"),
                        };
                        // Every field but the asset, which the save moves, and the
                        // flags, which each write carries a different one of.
                        for (field, key) in [
                            ("ID", "id"),
                            ("AssetType", "asset_type"),
                            ("InvType", "inv_type"),
                            ("Owner", "owner"),
                            ("Name", "name"),
                            ("Description", "description"),
                            ("CurrentPermissions", "permissions"),
                        ] {
                            let expected = match key {
                                // The pin's owner is the agent it serves as its own;
                                // this rig's is one of its own.
                                "owner" => pin_agent(after[key].as_str().unwrap()).to_string(),
                                _ => text(&after[key]),
                            };
                            for (index, write) in writes.iter().enumerate() {
                                assert_eq!(
                                    form_text(write, field),
                                    expected,
                                    "{name}: write {index} left {field} alone"
                                );
                            }
                        }
                        assert_eq!(
                            form_field(&writes[0], "AssetID"),
                            asset.id.to_string(),
                            "{name}: 413 moved the item onto the asset 412 minted"
                        );
                        assert_eq!(
                            form_field(&writes[0], "Flags"),
                            text(&before["flags"]),
                            "{name}: and 416 wrote the flags the item had"
                        );
                        if moved {
                            // The second write's asset id is the rig's own artifact and
                            // not the product's: 723 re-reads from a queue of seeded
                            // rows, so it hands back the item as it was seeded where
                            // the pin's service — which stores at 416 before 723
                            // reads — hands back the repointed one.
                            // `a_script_save_keeps_the_compile_target_the_editor_named`
                            // records the same limitation; the flags are the field the
                            // recording witnesses.
                            assert_eq!(
                                form_field(&writes[1], "Flags"),
                                text(&after["flags"]),
                                "{name}: 729 stored the flags the rule gave"
                            );
                        }
                    }
                    // The store was asked and took nothing, which is what
                    // `an-asset-store-that-refuses` records: 414 answered
                    // `UUID.Zero` (177-180), 419 never read it, and 416 wrote the
                    // item onto an asset the store never took. Ferroan discards 414's
                    // answer as the pin does, so the repointing and the write both
                    // happen and the reply still names the new id — which is the
                    // state [D-Q857](../../../docs/decisions/D-Q857-a-save-the-services-refuse-still-answers-the-new-asset-id.md)
                    // records rather than a second outcome.
                    (None, 1) => {
                        assert_eq!(writes.len(), 1, "{name}: 416 wrote the move");
                        assert_eq!(
                            form_field(&writes[0], "AssetID"),
                            rig.mock.stored_asset().id.to_string(),
                            "{name}: onto the asset 412 minted, which 414 never took"
                        );
                        assert_eq!(
                            form_field(&writes[0], "Flags"),
                            case["item"]["flags"].as_i64().unwrap().to_string(),
                            "{name}: and left the flags where they were"
                        );
                    }
                    (None, 0) => {
                        assert!(
                            writes.is_empty(),
                            "{name}: nothing stored, so nothing written"
                        );
                        // And the item is the item it was seeded as. Every refusal the
                        // module answers runs before 412, and the anim-set's delegate
                        // never runs at all, so no `UpdateItem` reached the service and
                        // the read-back is the row the seed put there. This is the
                        // field that tells a case which answered nothing from one that
                        // answered nothing *after* writing.
                        assert_eq!(
                            case["item_after"], case["item"],
                            "{name}: no upload ran, so the item stands as it was seeded"
                        );
                    }
                    (.., count) => panic!("{name}: {count} asset documents for one save"),
                }
            }

            // ---- whether the upload left an uploader behind ----
            // Only a case that reached an uploader can answer this: the recording
            // reads it off the listener after `process` ran, and a case with no
            // uploader path has no `process` to run.
            if let (Some(url), Some(recorded)) = (
                uploader.as_deref(),
                case.get("uploader_kept").and_then(|kept| kept.as_bool()),
            ) {
                // `process`'s first act is `Stop()`, which removes the handler,
                // so a body that reached it leaves no uploader behind; the
                // transport's own 400 and 413 are answered before it and leave
                // it where it was. The recording reads that as whether the
                // handler is still on the listener. The same fact on this side
                // is whether a second POST with a body that would have been
                // admitted runs the save again. Its status is not the witness:
                // `no_handler` answers a POST of another content type to an
                // unowned path with 200 and no body, as
                // `BaseHttpServer.HandleRequest` does.
                let routes = rig.mock.paths().len();
                post_bytes(&http, url, b"the saved bytes").await;
                assert_eq!(
                    rig.mock.paths().len() > routes,
                    recorded,
                    "{name}: the second POST, and the upload that {} the uploader",
                    if recorded { "kept" } else { "consumed" }
                );
            }
        }
        assert_eq!(
            replayed + skipped,
            cases.len(),
            "every recorded case is replayed or named as one this cannot answer for"
        );
        assert_eq!(
            skipped, 4,
            "the two addresses and the two writes that raise rather than refuse"
        );
    }

    async fn seed_cap(http: &reqwest::Client, base: &str, seed: &str) -> String {
        let (status, bytes) = post_bytes_type(
            http,
            &format!("{base}{seed}"),
            "application/llsd+xml",
            &to_xml(&{
                let mut names = Llsd::new_array();
                names.push("NewFileAgentInventory");
                names
            }),
        )
        .await;
        assert_eq!(status, 200);
        from_xml(&bytes)
            .unwrap()
            .get("NewFileAgentInventory")
            .as_str()
            .to_owned()
    }

    async fn post_llsd(http: &reqwest::Client, url: &str, body: &[u8]) -> Llsd {
        let (status, bytes) = post_bytes_type(http, url, "application/llsd+xml", body).await;
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
        from_xml(&bytes).unwrap()
    }

    async fn post_bytes(http: &reqwest::Client, url: &str, body: &[u8]) -> (u16, Vec<u8>) {
        post_bytes_type(http, url, "application/octet-stream", body).await
    }

    async fn post_bytes_type(
        http: &reqwest::Client,
        url: &str,
        content_type: &str,
        body: &[u8],
    ) -> (u16, Vec<u8>) {
        let response = http
            .post(url)
            .header("content-type", content_type)
            .body(body.to_vec())
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        let bytes = response.bytes().await.unwrap().to_vec();
        (status, bytes)
    }

    /// A POST or a GET whose reply's `Content-Type` the caller compares. The
    /// recording reads the handler's own header, which both savers leave null;
    /// this is the header a listener sees, which `HttpResponse` fills with its
    /// default (`HttpResponse.cs` 10, read at 262).
    async fn post_and_type(
        http: &reqwest::Client,
        url: &str,
        content_type: &str,
        body: &[u8],
    ) -> (u16, Vec<u8>, Option<String>) {
        let response = http
            .post(url)
            .header("content-type", content_type)
            .body(body.to_vec())
            .send()
            .await
            .unwrap();
        let (status, wire) = wire_of(&response);
        let bytes = response.bytes().await.unwrap().to_vec();
        (status, bytes, wire)
    }

    async fn get_and_type(http: &reqwest::Client, url: &str) -> (u16, Vec<u8>, Option<String>) {
        let response = http.get(url).send().await.unwrap();
        let (status, wire) = wire_of(&response);
        let bytes = response.bytes().await.unwrap().to_vec();
        (status, bytes, wire)
    }

    fn wire_of(response: &reqwest::Response) -> (u16, Option<String>) {
        let status = response.status().as_u16();
        let wire = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        (status, wire)
    }

    #[tokio::test]
    async fn an_offer_shortens_the_name_and_the_description() {
        let agent = Uuid::from_u128(0x31);
        let caps = offer_harness(agent, "/CAPS/000000310000/");
        let emoji_name = format!("{}{}", "a".repeat(63), "😀");
        let emoji_desc = format!("{}{}", "b".repeat(127), "😀");
        let answer = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_fields(&emoji_name, &emoji_desc),
        ));
        assert_eq!(
            from_xml(&answer.body).unwrap().get("state").as_str(),
            "upload"
        );
        let kept = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_fields(&"n".repeat(64), &"d".repeat(128)),
        ));
        assert_eq!(
            from_xml(&kept.body).unwrap().get("state").as_str(),
            "upload"
        );
        let cut = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            offer_fields(&"n".repeat(80), &"d".repeat(200)),
        ));
        assert_eq!(from_xml(&cut.body).unwrap().get("state").as_str(), "upload");
        let slots = caps
            .upload
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(slots[0].name, "a".repeat(63));
        assert_eq!(slots[0].description, "b".repeat(127));
        assert_eq!(slots[1].name, "n".repeat(64));
        assert_eq!(slots[1].description, "d".repeat(128));
        assert_eq!(slots[2].name, "n".repeat(64));
        assert_eq!(slots[2].description, "d".repeat(128));
        assert!(slots[0].name.is_char_boundary(slots[0].name.len()));
        assert!(
            slots[0]
                .description
                .is_char_boundary(slots[0].description.len())
        );
    }

    #[tokio::test]
    async fn a_mesh_fee_past_64_kib_still_offers_an_upload() {
        let agent = Uuid::from_u128(0x33);
        let caps = offer_harness(agent, "/CAPS/000000330000/");
        let answer = caps.upload_offer(&exchange(
            agent,
            "NewFileAgentInventory",
            "/seed",
            mesh_fee_over_64_kib(),
        ));
        let parsed = from_xml(&answer.body).unwrap();
        assert_eq!(parsed.get("state").as_str(), "upload");
        assert_eq!(parsed.get("data").get("resource_cost").as_f64(), 0.0);
        let slots = caps
            .upload
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(slots.len(), 1);
        assert!(slots[0].mesh);
        assert_eq!(slots[0].description, "synthetic model");
    }
}

/// Deterministic, bounded fuzz of the CAPS request-body handlers (Q584).
///
/// The handlers in this file are what the region runs on a viewer's CAPS
/// POST: the LLSD body is decoded with `from_xml` and the fields read with
/// the `Llsd` accessors, the asset query and range come from the request
/// line. The contract is the one AGENTS.md section 6 sets for anything from
/// outside: every input, valid or not, gets a structured answer, and nothing
/// panics, hangs, loops without end or grows past the bounds this file and
/// `docs/LIMITS.md` already carry (`region.cap-body-bytes` bounds the body
/// at the listener, `inventory.fetch-folders`, `inventory.fetch-items` and
/// the upload caps bound what a body can build here).
///
/// The inputs are the oracle LLSD XML captures under
/// `fixtures/oracle/llsd`, realistic viewer bodies for each capability, and
/// fuzzed query and range strings, mutated with a fixed-seed PRNG: byte
/// flips, inserts, deletes, truncations, span duplications and splices. The
/// seed, the corpus and the iteration count are fixed, so the run replays
/// identically. A failure prints the input as hex for replay. A local bake
/// stands in for the asset service on the fixture UUID the query corpus
/// addresses, so the asset exchanges reach the range slicer through the
/// region cache, and the run asserts a 206 answer to prove the slicer ran.
/// No network: the inventory and asset clients are absent, the asset
/// service is never reached, and the uploader registry is local.
#[cfg(test)]
mod caps_fuzz {
    use super::*;

    /// Fixed seed: the same inputs on every run and every machine.
    const FUZZ_SEED: u64 = 0x5184_0584_0000_0002;
    /// Handler invocations, each through one capability name.
    const FUZZ_ITERS: usize = 2_000;
    /// One handler call past this is a hang and fails the test.
    const FUZZ_PER_CALL: Duration = Duration::from_secs(10);
    /// Bodies and strings past this are cut: the listener's own cap is far
    /// larger, and a smaller bound keeps the run fast without losing the
    /// edge cases the corpus carries.
    const FUZZ_MAX_BYTES: usize = 64 * 1024;

    /// Bytes that mean something to LLSD XML or to the query and range
    /// syntax, plus the encodings and control bytes the readers
    /// special-case.
    const FUZZ_ALPHABET: &[u8] = &[
        0x00, 0x09, 0x0a, 0x0d, 0x20, 0x21, 0x22, 0x23, 0x25, 0x26, 0x27, 0x2b, 0x2d, 0x2e, 0x2f,
        0x30, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x5b, 0x5d, 0x61, 0x62, 0x64, 0x69, 0x6b, 0x6c,
        0x72, 0x73, 0x74, 0x75, 0x7b, 0x7d, 0x80, 0xc3, 0xa9, 0xef, 0xbb, 0xbf, 0xff, 0xfe,
    ];

    /// SplitMix64: deterministic, dependency free.
    struct FuzzRng(u64);

    impl FuzzRng {
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: usize) -> usize {
            if n == 0 {
                0
            } else {
                (self.next_u64() % n as u64) as usize
            }
        }

        fn byte(&mut self) -> u8 {
            (self.next_u64() >> 32) as u8
        }
    }

    fn hex_of(bytes: &[u8]) -> String {
        const HEAD: usize = 512;
        let head = &bytes[..bytes.len().min(HEAD)];
        let head: String = head.iter().map(|byte| format!("{byte:02x}")).collect();
        if bytes.len() > HEAD {
            format!("{head}… ({} bytes)", bytes.len())
        } else {
            head
        }
    }

    /// One mutation of `base`, the same operation set the LLSD fuzz uses.
    fn mutate(rng: &mut FuzzRng, base: &[u8], all: &[Vec<u8>]) -> Vec<u8> {
        let mut out = base.to_vec();
        if out.is_empty() {
            let n = 1 + rng.below(8);
            for _ in 0..n {
                out.push(FUZZ_ALPHABET[rng.below(FUZZ_ALPHABET.len())]);
            }
            return out;
        }
        let ops = 1 + rng.below(4);
        for _ in 0..ops {
            match rng.below(11) {
                0 => {
                    let i = rng.below(out.len());
                    out[i] = FUZZ_ALPHABET[rng.below(FUZZ_ALPHABET.len())];
                }
                1 => {
                    let i = rng.below(out.len() + 1);
                    out.insert(i, FUZZ_ALPHABET[rng.below(FUZZ_ALPHABET.len())]);
                }
                2 => {
                    let i = rng.below(out.len());
                    out.remove(i);
                }
                3 => {
                    let n = rng.below(out.len() + 1);
                    out.truncate(n);
                }
                4 => {
                    let a = rng.below(out.len());
                    let b = a + 1 + rng.below(out.len() - a);
                    let span = out[a..b].to_vec();
                    let at = rng.below(out.len() + 1);
                    out.splice(at..at, span);
                }
                5 => {
                    let n = rng.below(17);
                    for _ in 0..n {
                        out.push(rng.byte());
                    }
                }
                6 => {
                    let i = rng.below(out.len());
                    out[i] = out[i].wrapping_add(if rng.next_u64() & 1 == 0 { 1 } else { 0xff });
                }
                7 => {
                    let a = rng.below(out.len());
                    let b = a + 1 + rng.below(out.len() - a);
                    for slot in &mut out[a..b] {
                        *slot = 0;
                    }
                }
                8 => {
                    let a = rng.below(out.len());
                    let b = rng.below(out.len());
                    out.swap(a, b);
                }
                9 => {
                    let src = &all[rng.below(all.len())];
                    if src.is_empty() {
                        continue;
                    }
                    let a = rng.below(out.len() + 1);
                    let take = rng.below(src.len() + 1);
                    let span = src[..take].to_vec();
                    out.splice(a..a, span);
                }
                _ => {
                    let src = &all[rng.below(all.len())];
                    if src.is_empty() {
                        continue;
                    }
                    let cut = rng.below(src.len() + 1);
                    out = src[..cut].to_vec();
                }
            }
            if out.len() > FUZZ_MAX_BYTES {
                out.truncate(FUZZ_MAX_BYTES);
            }
            if out.is_empty() {
                out.push(FUZZ_ALPHABET[rng.below(FUZZ_ALPHABET.len())]);
            }
        }
        out
    }

    /// A folder request body of the shape `FetchInventoryDescendents2`
    /// takes from a viewer.
    fn folders_body(count: usize, folder: u128) -> Vec<u8> {
        let mut folders = Llsd::new_array();
        for i in 0..count {
            let mut one = Llsd::new_map();
            one.insert("folder_id", Uuid::from_u128(folder.wrapping_add(i as u128)));
            one.insert("owner_id", Uuid::from_u128(7));
            one.insert("fetch_folders", i % 2 == 0);
            one.insert("fetch_items", i % 3 == 0);
            folders.push(one);
        }
        let mut map = Llsd::new_map();
        map.insert("folders", folders);
        to_xml(&map)
    }

    /// An item request body of the shape `FetchInventory2` takes.
    fn items_body(count: usize) -> Vec<u8> {
        let mut items = Llsd::new_array();
        for i in 0..count {
            let mut one = Llsd::new_map();
            one.insert("item_id", Uuid::from_u128(0x1000 + i as u128));
            items.push(one);
        }
        let mut map = Llsd::new_map();
        map.insert("items", items);
        to_xml(&map)
    }

    /// An upload offer body of the shape `NewFileAgentInventory` takes.
    fn offer_body(asset_type: &str, name_len: usize) -> Vec<u8> {
        let mut map = Llsd::new_map();
        map.insert("asset_type", asset_type);
        map.insert("inventory_type", "");
        map.insert("name", "n".repeat(name_len));
        map.insert("description", "d".repeat(name_len));
        map.insert("folder_id", Uuid::from_u128(9));
        map.insert("next_owner_mask", 0x0008_e000u32 as i32);
        map.insert("group_mask", 0);
        map.insert("everyone_mask", 0);
        to_xml(&map)
    }

    /// The corpus: oracle XML captures, the realistic bodies above, and the
    /// upload-complete body of an accepted offer.
    fn corpus() -> Vec<Vec<u8>> {
        let mut seeds: Vec<Vec<u8>> = Vec::new();
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/oracle/llsd/xml");
        let mut paths: Vec<std::path::PathBuf> = Vec::new();
        fn walk(dir: &std::path::PathBuf, paths: &mut Vec<std::path::PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, paths);
                } else {
                    paths.push(path);
                }
            }
        }
        walk(&dir, &mut paths);
        paths.sort();
        let mut oracle_read = 0usize;
        for path in paths {
            if let Ok(bytes) = std::fs::read(&path)
                && bytes.len() <= FUZZ_MAX_BYTES
            {
                seeds.push(bytes);
                oracle_read += 1;
            }
        }
        // The module doc and docs/found/Q584.md say the run drives the
        // handlers with the oracle XML captures. `walk` returns silently
        // when the directory is missing and unreadable files are skipped,
        // and the synthetic bodies below are pushed unconditionally, so
        // without this count a missing fixture tree would shrink the corpus
        // to the synthetic bodies and the run would report a pass over less
        // coverage than it claims.
        assert!(
            oracle_read > 0,
            "no oracle LLSD XML captures could be read from {}; the run must \
             not silently continue with only the synthetic bodies",
            dir.display()
        );
        seeds.push(folders_body(1, 0x21));
        seeds.push(folders_body(70, 0x21));
        seeds.push(folders_body(1, u128::MAX));
        seeds.push(items_body(1));
        seeds.push(items_body(300));
        seeds.push(offer_body("texture", 4));
        seeds.push(offer_body("mesh", 4));
        seeds.push(offer_body("sound", 200));
        seeds.push(offer_body("", 0));
        seeds.push(b"<llsd><map><key>folders</key></map></llsd>".to_vec());
        seeds.push(b"<llsd><map><key>items</key><integer>1</integer></map></llsd>".to_vec());
        seeds.push(b"<llsd><array><map><key>item_id</key><uuid>97f4aeca-88a1-42a1-b385-b97b18abb255</uuid></map></array></llsd>".to_vec());
        seeds
    }

    /// Query and range strings the asset handler reads, valid and broken.
    fn query_corpus() -> Vec<String> {
        let id = Uuid::from_u128(0xba4e).to_string();
        [
            format!("texture_id={id}"),
            format!("mesh_id={id}&x=1"),
            "texture_id=".to_owned(),
            "texture_id=%00".to_owned(),
            "texture_id[]=1&texture_id[]=2".to_owned(),
            "unknown_id=1".to_owned(),
            "texture_id=not-a-uuid".to_owned(),
            format!("texture_id={}&", "a".repeat(5_000)),
            "a=1&a=2&a=3".to_owned(),
            "%".to_owned(),
            "texture_id=97f4aeca-88a1-42a1-b385-b97b18abb255%00".to_owned(),
            String::new(),
        ]
        .into_iter()
        .collect()
    }

    fn range_corpus() -> Vec<String> {
        [
            "bytes=0-0".to_owned(),
            "bytes=1-3".to_owned(),
            "bytes=24-".to_owned(),
            "bytes=40-50".to_owned(),
            "bytes=-5".to_owned(),
            "bytes=5-".to_owned(),
            "bytes=a-b".to_owned(),
            "bytes=99999999999999999999-".to_owned(),
            "bytes=0-0,2-2".to_owned(),
            "items=0-1".to_owned(),
            "bytes=0-0 bytes=1-1".to_owned(),
            String::new(),
        ]
        .into_iter()
        .collect()
    }

    /// The capability names the region serves from this file.
    const NAMES: &[&str] = &[
        "FetchInventoryDescendents2",
        "FetchLibDescendents2",
        "FetchInventory2",
        "FetchLib2",
        "GetTexture",
        "GetMesh",
        "GetMesh2",
        "ViewerAsset",
        "NewFileAgentInventory",
        "",
    ];

    /// The harness's one worker thread for guarded calls, addressed by the
    /// sender the calling thread holds. The worker exits when the sender
    /// goes away at thread end.
    struct GuardWorker {
        sender: std::sync::mpsc::Sender<Box<dyn FnOnce() + Send>>,
    }

    thread_local! {
        static GUARD_WORKER: std::cell::RefCell<Option<GuardWorker>> =
            const { std::cell::RefCell::new(None) };
    }

    /// Run one job on the worker thread, starting the worker when this is
    /// the harness's first call.
    fn send_guard_job(job: Box<dyn FnOnce() + Send>) {
        GUARD_WORKER.with(|worker| {
            let mut worker = worker.borrow_mut();
            if worker.is_none() {
                let (send, receive) = std::sync::mpsc::channel::<Box<dyn FnOnce() + Send>>();
                std::thread::spawn(move || {
                    while let Ok(job) = receive.recv() {
                        job();
                    }
                });
                *worker = Some(GuardWorker { sender: send });
            }
            // The send fails only when the worker is gone, which cannot
            // happen while this thread holds the sender; the receive in
            // `guarded_call` reports that shape as the hang it would be.
            let _ = worker
                .as_ref()
                .expect("the worker was set above")
                .sender
                .send(job);
        });
    }

    /// One handler call under the wall-clock guard, with the input named on
    /// a panic so the finding replays.
    ///
    /// The call runs on the harness's single reusable worker thread:
    /// `catch_unwind` and an after-the-fact `elapsed` only measure a call
    /// that returns, so a handler that never returns would hang the suite
    /// instead of failing it. The worker reports its outcome and its
    /// measured time; when the wait times out at `FUZZ_PER_CALL` the test
    /// prints the input for replay and aborts the process, because the
    /// worker cannot be cancelled and would otherwise keep running —
    /// holding the runtime handle alive through the remaining tests —
    /// after the failure. The worker is one thread for the whole run, not
    /// one per call: a burst of microsecond calls that spawned and dropped
    /// a thread each accumulates exiting threads — the reply is sent
    /// before the child's OS teardown ends — against a host with a thread
    /// limit. It is test-only and dies with the calling thread: the sender
    /// it holds goes away at thread end and the worker exits.
    fn guarded_call(
        label: &str,
        name: &str,
        body: &[u8],
        call: impl FnOnce() -> CapAnswer + Send + 'static,
    ) -> CapAnswer {
        let (tx, rx) = std::sync::mpsc::channel();
        send_guard_job(Box::new(move || {
            let started = Instant::now();
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(call));
            let _ = tx.send((outcome, started.elapsed()));
        }));
        let (outcome, elapsed) = match rx.recv_timeout(FUZZ_PER_CALL) {
            Ok(pair) => pair,
            Err(error) => {
                // The worker cannot be cancelled: it is inside the loop
                // that failed to end. Print the replay input, then abort so
                // a stuck worker cannot outlive the failure — left running
                // it would burn a core through the rest of the lib test
                // binary and hold the runtime handle alive past the failed
                // test's unwind.
                eprintln!(
                    "{label} {name}: one call did not finish within {FUZZ_PER_CALL:?} ({error}); \
                     an unbounded loop or allocation. Body: {} bytes, {}",
                    body.len(),
                    hex_of(body)
                );
                std::process::abort()
            }
        };
        assert!(
            elapsed < FUZZ_PER_CALL,
            "{label} {name}: one call took {elapsed:?}, past the {:?} limit. Body: {} bytes, {}",
            FUZZ_PER_CALL,
            body.len(),
            hex_of(body)
        );
        match outcome {
            Ok(answer) => answer,
            Err(payload) => panic!(
                "{label} {name} panicked on {} bytes: {}\npayload: {payload:?}",
                body.len(),
                hex_of(body)
            ),
        }
    }

    /// The worker's call for one handler: the runtime handle and the
    /// handler instance, both cheap to clone, with the exchange moved in.
    fn worker_call(
        handle: tokio::runtime::Handle,
        caps: &Arc<FetchCaps>,
        exchange: CapExchange,
    ) -> impl FnOnce() -> CapAnswer + Send + 'static {
        let caps = Arc::clone(caps);
        move || handle.block_on(caps.handle(exchange))
    }

    /// Extract the uploader path the offer answer carries, so a later
    /// iteration can drive `upload_complete` against a real pending slot.
    /// The path comes from this handler's own answer; the test only uses it
    /// as a request address, never as an expected value.
    fn offered_path(answer: &CapAnswer) -> Option<String> {
        if !answer.status.is_success() {
            return None;
        }
        let text = String::from_utf8_lossy(&answer.body);
        let start = text.find("http://127.0.0.1:9")? + "http://127.0.0.1:9".len();
        let rest = text.get(start..)?.split('<').next()?.trim_end_matches('/');
        if rest.is_empty() {
            None
        } else {
            Some(rest.to_owned())
        }
    }

    #[test]
    fn the_caps_body_handlers_survive_seeded_fuzzing() {
        // Hold the agent-upload proof lock for the whole run: the corpus
        // offers, the fresh offers and the refused pairs raise the
        // process-global `region.agent-uploads` counter by design, and
        // `tests::one_agent_cannot_fill_every_upload_path` asserts its own
        // refusal is that counter's exact delta.
        let _proof = super::AGENT_UPLOAD_PROOF
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime for the fuzz run");
        // The handle is what the fuzz worker thread carries; it is cheap to
        // clone and outlives every call made through it.
        let handle = runtime.handle();
        // Four agents: the per-agent caps (64 grants, 8 waiting uploads)
        // are bounds the handlers must keep, so one agent alone would stop
        // offering after the first batches. Rotating keeps the offer and
        // completion paths live for the whole run, and the refusals a full
        // agent draws are themselves covered.
        let agents: Vec<Uuid> = (1..=4u128)
            .map(|i| Uuid::from_u128(0x584_0000 + i))
            .collect();
        // A local bake for the fixture UUID the query corpus addresses. The
        // asset handler answers a region-cache hit before it asks the asset
        // service (`RegionAssetConnectorModule.Get`), so the corpus's valid
        // `texture_id` and `mesh_id` queries reach `slice_range` through
        // the cache instead of stopping at the 503 a missing asset service
        // returns, and the run stays network-free. The bytes are fuzz
        // input, not a decoded expectation; only the range slicer's own
        // structure is asserted below.
        let bakes = Arc::new(crate::viewer_bakes::BakeUploads::new());
        bakes.remember(crate::viewer_bakes::LocalAsset {
            id: Uuid::from_u128(0xba4e),
            name: "Baked Texture".to_owned(),
            type_code: 0,
            creator: Uuid::from_u128(1).to_string(),
            temporary: true,
            local: true,
            flags: 0,
            data: b"bake-body-0123456789-abcdef".to_vec(),
        });
        let caps = Arc::new(FetchCaps {
            inventory: None,
            assets: None,
            library: Library::absent(),
            bad: Mutex::new(Vec::new()),
            upload: Mutex::new(Vec::new()),
            save: Mutex::new(Vec::new()),
            permissions_bypass: false,
            script_editors: ScriptEditors::All,
            script_engine_choice: true,
            gate: std::sync::OnceLock::new(),
            routes: std::sync::OnceLock::new(),
            local: std::sync::OnceLock::new(),
            dynamic: std::sync::OnceLock::new(),
            money: None,
            public_base: "http://127.0.0.1:9".into(),
            frame: std::sync::OnceLock::new(),
            inventory_access: true,
        });
        let registry =
            ferroan_client::CapsRegistry::new("http://127.0.0.1:9/").expect("a local registry");
        caps.bind_uploader_routes(registry.uploader_routes());
        caps.bind_local_assets(Arc::clone(&bakes));
        for agent in &agents {
            registry
                .register_agent(&format!("/CAPS/{}/0000/", agent.simple()), *agent)
                .expect("each fuzz agent registers");
        }

        // corpus() fails the test itself when the oracle XML fixture tree
        // is missing or empty, so a pass always includes the oracle
        // captures alongside the synthetic bodies.
        let seeds = corpus();
        let queries = query_corpus();
        let ranges = range_corpus();
        // Answers that came back 206 Partial Content: the proof that
        // `slice_range` ran, asserted at the end of the test.
        let mut partial = 0usize;

        let ask = |agent: Uuid,
                   name: &'static str,
                   method: &'static str,
                   query: String,
                   range: Option<String>,
                   path: String,
                   body: Vec<u8>| CapExchange {
            name: name.to_owned(),
            path,
            method: method.to_owned(),
            query,
            range,
            body,
            agent_id: agent,
            peer: None,
        };
        // An unmutated offer for `agent`; the path it carries, when the
        // handler accepts it.
        let fresh_offer = |agent: Uuid| -> Option<String> {
            let offer = ask(
                agent,
                "NewFileAgentInventory",
                "POST",
                String::new(),
                None,
                "/seed".into(),
                offer_body("texture", 4),
            );
            let body_for_label = offer.body.clone();
            let answer = guarded_call(
                "offer",
                "NewFileAgentInventory",
                &body_for_label,
                worker_call(handle.clone(), &caps, offer),
            );
            offered_path(&answer)
        };

        // Every corpus document through every name, as it is, on its own
        // handler instance so the mutation loop starts with empty slots and
        // an empty grant list.
        {
            let corpus_caps = Arc::new(FetchCaps {
                inventory: None,
                assets: None,
                library: Library::absent(),
                bad: Mutex::new(Vec::new()),
                upload: Mutex::new(Vec::new()),
                save: Mutex::new(Vec::new()),
                permissions_bypass: false,
                script_editors: ScriptEditors::All,
                script_engine_choice: true,
                gate: std::sync::OnceLock::new(),
                routes: std::sync::OnceLock::new(),
                local: std::sync::OnceLock::new(),
                dynamic: std::sync::OnceLock::new(),
                money: None,
                public_base: "http://127.0.0.1:9".into(),
                frame: std::sync::OnceLock::new(),
                inventory_access: true,
            });
            let corpus_registry =
                ferroan_client::CapsRegistry::new("http://127.0.0.1:9/").expect("a registry");
            corpus_caps.bind_uploader_routes(corpus_registry.uploader_routes());
            corpus_caps.bind_local_assets(Arc::clone(&bakes));
            let agent = agents[0];
            corpus_registry
                .register_agent(&format!("/CAPS/{}/0000/", agent.simple()), agent)
                .expect("the corpus agent registers");
            for doc in &seeds {
                for name in NAMES {
                    let exchange = ask(
                        agent,
                        name,
                        "POST",
                        String::new(),
                        None,
                        "/seed".into(),
                        doc.clone(),
                    );
                    let answer = guarded_call(
                        "corpus",
                        name,
                        doc,
                        worker_call(handle.clone(), &corpus_caps, exchange),
                    );
                    let _ = answer;
                }
            }
            // The asset handler also reads the query and the range: every
            // query against the three selected ranges, once each. These
            // exchanges carry an empty body and read no corpus document,
            // so nesting them inside the document loop only repeated the
            // same calls once per document.
            for query in &queries {
                for range in [&ranges[0], &ranges[4], &ranges[7]] {
                    let exchange = ask(
                        agent,
                        "GetTexture",
                        "GET",
                        query.clone(),
                        (!range.is_empty()).then_some(range.clone()),
                        "/texture".into(),
                        Vec::new(),
                    );
                    let answer = guarded_call(
                        "corpus-query",
                        "GetTexture",
                        query.as_bytes(),
                        worker_call(handle.clone(), &corpus_caps, exchange),
                    );
                    if answer.status == StatusCode::PARTIAL_CONTENT {
                        partial += 1;
                    }
                    // The fixture query with a parseable range must reach
                    // `slice_range`: the local bake answers it, so the
                    // status is 206 and not the 503 a missing asset service
                    // would return before the slicer. Of the three selected
                    // ranges only `bytes=-5` parses into one here: the end
                    // of 0 in `bytes=0-0` is the full-body rule
                    // `ranges_follow_the_asset_handler` pins, and the huge
                    // start in `bytes=99999999999999999999-` does not fit
                    // an i32.
                    if query == &queries[0] && *range == ranges[4] {
                        assert_eq!(
                            answer.status,
                            StatusCode::PARTIAL_CONTENT,
                            "texture_id for the fixture bake with bytes=-5 \
                             must be served as partial content, not refused \
                             before the range slicer"
                        );
                    }
                }
            }
        }

        // Seeded mutations through one name each. Every fourth iteration is
        // an offer-and-completion pair on one rotating agent: the mutated
        // body posts to the path the unmutated offer of the same iteration
        // carries, so `upload_complete` runs against a live slot every time
        // the handler accepts the pair, and the completion revokes both the
        // slot and the grant, keeping the bounds clear for the next pair.
        // A refused pair (a full agent) is a covered refusal, not a skip.
        let mut rng = FuzzRng(FUZZ_SEED);
        let mut pending: Vec<(Uuid, String)> = Vec::new();
        // The query and range strings the asset branch mutates, collected
        // once before the loop: collecting them consumes no rng, so the
        // seeded stream is unchanged by the hoist.
        let query_seeds: Vec<Vec<u8>> = queries.iter().map(|q| q.as_bytes().to_vec()).collect();
        let range_seeds: Vec<Vec<u8>> = ranges.iter().map(|r| r.as_bytes().to_vec()).collect();
        for index in 0..FUZZ_ITERS {
            let base = &seeds[rng.below(seeds.len())];
            let body = mutate(&mut rng, base, &seeds);
            let pair = index % 4 == 3;
            let agent = agents[index / 4 % agents.len()];
            let exchange = if pair {
                let path = match pending.pop() {
                    Some((owner, path)) if owner == agent => Some(path),
                    _ => fresh_offer(agent),
                };
                match path {
                    Some(path) => {
                        // The upload completion of an earlier offer.
                        ask(agent, "", "POST", String::new(), None, path, body)
                    }
                    None => {
                        // The agent is full; the refusal is the coverage.
                        ask(agent, "", "POST", String::new(), None, "/seed".into(), body)
                    }
                }
            } else if rng.below(4) == 0 {
                // An asset fetch with a mutated query and range.
                let pick = rng.below(query_seeds.len());
                let query = mutate(&mut rng, &query_seeds[pick], &query_seeds);
                let pick = rng.below(range_seeds.len());
                let range = mutate(&mut rng, &range_seeds[pick], &range_seeds);
                let method = if rng.next_u64() & 1 == 0 {
                    "GET"
                } else {
                    "POST"
                };
                let name = NAMES[rng.below(NAMES.len())];
                ask(
                    agent,
                    name,
                    method,
                    String::from_utf8_lossy(&query).into_owned(),
                    Some(String::from_utf8_lossy(&range).into_owned()),
                    "/texture".into(),
                    body,
                )
            } else {
                let name = NAMES[rng.below(NAMES.len())];
                ask(
                    agent,
                    name,
                    "POST",
                    String::new(),
                    None,
                    "/seed".into(),
                    body,
                )
            };
            let label = format!("mutation #{index}");
            let body_for_label = exchange.body.clone();
            let offered_name = exchange.name.clone();
            let offer_agent = exchange.agent_id;
            let answer = guarded_call(
                &label,
                &offered_name,
                &body_for_label,
                worker_call(handle.clone(), &caps, exchange),
            );
            if answer.status == StatusCode::PARTIAL_CONTENT {
                partial += 1;
            }
            if offered_name == "NewFileAgentInventory"
                && let Some(path) = offered_path(&answer)
            {
                pending.push((offer_agent, path));
                // The handler bounds this list far lower; the harness
                // keeps at most one per agent so a pair always finds one.
                if pending.len() > agents.len() {
                    pending.remove(0);
                }
            }
        }
        // The run must actually reach the range slicer: at least one 206
        // Partial Content across the corpus and the mutations. Before the
        // fixture bake and the predicate fix this count was zero — every
        // valid query stopped at the 503 a missing asset service returns.
        assert!(
            partial > 0,
            "no asset fetch reached slice_range: zero 206 Partial Content \
             answers in the whole run"
        );
    }
}
