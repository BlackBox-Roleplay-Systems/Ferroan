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
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//     (`DebugLevel` 49, the fields 51–54 and `Enabled` 59, `Initialise`
//      64–76, `AddRegion` 78–93, `RemoveRegion` 95–104, `RegionLoaded`
//      106–151, `Close` 153–158, `HandleDebugAttachmentsLog` 160–171,
//      `HandleDebugAttachmentsStatus` 173–177, `HandleShowAttachmentsCommand`
//      179–221, `GetAttachmentsReport` 223–251, `SendConsoleOutput` 253–259,
//      `HandleSetAutoGrantAttachPerms` 261–282, `OnScriptStarted` 290–295,
//      `OnScriptStopped` 297–309, `UpdateAttachmentPosition` 979–986,
//      `SubscribeToClientEvents` 995–1003 and `UnsubscribeFromClientEvents`
//      1008–1016)
//   Source/OpenSim.Region.ClientStack.LindenCaps/RegionConsoleModule.cs
//     (`SendConsoleOutput` 110–120, `RunCommand` 122–132 and `AddCommand`
//      151–154)
//   Source/OpenSim.Region.Framework/Scenes/SceneBase.cs (`AddCommand`
//     overloads 531–593)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (`m_extraSettings` 359 and
//      its 896 load, `GetExtraSetting` 6768–6774, `StoreExtraSetting`
//      6776–6792)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (`HasGroupChanged` 232–269, `AttachmentPoint` 445–458, `Name` 593–598,
//      `PrimCount` 620, `RootPart` 785–789, `LocalId` 2026–2031, `UUID`
//      2033–2037, `FromItemID` 2192 and `UpdateGroupPosition` 5857, the
//      attachment branch 5861–5863)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs (`IsChildAgent`
//      1001, `Name` 1200–1202, `GetAttachments` 5882–5886)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (`GetScenePresence(UUID)` 995, `GetScenePresence(string, string)`
//      1027–1037 and `ForEachRootScenePresence` 1449–1466)
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//     (`BasicInventoryAccessModule.Initialise` 76–91, the name comparison the
//      gate's input rests on)
//   Source/OpenSim.Framework.Console/ConsoleDisplayList.cs (`Indent` 58,
//     `ToString` 66, `AddToStringBuilder` 73–84, `GetFormatString` 86–102 and
//     `AddRow` 104–107, the table layout the report rows print through)
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs (`IsActive`
//     602, always true) and
//     Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (`IsActive`
//     478, set true at 556 and false at 588)
//   Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini (the
//     shipped `[Attachments]` section 1128–1137) and AppData/config-include/
//     Standalone.ini (the shipped `[Modules] InventoryAccessModule` key 22)
//   KanikaBreed/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The attach, detach and rez handlers the six client-event subscriptions name
// are P2.13c to P2.13e, the `UpdateKnownItem` asset update the marks feed is
// P2.13d, and the region-extra persistence and the phase 4 reader of
// `auto_grant_attach_perms` are later rows; none of those is ported here.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's attachments module state (Q571b, P2.13b): the resolved
//! `[Attachments]` section, the inventory-access gate's verdict, the debug
//! level the `debug attachments log` command sets, the four console commands'
//! fixed strings, and the `AttachmentPoint` name table the report prints.
//!
//! The module's own bodies — the report assembly, the command verdicts, the
//! script marking — run on the frame, which the Q795 split left in three
//! places: the `Request` dispatch is `fn answer` in `frame.rs` over the bodies
//! in `frame/scene_attachments.rs`, and the `Inbound` posts are
//! `frame/inbound.rs`'s, because they read the scene's presences and
//! objects. What lives here is the state and the constants the pin declares
//! beside them, plus the two lifecycle shells (`remove_region`, `close`) and
//! the six-subscription shells (`subscribe_to_client_events`,
//! `unsubscribe_from_client_events`) whose handlers are later rows.

use uuid::Uuid;

/// One stored attachment row, as `IAvatarService.ToAvatarAppearance` reads it
/// (`Source/OpenSim.Services.Interfaces/IAvatarService.cs` 397–413 at Pin10
/// `7dbaf74dd6`): the avatar service holds what an agent wears as
/// `_ap_<attach point>` keys whose value is a comma-separated list of item
/// ids, and the appearance it builds carries one record per id.
///
/// The region parses these off the `getavatar` reply
/// (`ferroan_region::avatar::stored_from_map`) and posts them to the frame
/// between the viewer's attach and the arrival that builds the presence, which
/// replays them into the model (Q571e). Every key whose suffix parses
/// contributes a clear row ahead of its appends: the pin's reader does
/// `SetAttachment(point, UUID.Zero, UUID.Zero)` per key (406) before the id
/// loop, and that removal takes the map key as given (645–646), so a later
/// key at the same raw point deletes the earlier key's appends — the "empty
/// and extended slots" fixture keeps `…0032` alone at point 5. A flat list
/// of append rows cannot express that, which is why [`Self::item`] is an
/// `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredAttachment {
    /// The point the row's key names, as `Int32.TryParse` reads the key
    /// suffix (402): the raw value, which the replay masks with the append bit
    /// the way the pin's `SetAttachment(point | 0x80, ...)` (411) does. A key
    /// whose suffix does not parse contributes no row, as the pin's failed
    /// `TryParse` skips the whole key.
    pub point: i32,
    /// The worn item, or `None` for the pin's per-key clear row (406): the
    /// replay writes that through `set_attachment`'s nil-item branch at the
    /// raw point (645–646), which removes the map key and lifts the appends
    /// an earlier key left under it. `Some` is an append row — the pin's
    /// inner `UUID.TryParse` (410) answered true for the id and
    /// `SetAttachment(point | 0x80, id, UUID.Zero)` (411) writes it; an id
    /// that does not parse contributes no row, as the pin's `TryParse` skips
    /// it and keeps the rest.
    ///
    /// The pin's record also carries an asset id, and the service writes
    /// `UUID.Zero` for it (411): the asset is not stored beside the item, so a
    /// row read back has none, and `frame/scene_detach.rs`'s `set_attachment`
    /// carries an existing nil-asset record on rather than refusing it. This
    /// type does not repeat a field that is the same nil value on every row.
    pub item: Option<Uuid>,
}

/// What the gates in front of `AttachmentsModule.RezAttachments` (399–544)
/// leave for the region to fetch (Q571e1).
///
/// The walk is the one part of the port that reads from outside the frame: 495's
/// `GetMultipleItems` is a service call and the frame thread does no I/O (D39),
/// so the region runs it and this is the answer the frame gives it first. The
/// gates stay in the frame's order — the caller's real-login test at
/// `ScenePresence.cs` 2532, then 401, then 410 — because each one reads state
/// only the frame holds.
///
/// Two of the pin's reads have no counterpart and are named rather than folded
/// into one of the arms below. 404–408's `sp.Appearance is null` cannot happen
/// here: the appearance is a field on the presence (`Avatar::appearance_attachments`)
/// that exists from the presence's birth, so there is no uninitialised one to
/// warn about. 421–449's `IAttachmentsService` block is the pin's own empty
/// `if` over an avination service that was never donated, so `itemData` is
/// empty on every path and the `XmlDocument d` at 524 is always null; the walk
/// therefore always takes the item form at 1303 and never loads a saved state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttachmentWalk {
    /// `ScenePresence.cs` 2532's negation: neither an NPC nor [`is_real_login`],
    /// so the arrival that raised the walk was a teleport or a crossing and the
    /// pin runs 2547's script-resume arm instead. Ferroan holds no script event
    /// trigger for the frame thread to call, so that arm has no counterpart
    /// either and the walk answers this for it.
    NotRealLogin,
    /// 401–402: `if (!Enabled) return;`.
    Disabled,
    /// 410–416: the viewer has already rezzed attachments, which the debug line
    /// names as the reason. The pin returns without touching the appearance.
    AlreadyRezzed,
    /// 453–487's NPC branch: rezzes from assets for a presence with no
    /// inventory, and cited and not ported here
    /// ([`crate::npc::NpcAttachments`] names the same gap). An NPC presence
    /// holds no viewer circuit in Ferroan, so 2532's NPC arm never raises a
    /// walk and the region has nothing to do with this one.
    Npc,
    /// 451's `sp.Appearance.GetAttachments()` flattened into 491–493's item id
    /// list, in the appearance's own order, for the region to fetch in one call.
    /// An empty set is a walk the fetch answers with nothing, as 495's
    /// `GetMultipleItems` over a zero-length array does.
    Walk { items: Vec<StoredAttachment> },
}

/// `Constants.TeleportFlags.ViaLogin` (`Constants.cs` 128): the bit a plain
/// login sets.
const VIA_LOGIN: u32 = 1 << 7;
/// `Constants.TeleportFlags.ViaHGLogin` (`Constants.cs` 152): the bit a
/// Hypergrid arrival sets. `ferroan_region::hg_groups::VIA_HG_LOGIN` names the
/// same bit for that gate; the two are not one const because the scene crate
/// sits below the region crate and the bit is read here first.
const VIA_HG_LOGIN: u32 = 1 << 30;

/// `ScenePresence.IsRealLogin` (`ScenePresence.cs` 1694–1697):
/// `(teleportFlags & (ViaLogin | ViaHGLogin)) == ViaLogin`. A login that also
/// carries the Hypergrid bit is not a real login, and neither is a teleport, a
/// lure or a crossing; `CompleteMovement`'s attachment arm (2532) reads it to
/// decide whether the arrival raises [`AttachmentWalk`].
pub fn is_real_login(teleport_flags: u32) -> bool {
    (teleport_flags & (VIA_LOGIN | VIA_HG_LOGIN)) == VIA_LOGIN
}

/// `AttachmentsModule.RegionLoaded`'s gate warning (119), verbatim: the typo
/// "unvailable" is the pin's and is reproduced, not corrected. The gate
/// (111–121) clears `Enabled`, unregisters the module interface and
/// unsubscribes the three events when the scene holds no
/// `IInventoryAccessModule`; Ferroan resolves that interface's presence from
/// the shipped `[Modules] InventoryAccessModule` key — `BasicInventoryAccessModule`
/// registers it only when the key names it exactly (InventoryAccessModule.cs
/// 81–84) — and the region logs this text when the gate closes
/// (`docs/found/Q571b.md` records the divergence).
pub const GATE_WARNING: &str =
    "[ATTACHMENTS MODULE]: InventoryService unvailable!. Module disabled";

/// The `set auto_grant_attach_perms` usage the region console registration
/// (124) carries. The remote console has no separate usage line; the words and
/// the value are what the handler validates.
pub const HELP_SET_AUTO_GRANT_ATTACH_PERMS: &str = concat!(
    "<Level Name=\"set\"><Level Name=\"auto_grant_attach_perms\"><Command>",
    "<Module>AttachModule</Module><Shared>False</Shared>",
    "<HelpText>set auto_grant_attach_perms true|false</HelpText>",
    "<LongHelp>Allow objects owned by the region owner or estate managers to obtain attach permissions without asking the user</LongHelp>",
    "<Description></Description>",
    "</Command></Level></Level>"
);

/// The `debug attachments log` registration (126–134): the two help strings
/// and the descriptive help verbatim, the pin's newlines inside the
/// descriptive help and its `<` `>` XML-escaped as the console tree carries
/// them.
pub const HELP_DEBUG_ATTACHMENTS_LOG: &str = concat!(
    "<Level Name=\"debug\"><Level Name=\"attachments\"><Level Name=\"log\"><Command>",
    "<Module>Debug</Module><Shared>False</Shared>",
    "<HelpText>debug attachments log [0|1]</HelpText>",
    "<LongHelp>Turn on attachments debug logging</LongHelp>",
    "<Description>  &lt;= 0 - turns off debug logging\n  &gt;= 1 - turns on attachment message debug logging</Description>",
    "</Command></Level></Level></Level>"
);

/// The `debug attachments status` registration (136–142). The pin's overload
/// passes no descriptive help (SceneBase.cs 553), so the element is empty.
pub const HELP_DEBUG_ATTACHMENTS_STATUS: &str = concat!(
    "<Level Name=\"debug\"><Level Name=\"attachments\"><Level Name=\"status\"><Command>",
    "<Module>Debug</Module><Shared>False</Shared>",
    "<HelpText>debug attachments status</HelpText>",
    "<LongHelp>Show current attachments debug status</LongHelp>",
    "<Description></Description>",
    "</Command></Level></Level></Level>"
);

/// The `attachments show` registration (145–150), the one the pin puts on
/// `MainConsole` itself with `shared` true.
pub const HELP_SHOW_ATTACHMENTS: &str = concat!(
    "<Level Name=\"attachments\"><Level Name=\"show\"><Command>",
    "<Module>Users</Module><Shared>True</Shared>",
    "<HelpText>attachments show [&lt;first-name&gt; &lt;last-name&gt;]</HelpText>",
    "<LongHelp>Show attachment information for avatars in this simulator.</LongHelp>",
    "<Description>If no name is supplied then information for all avatars is shown.</Description>",
    "</Command></Level></Level>"
);

/// `HandleDebugAttachmentsLog`'s refusal (164), verbatim.
pub const LOG_USAGE: &str = "Usage: debug attachments log [0|1]";

/// `HandleShowAttachmentsCommand`'s refusal (183), verbatim.
pub const SHOW_USAGE: &str = "Usage: attachments show [<first-name> <last-name>]";

/// `HandleSetAutoGrantAttachPerms`'s refusal (268, 275), verbatim: the one
/// text every invalid invocation answers, the length check and the value check
/// alike.
pub const PARAMETER_ERROR: &str = "Command parameter error";

/// `HandleSetAutoGrantAttachPerms`'s stored key (279), verbatim. The one
/// reader at the pin is `LSL_Api.cs` 4780, a phase 4 row.
pub const AUTO_GRANT_KEY: &str = "auto_grant_attach_perms";

/// The resolved `[Attachments]` section: the two reads `Initialise`
/// (64–76) makes, and what the region installs on the frame before logins
/// (Q571b).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentsModuleConfig {
    /// `config.GetBoolean("Enabled", true)` (69) when the section exists and
    /// `true` from the else branch (74) when it does not. A value that is
    /// neither `true` nor `false` stops startup, as Nini's `GetBoolean`
    /// throwing `ArgumentException` out of `Initialise` does — the region
    /// refuses it, and the pin's loader lets the throw abort scene
    /// construction (the controller has no catch around `Initialise`,
    /// RegionModulesControllerPlugin.cs 400–403).
    pub enabled: bool,
    /// `config.GetBoolean("WearReplacesAll", true)` (70), and the field
    /// initial true (54) when the section is absent. Read whenever the section
    /// exists, disabled module included — the two reads sit together with no
    /// `Enabled` gate between them (69–70). The wear-replace behaviour itself
    /// is P2.13c/d; the value waits here.
    pub wear_replaces_all: bool,
}

impl Default for AttachmentsModuleConfig {
    /// The shipped region: `RegionServerDefaults.ini` carries `[Attachments]`
    /// with `Enabled = true` uncommented and `WearReplacesAll` commented
    /// (1128–1137), so both reads answer their Nini default true. A missing
    /// section reads the same two values — the else branch (74) sets `Enabled`
    /// true and the wear option keeps its field initial (54) — though the
    /// resolver tells the two apart, as the pin's `Initialise` does.
    fn default() -> Self {
        Self {
            enabled: true,
            wear_replaces_all: true,
        }
    }
}

/// The region's attachments module state, installed from the resolved
/// `[Attachments]` section and the gate's input before logins (Q571b), as the
/// pin's module loader runs `Initialise` before the first client. The default
/// is the region with no module at all: `Initialise` has not run, so nothing
/// is enabled or registered and the script rows' null-module cases hold.
#[derive(Clone, Debug)]
pub struct AttachmentsModule {
    /// `Enabled` (58, the property's private setter): the `[Attachments]`
    /// verdict `Initialise` sets (69, 74), and the gate (114) clears when the
    /// scene holds no inventory-access module. After installation it is the
    /// gate's answer — `AddRegion` registers on `Enabled` (80–89) and the gate
    /// clears both halves (114–118), so the two never diverge after it.
    enabled: bool,
    /// The registration half of the lifecycle: `AddRegion` (82–91) registers
    /// `IAttachmentsModule` and subscribes `OnNewClient`, `OnStartScript` and
    /// `OnStopScript` only while `Enabled`, and the gate (115–118) and
    /// `RemoveRegion` (99–104) undo both. Ferroan holds no module-interface
    /// registry for callers to answer from, so this flag is the registration:
    /// the script rows' null-module cases, the frame's marking handlers and
    /// the region's console registrations read it.
    registered: bool,
    /// `m_wearReplacesAllOption` (54): the section's `WearReplacesAll` verdict.
    /// The wear-replace behaviour is P2.13c/d.
    wear_replaces_all: bool,
    /// `DebugLevel` (49): the level `debug attachments log` sets (168) and
    /// `debug attachments status` reads (176). Every `DebugLevel > 0` log site
    /// at the pin sits in a method P2.13c to P2.13f ports; the level waits
    /// here for them, and nothing in this row gates a log on it.
    debug_level: i32,
}

impl Default for AttachmentsModule {
    /// The region with no module: `Enabled` — the C# property, false before
    /// `Initialise` runs — is false, nothing is registered, the wear option
    /// keeps its field initial true (54) and the debug level its zero (49).
    fn default() -> Self {
        Self {
            enabled: false,
            registered: false,
            wear_replaces_all: true,
            debug_level: 0,
        }
    }
}

impl AttachmentsModule {
    /// The state after `AddRegion` and `RegionLoaded`'s gate (78–151): the
    /// module is enabled and registered exactly while the `[Attachments]`
    /// verdict and the gate's input agree. `active` is that agreement —
    /// `config.enabled && inventory_access` — which the frame's install
    /// handler computes; the gate's warning is the region's to log
    /// (`GATE_WARNING`).
    pub(crate) fn installed(config: &AttachmentsModuleConfig, active: bool) -> Self {
        Self {
            enabled: active,
            registered: active,
            wear_replaces_all: config.wear_replaces_all,
            debug_level: 0,
        }
    }

    /// `Enabled` (59). `UpdateAttachmentPosition` (980) gates on it, as do
    /// `RemoveRegion` (96) and `Close` (154).
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The registration: the interface and the three event subscriptions
    /// `AddRegion` (82–91) makes while `Enabled`, and the gate (115–118) and
    /// `RemoveRegion` (99–104) undo. The frame's marking handlers gate on it,
    /// as the subscriptions do at the pin — `OnScriptStarted` and
    /// `OnScriptStopped` carry no `Enabled` check of their own (290–310).
    pub fn registered(&self) -> bool {
        self.registered
    }

    /// `m_wearReplacesAllOption` (55, 70). P2.13c/d reads it.
    pub fn wear_replaces_all(&self) -> bool {
        self.wear_replaces_all
    }

    /// `DebugLevel` (49), read by `HandleDebugAttachmentsStatus` (176).
    pub fn debug_level(&self) -> i32 {
        self.debug_level
    }

    /// `DebugLevel = debugLevel` (168), the assignment
    /// `HandleDebugAttachmentsLog` makes once `int.TryParse` (162) admits the
    /// word. Any value the parse admits lands, negative included — the help
    /// text (132–133) documents `<= 0` as off and `>= 1` as on, and no
    /// clamping sits between the parse and the field.
    pub(crate) fn set_debug_level(&mut self, level: i32) {
        self.debug_level = level;
    }

    /// `RemoveRegion` (95–104): the registration and the three event
    /// subscriptions undo. Ferroan carries the subscription state in
    /// `registered` — the events themselves have no frame surface yet — and
    /// `Enabled` stays as it was, as at the pin, where the method never
    /// touches the property. The console commands stay registered too: the
    /// pin's `RemoveRegion` reaches neither console. No caller exists at this
    /// part — the region's frame outlives every module and nothing unloads
    /// one — so the row's tests call it and the production build carries the
    /// ported shape.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn remove_region(&mut self) {
        if !self.enabled {
            return;
        }
        self.registered = false;
    }

    /// `Close` (153–158): `RemoveRegion` while enabled, which is all
    /// `RemoveRegion` is here. No caller exists at this part, for the reason
    /// `remove_region` names.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn close(&mut self) {
        if !self.enabled {
            return;
        }
        self.remove_region();
    }

    /// `SubscribeToClientEvents` (995–1003): the six client-event
    /// subscriptions the attach rows add their handlers to —
    /// `OnRezSingleAttachmentFromInv`, `OnRezMultipleAttachmentsFromInv`,
    /// `OnObjectAttach`, `OnObjectDetach`, `OnDetachAttachmentIntoInv` and
    /// `OnObjectDrop`, P2.13c to P2.13e. Ferroan holds no client-event
    /// surface for the six at this part, so the shell subscribes nothing and
    /// records the names; `AddRegion`'s `OnNewClient` subscription (87) and
    /// the gate's unsubscribe (116) are this method's own subscribers, and
    /// they wait on the handlers with it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn subscribe_to_client_events(&self) {}

    /// `UnsubscribeFromClientEvents` (1008–1016): the mirror of the six, for
    /// the same later rows. The pin's comment above both methods (992–994,
    /// 1005–1007) notes they are public but off the `IAttachmentsModule`
    /// interface, for `RegionCombiner` to deliver client events through;
    /// Ferroan has no region combiner at this part.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn unsubscribe_from_client_events(&self) {}
}

/// `Constants.MaxAgentAttachments`
/// (`Source/OpenSim.Framework/Constants.cs` 33 at Pin10 `7dbaf74dd6`): the
/// count `AttachObjectInternal` 703 tests, and the bound
/// [`REGION_ATTACHMENTS`] reports (`crates/ferroan-diag/src/catalog.rs`). A
/// presence holds at most this many attachments and the attach that takes it
/// from one fewer is admitted, because 703 refuses when what would remain
/// already reaches the count (Q571c).
pub(crate) const MAX_AGENT_ATTACHMENTS: usize = 38;

/// The decoded `attach_objects` count one crossing payload may carry
/// (`region.cross-attachments`, Q571i). Four times [`MAX_AGENT_ATTACHMENTS`],
/// which is the pin's own `Constants.MaxAgentAttachments`
/// (`Source/OpenSim.Framework/Constants.cs` 33 at Pin10 `7dbaf74dd6`) and the
/// most the pin's sender can produce, because `CopyAttachments` 320 reads
/// `sp.GetAttachments()` and `AttachObjectInternal` 703 holds the list at 38.
/// The headroom over 38 is for a foreign grid whose own cap differs and for a
/// list that changed between the send and the receive.
///
/// The bound is on the count the receiver decodes, not on the count a presence
/// holds: [`REGION_ATTACHMENTS`] decides what stays attached, and nothing at
/// the pin decides what one payload costs. `AgentData.Unpack`
/// (`Source/OpenSim.Framework/ChildAgentDataUpdate.cs` 893) reads the array and
/// 897 to 907 decode one whole group per element — `scene.DeserializeObject`
/// at 901, the extra at 902, the state at 905 — with no cap, and the owner
/// filter at `AttachmentsModule.cs` 371 runs after all of them, so a peer's
/// payload sets both the decode count and the temporary-object count. The
/// check therefore reads the array's own length before the first element is
/// decoded, which stops the decodes and the add loop together.
///
/// 152 entries are accepted and the 153rd is refused, the shape
/// [`MAX_AGENT_ATTACHMENTS`] uses where 38 are held and the 39th is refused.
/// The pin has no opinion on the operator, because nothing on that path is
/// capped at the pin; the row decides it, and `docs/limits/region.cross-attachments.md`
/// records the decision and its reachability.
pub const MAX_CROSS_ATTACHMENTS: usize = 152;

/// `AttachmentPoint.LastValid`, the bound 671 tests. The enum lives in the
/// OpenMetaverse build Tranquillity ships and not in the pin's source tree, so
/// the value is read off the pin's own bytes through
/// `tools/attachments-oracle`: `LastValid` is a second member at 55, beside
/// `HindRightFoot`, and the report fixture records 55 twice for exactly that
/// reason (`fixtures/attachments/report.txt`, the two `enum 55` rows). A point
/// above it is refused, which is what makes 671 reachable at all: the mask at
/// 632 leaves 0 to 127, and the stored point 653 falls back to can reach 255.
pub(crate) const LAST_VALID_POINT: u8 = 55;

/// `AttachmentPoint.Default` (0), the point the packet's zero means "wear
/// wherever the object says" (649–654).
pub(crate) const DEFAULT_POINT: u8 = 0;

/// `AttachmentPoint.LeftHand` (5), the fallback 667 sticks a pointless object
/// on with a zero offset.
pub(crate) const LEFT_HAND_POINT: u8 = 5;

/// The append bit the viewer's `AttachmentPt` carries and 1485–1486 splits
/// off, and the mask 632 and 1486 both apply.
pub(crate) const APPEND_BIT: u8 = 0x80;

/// The mask 632 and 1486 both apply, and the point 1486 masks is masked
/// again inside `attach_object_internal` through `resolve_point`.
///
/// Public for the arrival walk (Q571e1) in `crates/ferroan-region`: an
/// appearance row's `attachPoint` is an `int` at the pin and reaches
/// [`crate::inventory_rez::AttachmentRez`]'s `u8` field, so the walk masks here
/// and the narrowing that follows is lossless. `APPEND_BIT` stays crate-private
/// because the walk's own call at 534 hardcodes `append` true.
pub const POINT_MASK: u8 = 0x7f;

/// `AttachmentPoint.HUDCenter2` (31) and `HUDBottomRight` (38), the inclusive
/// range `SceneObjectGroup.HasPrivateAttachmentPoint` (467–473) tests, and
/// what makes 1156's kill reach every other client.
const HUD_FIRST_POINT: u8 = 31;
const HUD_LAST_POINT: u8 = 38;

/// Whether `point` is a private HUD point
/// (`SceneObjectGroup.HasPrivateAttachmentPoint`, 467–473): the inclusive
/// `HUDCenter2` to `HUDBottomRight` range. A group worn at one of them is
/// perceivable by its wearer alone, and `AttachToAgent` 1156–1169 kills it for
/// every other client (Q571c).
pub(crate) fn is_private_attachment_point(point: u8) -> bool {
    (HUD_FIRST_POINT..=HUD_LAST_POINT).contains(&point)
}

/// The point `AttachObjectInternal` resolved and the offset it pairs with it:
/// the two values 710–711 write and 728 hands to `AttachToAgent`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ResolvedPoint {
    /// The resolved attachment point, already past 671's `LastValid` test.
    pub point: u8,
    /// The offset the chain settled on: the group's absolute position, the
    /// zero of a different point, or the stored `AttachedPos`.
    pub pos: [f32; 3],
}

/// `AttachObjectInternal`'s point-resolution chain (632–675), in the pin's
/// order and with the pin's five steps (Q571c). `asked` is the packet's
/// `AttachmentPt` before the mask; `stored` is `group.AttachmentPoint`, the
/// root's one-byte `Shape.State`; `last` is `RootPart.Shape.LastAttachPoint`;
/// `attached` is `RootPart.AttachedPos` and `absolute` is
/// `group.AbsolutePosition`, the two positions the chain reads (628, 646,
/// 660).
///
/// `Err` is 671's refusal, carrying the point the four steps above left above
/// `LastValid` — the value the pin logs at 673 and not the one the packet
/// asked for, which is the stored point 653 fell back to when that is what
/// broke the bound. The log is the module's own line and not a wire or a log
/// contract, so the caller writes it and this function stays pure. The mask at
/// 632 is the caller's too at 1486, and applying it here as well is what the
/// pin does: 1486 masks before the call and 632 masks again inside it, so a
/// point the split leaves above 127 never reaches the chain.
pub(crate) fn resolve_point(
    asked: u8,
    stored: u8,
    last: u8,
    attached: [f32; 3],
    absolute: [f32; 3],
) -> Result<ResolvedPoint, u8> {
    // 632: `attachmentPt &= 0x7f`.
    let mut point = asked & POINT_MASK;
    // 628: `Vector3 attachPos = group.AbsolutePosition`.
    let mut pos = absolute;
    // 637–640: a different point zeroes the offset, so the object appears on
    // the point and not at an unknown location.
    if point != DEFAULT_POINT && point != stored {
        pos = [0.0; 3];
    }
    // 644–647: the same point as the stored last one restores the saved
    // position.
    if point != DEFAULT_POINT && point == last {
        pos = attached;
    }
    // 650–654: point 0 means the client chose to wear, and falls back to the
    // stored point.
    if point == DEFAULT_POINT {
        point = stored;
    }
    // 657–661: then to wherever it was last attached, with that position.
    if point == DEFAULT_POINT {
        point = last;
        pos = attached;
    }
    // 664–669: then to the left hand with a zero offset.
    if point == DEFAULT_POINT {
        point = LEFT_HAND_POINT;
        pos = [0.0; 3];
    }
    // 671–675: `LastValid` refuses what the four steps above left above it.
    if point > LAST_VALID_POINT {
        return Err(point);
    }
    Ok(ResolvedPoint { point, pos })
}

/// The `AttachmentPoint` names the report's `Attach Point` row prints
/// (`GetAttachmentsReport` 245 stringifies the group's point through the
/// enum's `ToString`). The enum lives in the OpenMetaverse build Tranquillity
/// ships (UtopiaSkye.OpenMetaverse 1.2.9, assembly version 1.2.0.0), not in
/// the pin's source tree, so the table is recorded from the pin's own bytes
/// through `tools/attachments-oracle`: every defined value and its `ToString`
/// answer, including the two values the enum defines twice — 40 and 55 each
/// carry two members, and `ToString` resolves both to the one recorded name.
///
/// The enum's underlying type is `byte`, which the oracle's overflow rows
/// prove: `(AttachmentPoint)256` answers `Default` and `(AttachmentPoint)300`
/// answers `TailTip` (44), while 200 answers `200` — the conversion truncates
/// modulo 256 unsigned. Ferroan's point is a `u8` end to end (the group-side
/// registry and the presence-side list both carry one byte, Q571a), so the
/// truncation the pin's cast performs is the storage's own, and a value above
/// the enum's range answers its number, as the fixture records (100, 200 and
/// 255 each answer themselves).
pub(crate) fn attachment_point_name(point: u8) -> String {
    /// The defined values in enum order, `0` through `55`. The two duplicated
    /// values appear once: `40` resolves to `Center` and `55` to
    /// `HindRightFoot`, the names the oracle recorded for both members of
    /// each pair. The pin's typos — `LefHandRing1` (41) and `HIndLeftFoot`
    /// (54) — are the enum's own and are reproduced, not corrected.
    const NAMES: [&str; 56] = [
        "Default",
        "Chest",
        "Skull",
        "LeftShoulder",
        "RightShoulder",
        "LeftHand",
        "RightHand",
        "LeftFoot",
        "RightFoot",
        "Spine",
        "Pelvis",
        "Mouth",
        "Chin",
        "LeftEar",
        "RightEar",
        "LeftEyeball",
        "RightEyeball",
        "Nose",
        "RightUpperArm",
        "RightForearm",
        "LeftUpperArm",
        "LeftForearm",
        "RightHip",
        "RightUpperLeg",
        "RightLowerLeg",
        "LeftHip",
        "LeftUpperLeg",
        "LeftLowerLeg",
        "Stomach",
        "LeftPec",
        "RightPec",
        "HUDCenter2",
        "HUDTopRight",
        "HUDTop",
        "HUDTopLeft",
        "HUDCenter",
        "HUDBottomLeft",
        "HUDBottom",
        "HUDBottomRight",
        "Neck",
        "Center",
        "LefHandRing1",
        "RightHandRing1",
        "TailBase",
        "TailTip",
        "LeftWing",
        "RightWing",
        "FaceJaw",
        "FaceLeftEar",
        "FaceRightEar",
        "FaceLeftEye",
        "FaceRightEye",
        "FaceTongue",
        "Groin",
        "HIndLeftFoot",
        "HindRightFoot",
    ];
    match NAMES.get(usize::from(point)) {
        Some(&name) => name.to_owned(),
        None => point.to_string(),
    }
}

/// `ConsoleDisplayList`'s layout (ConsoleDisplayList.cs 66–102): the indent
/// spaces, then each row's key left-padded to the longest key's length, the
/// ` : ` divider (43) and the value, one newline per row. An empty row set
/// answers the empty string, as the pin's `AddToStringBuilder` (73–81)
/// appends nothing for no rows, and its `longestKey` of −1 (90–94) never
/// formats. The keys the report rows carry are fixed ASCII literals, so the
/// pin's UTF-16 `Key.Length` (93) and a char count agree.
pub(crate) fn display_table(rows: &[(&str, String)], indent: usize) -> String {
    let mut table = String::new();
    if rows.is_empty() {
        return table;
    }
    let longest = rows
        .iter()
        .map(|(key, _)| key.chars().count())
        .max()
        .unwrap_or(0);
    let pad = " ".repeat(indent);
    for (key, value) in rows {
        table.push_str(&pad);
        table.push_str(key);
        for _ in key.chars().count()..longest {
            table.push(' ');
        }
        table.push_str(" : ");
        table.push_str(value);
        table.push('\n');
    }
    table
}

/// The pinned `Vector3.ToString` shape the `Position` row prints: `<x, y, z>`
/// with each component's shortest round-trip text. The fixture's host ran the
/// invariant culture; Ferroan's `f32` display is culture-free and agrees with
/// it there, where a comma-decimal host would diverge from the pin's
/// culture-bound format (docs/found/Q571b.md). The agreement holds inside a
/// band and not outside it: the pin switches to scientific below an exponent
/// of -4 and at or above 9, so `1e-5` is its `1E-05` against Rust's `0.00001`
/// and `1e9` its `1E+09` against `1000000000`, while `1e7` is `10000000` on
/// both sides. The port is a registered deferral and not an oversight in this
/// row: `docs/decisions/D-Q367-the-float-label-edge-crosses-the-bound.md`
/// records every edge measured at runtime 10.0.15 and waits on the shortest
/// round-trip tie-breaks as their own battery, and `dotnet_float_text` in
/// `dialog.rs` answers the same way for the label walk. All four values the
/// fixture's Position rows carry are inside the band.
pub(crate) fn format_vector3(pos: &[f32; 3]) -> String {
    format!("<{}, {}, {}>", pos[0], pos[1], pos[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `enum` and `enum-overflow` line the oracle recorded: the table
    /// answers the pin's `ToString` for each defined value, and for the
    /// out-of-range values the pin's cast truncates modulo 256 — the `as u8`
    /// on the recorded number is the conversion, and the name answers what
    /// `(AttachmentPoint)value` stringifies to at the pin.
    #[test]
    fn the_point_table_answers_every_recorded_value() {
        use std::collections::BTreeSet;

        let table = include_str!("../../../fixtures/attachments/report.txt");
        let mut defined: BTreeSet<u8> = BTreeSet::new();
        let mut overflow: BTreeSet<u32> = BTreeSet::new();
        let mut rows = 0;
        for line in table.lines() {
            if let Some(rest) = line.strip_prefix("enum ") {
                let (value, name) = rest.split_once(' ').expect("enum line");
                let value: u8 = value.parse().expect("enum value");
                assert_eq!(attachment_point_name(value), name, "enum {value}");
                defined.insert(value);
                rows += 1;
            } else if let Some(rest) = line.strip_prefix("enum-overflow ") {
                let (value, name) = rest.split_once(' ').expect("overflow line");
                let value: u32 = value.parse().expect("overflow value");
                assert_eq!(attachment_point_name(value as u8), name, "overflow {value}");
                overflow.insert(value);
                rows += 1;
            }
        }
        // Fifty-eight defined rows (the two duplicated values each record
        // twice) and five overflow rows: a fixture that lost a row fails here
        // rather than leaving a value unchecked.
        assert_eq!(rows, 63, "the fixture lost an enum row");
        assert_eq!(
            defined,
            (0u8..=55).collect::<BTreeSet<u8>>(),
            "every defined value is recorded"
        );
        assert_eq!(
            overflow,
            [100u32, 200, 255, 256, 300].into_iter().collect(),
            "the recorded overflow values"
        );
        // The constants this crate reads off the enum are bound to that recorded
        // table here, where they are declared, and not only repeated as literals
        // beside the behavior they drive: the loop above ties each recorded
        // number to the pin's name, so these five tie each name to the constant.
        // `AttachmentPoint` lives in the OpenMetaverse build and not in the pin's
        // source tree, which is why the table is the witness for all five.
        assert_eq!(
            attachment_point_name(HUD_FIRST_POINT),
            "HUDCenter2",
            "SceneObjectGroup.cs's HasPrivateAttachmentPoint 467–473 opens at the pin's HUDCenter2"
        );
        assert_eq!(
            attachment_point_name(HUD_LAST_POINT),
            "HUDBottomRight",
            "and closes at the pin's HUDBottomRight"
        );
        assert_eq!(
            LAST_VALID_POINT,
            *defined
                .iter()
                .max()
                .expect("the table records a defined value"),
            "671's bound is the pin's highest defined member, and 55 is that \
             member rather than a number typed here"
        );
        // 667's fallback and 649–654's "wear wherever the object says" are
        // named off the same recorded table, for the reason the first pass
        // raised: `frame/tests/attach.rs` reads the fallback's expected point
        // from `LEFT_HAND_POINT` and not from a literal, so an assertion tied
        // only there would pass on a wrong constant. Tying both here is what
        // makes that assertion a witness, and it covers `DEFAULT_POINT`'s other
        // readers too — 632's and 649's steps and the appearance write's
        // unreachable arm — which no literal at a call site can reach.
        assert_eq!(
            attachment_point_name(DEFAULT_POINT),
            "Default",
            "649–654's asked-zero is the pin's AttachmentPoint.Default"
        );
        assert_eq!(
            attachment_point_name(LEFT_HAND_POINT),
            "LeftHand",
            "667's fallback is the pin's AttachmentPoint.LeftHand"
        );
    }

    /// The gate warning is the pin's verbatim (the fixture records it from
    /// `RegionLoaded` 119), and each registration's recorded words, shared
    /// flag and all three help strings — short, long and descriptive — equal
    /// the elements the help constant the region registers that command with
    /// carries, XML-escaped as the console tree carries them.
    #[test]
    fn the_warning_and_the_registrations_are_the_pins_verbatim() {
        let table = include_str!("../../../fixtures/attachments/config.txt");
        let warning = table
            .lines()
            .find_map(|line| line.strip_prefix("gate-warning "))
            .expect("the fixture lost the gate warning");
        assert_eq!(GATE_WARNING, warning);

        let commands = include_str!("../../../fixtures/attachments/commands.txt");
        let registrations: Vec<&str> = commands
            .lines()
            .filter(|line| line.starts_with("register "))
            .collect();
        assert_eq!(registrations.len(), 4, "the fixture lost a registration");
        for line in registrations {
            let label = line["register ".len()..]
                .split_once(' ')
                .map_or(line, |(label, _)| label);
            let words = field(line, " words=", " shorthelp=");
            let shared = field(line, " shared=", " words=");
            let help = match words.as_str() {
                "set auto_grant_attach_perms" => HELP_SET_AUTO_GRANT_ATTACH_PERMS,
                "debug attachments log" => HELP_DEBUG_ATTACHMENTS_LOG,
                "debug attachments status" => HELP_DEBUG_ATTACHMENTS_STATUS,
                "attachments show" => HELP_SHOW_ATTACHMENTS,
                other => panic!("the fixture registered an unported {other}"),
            };
            assert!(
                help.contains(&format!("<Module>{label}</Module>")),
                "{words}: the console module label"
            );
            assert!(
                help.contains(&format!(
                    "<Shared>{}</Shared>",
                    if shared.eq_ignore_ascii_case("true") {
                        "True"
                    } else {
                        "False"
                    }
                )),
                "{words}: the shared flag"
            );
            for (key, tag, next) in [
                ("shorthelp=", "HelpText", " longhelp="),
                ("longhelp=", "LongHelp", " descriptivehelp="),
                ("descriptivehelp=", "Description", ""),
            ] {
                let value = unescape_xml(&field(line, &format!(" {key}"), next));
                assert_eq!(
                    element(help, tag),
                    value,
                    "{words}: the {key} text is not the pin's"
                );
            }
        }
    }

    /// One `key=value` field of a registration line: the text between `key`
    /// and the following field's marker, or to the line end for the last.
    fn field(line: &str, key: &str, next: &str) -> String {
        let rest = line.split_once(key).expect("registration field").1;
        if next.is_empty() {
            rest.to_owned()
        } else {
            rest.split_once(next)
                .map_or(rest, |(value, _)| value)
                .to_owned()
        }
    }

    /// The text one XML element carries: between its open and close tags,
    /// each of which every help constant holds exactly once.
    fn element(help: &str, tag: &str) -> String {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        let rest = help
            .split_once(&open)
            .unwrap_or_else(|| panic!("the help lost {open}"))
            .1;
        rest.split_once(&close)
            .unwrap_or_else(|| panic!("the help lost {close}"))
            .0
            .to_owned()
    }

    /// The fixture's escapes reversed — `\n`, `\r`, `\t` and `\\` — and the
    /// text XML-escaped the way the console tree carries it: `&` first, then
    /// `<` and `>`.
    fn unescape_xml(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        }
        out.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
}
