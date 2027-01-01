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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   Source/OpenSim.Region.CoreModules/Avatar/AvatarFactory/AvatarFactoryModule.cs
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//   plus 3 more, each cited with its lines in the comments below.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The attachments module's doors and its console half (Q571b, P2.13b): the
//! region's install and read-back, the four console commands, the two script
//! marks' posts, and the `Scene` state and report assembly they reach.
//!
//! This file exists while `frame.rs` is being split (Q795): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line, per
//! the busy-file rule, the way `scene_parcel_join.rs` (Q650) and
//! `scene_prim_media.rs` (Q490) do. The port of
//! `Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! at Pin10 `7dbaf74dd6` is `crate::attachments` for the module's own state
//! and fixed strings; what lives here is the frame's half of it — the
//! `Initialise`/`AddRegion`/`RemoveRegion`/`RegionLoaded` install and its gate,
//! `HandleDebugAttachmentsLog` (160–171), `HandleDebugAttachmentsStatus`
//! (173–177), `HandleShowAttachmentsCommand` (179–221),
//! `GetAttachmentsReport` (223–251), `HandleSetAutoGrantAttachPerms`
//! (261–282), `OnScriptStarted` (290–295), `OnScriptStopped` (297–309) and
//! `UpdateAttachmentPosition` (979–986). The six client-event subscriptions
//! and their handlers are P2.13c to P2.13e's. The row's findings are in
//! [docs/found/Q571b.md](../../../../docs/found/Q571b.md).
//!
//! A method this module's neighbours reach — the frame's `fn answer`, the
//! inbound apply in [`super::inbound`] and the tests beside this file — is
//! `pub(super)`, which is the visibility a private member of `crate::frame`
//! had before the split; one only this file and its descendants reach stays
//! private.

use super::*;

use super::attachment_changes::AttachmentChange;
use super::scene_state::AttachCopyWait;

impl TerrainFrame {
    /// Install the region's attachments module from the resolved
    /// `[Attachments]` section and the gate's input (Q571b). The region calls
    /// this once at startup, before logins, as the pin's `Initialise` runs
    /// before the first client and `RegionLoaded`'s gate (111–121) before the
    /// region advertises. The answer is the module's active state — `Enabled`
    /// after the gate — which the region reads back through
    /// [`Self::attachments_active`] for the console registrations and the
    /// gate's warning.
    pub fn set_attachments_config(
        &self,
        config: crate::attachments::AttachmentsModuleConfig,
        inventory_access: bool,
    ) -> Result<Pending<bool>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::AttachmentsConfig {
            config,
            inventory_access,
            reply,
        })?;
        Ok(answer)
    }

    /// The installed module's active state (Q571b), read back after
    /// [`Self::set_attachments_config`]: `RegionLoaded` registers the four
    /// console commands (123–150) only past the gate, and the region's
    /// registrations read this answer.
    pub fn attachments_active(&self) -> Result<Pending<bool>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::AttachmentsActive { reply })?;
        Ok(answer)
    }

    /// `debug attachments log` (Q571b): the words after the three the console
    /// consumed. The answer is the command's console output.
    pub fn debug_attachments_log(
        &self,
        args: Vec<String>,
    ) -> Result<Pending<String>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::DebugAttachmentsLog { args, reply })?;
        Ok(answer)
    }

    /// `debug attachments status` (Q571b): the answer is the command's
    /// console output — the pin's two lines joined with a newline.
    pub fn debug_attachments_status(&self) -> Result<Pending<String>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::DebugAttachmentsStatus { reply })?;
        Ok(answer)
    }

    /// `set auto_grant_attach_perms` (Q571b): the words after the two the
    /// console consumed. The answer is the command's console output.
    pub fn set_auto_grant_attach_perms(
        &self,
        args: Vec<String>,
    ) -> Result<Pending<String>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::SetAutoGrantAttachPerms { args, reply })?;
        Ok(answer)
    }

    /// `attachments show` (Q571b): the words after the two the console
    /// consumed — none for the all-avatars walk, a first and last name for
    /// the named report. The answer is the command's console output.
    pub fn show_attachments(&self, names: Vec<String>) -> Result<Pending<String>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::ShowAttachments { names, reply })?;
        Ok(answer)
    }

    /// `EventManager.OnStartScript` for one prim (Q571b): the frame runs
    /// [`Scene::script_started`], the broadcast's two subscribers — the
    /// engine's general enable and `AttachmentsModule.OnScriptStarted`
    /// (290–295), which marks the worn group. The pin's attachments handler
    /// takes the item id beside the local id and never reads it; Q846 supplies
    /// the id from the trigger and the engine half reads it.
    ///
    /// This is the region's own route to the trigger, for the sites that are
    /// not a viewer packet — Q509a's `llSetScriptState`
    /// (`LSLSystemAPI.cs` 2954–2957) is one. The viewer's `SetScriptRunning`
    /// (Q846) is not: its apply arm is already on the frame thread and runs
    /// the same [`Scene::script_started`], because an arm has no queue of its
    /// own to push a post back onto.
    pub fn script_started(&self, local_id: u32, item_id: Uuid) -> Result<(), TerrainError> {
        self.push(Inbound::ScriptStarted { local_id, item_id })
    }

    /// `EventManager.OnStopScript` for one prim (Q571b): the frame runs
    /// [`Scene::script_stopped`], whose attachments half is
    /// `AttachmentsModule.OnScriptStopped` (297–309) and marks behind the
    /// wearer's active-client check. As [`Self::script_started`], the item id
    /// rides from the trigger and the engine half reads it.
    pub fn script_stopped(&self, local_id: u32, item_id: Uuid) -> Result<(), TerrainError> {
        self.push(Inbound::ScriptStopped { local_id, item_id })
    }
}

impl Scene {
    // --- the attachments module's console half (Q571b) ------------------------

    /// `HandleShowAttachmentsCommand` (179–221) over the words after the two
    /// the console consumed. The pin's array carries the command words, so
    /// its `cmd.Length != 2 && cmd.Length < 4` refusal (181) is the single
    /// remainder word here; the all-avatars walk runs on none, the named
    /// report on two or more, and extras past the name are ignored, as at the
    /// pin, where only `cmd[2]` and `cmd[3]` are read (197–199). The pin also
    /// checks `SceneManager.Instance` for a selected scene (187–189) before
    /// walking; Ferroan holds one region per frame and the scene is the only
    /// one (`docs/found/Q571b.md`).
    pub(super) fn show_attachments(&self, names: &[String]) -> String {
        if names.len() == 1 {
            return crate::attachments::SHOW_USAGE.to_owned();
        }
        let mut report = String::new();
        if names.len() >= 2 {
            // `GetScenePresence(firstName, lastName)` (SceneGraph.cs
            // 1027–1037): the first presence whose two name parts equal the
            // arguments under `CurrentCultureIgnoreCase`, child agents
            // included — the handler's own `!sp.IsChildAgent` (209) is the
            // child's exclusion, and a named miss still answers the empty
            // string (220).
            if let Some(agent) = self.find_presence_by_name(&names[0], &names[1])
                && !self.presences[&agent].body.is_child()
            {
                self.append_attachments_report(&mut report, agent);
            }
        } else {
            // `ForEachRootScenePresence` (SceneGraph.cs 1449–1466) skips
            // child and deleted presences; Ferroan's presence map holds
            // neither once either lands, so the child test is the walk's
            // whole filter. The pin enumerates its presence dictionary, whose
            // order is not guaranteed; Ferroan walks the agent ids in order,
            // and the fixture records that order (docs/found/Q571b.md). The
            // pin's per-presence `try`/`catch` (1457–1463) logs and continues
            // past a throwing report; no Ferroan read here can throw.
            report.push_str("--- All attachments for region ");
            report.push_str(&self.region_info.sim_name);
            report.push('\n');
            let mut agents: Vec<Uuid> = self.presences.keys().copied().collect();
            agents.sort_unstable();
            for agent in agents {
                if self.presences[&agent].body.is_child() {
                    continue;
                }
                self.append_attachments_report(&mut report, agent);
            }
        }
        report
    }

    /// `GetAttachmentsReport` (223–251) for one presence: the name line, the
    /// total line and the `ConsoleDisplayList` table. The total precedes the
    /// table, as at the pin, where `AppendFormat` (248) runs before
    /// `AddToStringBuilder` (250); a presence with no attachments answers its
    /// two lines and the empty table.
    fn append_attachments_report(&self, report: &mut String, agent: Uuid) {
        let name = self.presence_name(agent, &self.presences[&agent]);
        report.push_str("Attachments for ");
        report.push_str(&name);
        report.push('\n');

        // `sp.GetAttachments()` (ScenePresence.cs 5882–5886): a copy of the
        // presence's list in insertion order (Q571a).
        let attachments = self.attachments_of(agent);
        let mut rows: Vec<(&'static str, String)> = Vec::new();
        let mut total = 0usize;
        for attachment in &attachments {
            let root = attachment.root_local_id;
            // A hidden or unknown root cannot sit in the list at this part —
            // the derez lift is P2.13c/d — so the group reads below have
            // their group; the fallbacks keep a row honest if that ever
            // changes. The point reads the group side, as the pin's
            // `AttachmentPoint` getter does (SceneObjectGroup.cs 445–451),
            // not the list's copy.
            let (name_text, prims, pos) = match self.objects.group_parts(root) {
                Some((root_part, parts)) => {
                    (root_part.name.clone(), parts.len(), root_part.attached_pos)
                }
                None => (String::new(), 0, [0.0; 3]),
            };
            rows.push(("Attachment Name", name_text));
            rows.push(("Local ID", root.to_string()));
            rows.push(("Item ID", attachment.uuid.to_string()));
            let from_item = self.objects.group_meta(root).0;
            if from_item.is_nil() {
                // `FromItemID.IsZero()` (239): the Temporary branch's empty
                // row, which the pin adds as `"Temporary", ""` (240).
                rows.push(("Temporary", String::new()));
            } else {
                rows.push(("From Item ID", from_item.to_string()));
            }
            rows.push((
                "Attach Point",
                crate::attachments::attachment_point_name(self.objects.attachment_point(root)),
            ));
            rows.push(("Prims", prims.to_string()));
            // `RootPart.AttachedPos + "\n"` (245): the value carries a
            // newline of its own, so the row's own newline ends the line with
            // two — the fixture records the pair.
            rows.push(("Position", crate::attachments::format_vector3(&pos) + "\n"));
            total += prims;
        }
        report.push_str(&format!(
            "--Total Attachment prims for {name} : {total}\n\n"
        ));
        report.push_str(&crate::attachments::display_table(&rows, 2));
    }

    /// `HandleDebugAttachmentsLog` (160–171) over the words after the three
    /// the console consumed: the pin's array carries the command words, so
    /// its `args.Length == 4` is the one remainder word here. `int.TryParse`
    /// (162) admits an optional sign and digits and refuses whitespace,
    /// garbage and overflow; the console's words carry no whitespace of their
    /// own, so Rust's parse admits and refuses the same texts.
    pub(super) fn debug_attachments_log(&mut self, args: &[String]) -> String {
        if args.len() != 1 {
            return crate::attachments::LOG_USAGE.to_owned();
        }
        match args[0].parse::<i32>() {
            Ok(level) => {
                self.attachments.set_debug_level(level);
                format!(
                    "Set attachments debug level to {level} in {}",
                    self.region_info.sim_name
                )
            }
            Err(_) => crate::attachments::LOG_USAGE.to_owned(),
        }
    }

    /// `HandleDebugAttachmentsStatus` (173–177): the two lines the pin sends
    /// as two `Output` calls, joined with a newline — the remote console shows
    /// one scroll entry per command (docs/found/Q571b.md). The handler reads
    /// no argument: any invocation answers both lines, as the fixture's
    /// `status-extra` case records.
    pub(super) fn debug_attachments_status(&self) -> String {
        format!(
            "Settings for {}\nDebug logging level: {}",
            self.region_info.sim_name,
            self.attachments.debug_level()
        )
    }

    /// `HandleSetAutoGrantAttachPerms` (261–282) over the words after the two
    /// the console consumed. The pin's array carries the invoker UUID last
    /// (`RegionConsoleModule.RunCommand` 125–126) and the handler drops it
    /// (263–264) before requiring three words (266); the remote console has
    /// no invoker, so the pin's three are the two registered words plus the
    /// one remainder here, and the value is exact-case `true` or `false`
    /// (272–273). The reply goes to the invoking agent's console at the pin
    /// (281, via `SendConsoleOutput` 253–259) and to the console scroll in
    /// Ferroan.
    pub(super) fn set_auto_grant_attach_perms(&mut self, args: &[String]) -> String {
        if args.len() != 1 {
            return crate::attachments::PARAMETER_ERROR.to_owned();
        }
        let value = args[0].as_str();
        if value != "true" && value != "false" {
            return crate::attachments::PARAMETER_ERROR.to_owned();
        }
        self.store_extra_setting(crate::attachments::AUTO_GRANT_KEY, value);
        format!("{} set to {value}", crate::attachments::AUTO_GRANT_KEY)
    }

    /// `Scene.StoreExtraSetting` (Scene.cs 6776–6792): a same-value store is
    /// skipped, and otherwise the value lands. The pin also writes the
    /// region's extra row (`SaveExtra`, 6789) and fires
    /// `TriggerExtraSettingChanged` (6791), which has no subscribers at this
    /// pin; Ferroan's store is in-memory and starts empty — the pin loads its
    /// dictionary from `simDataService.GetExtra` (896) — and both halves are
    /// deferred (docs/found/Q571b.md).
    fn store_extra_setting(&mut self, name: &str, value: &str) {
        if self.extra_settings.get(name).map(String::as_str) == Some(value) {
            return;
        }
        self.extra_settings
            .insert(name.to_owned(), value.to_owned());
    }

    /// `Scene.GetExtraSetting` (6768–6774): the empty string when the name is
    /// absent. The pin's one reader of `auto_grant_attach_perms` is
    /// `LSL_Api.cs` 4780, a phase 4 row; this part's tests read the store
    /// through it, and the phase 4 reader takes the same door.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn extra_setting(&self, name: &str) -> &str {
        self.extra_settings
            .get(name)
            .map(String::as_str)
            .unwrap_or("")
    }

    /// `SceneGraph.GetScenePresence(firstName, lastName)` (1027–1037): the
    /// first presence whose two name parts equal the arguments under
    /// `CurrentCultureIgnoreCase`. Ferroan folds both sides to lowercase; the
    /// fixture names are ASCII, where the fold and the culture's agree, and a
    /// pair the fold treats as equal but the culture would not is recorded as
    /// the divergence (docs/found/Q571b.md). The candidates walk in sorted
    /// agent-id order, as the all-avatars walk does: the pin reads both
    /// paths from one dictionary snapshot, so its named match is the first
    /// presence its walk would list, and Ferroan's walk order is the
    /// canonical one — a duplicate name resolves to one presence on every
    /// run here.
    fn find_presence_by_name(&self, first: &str, last: &str) -> Option<Uuid> {
        let first = first.to_lowercase();
        let last = last.to_lowercase();
        let mut agents: Vec<Uuid> = self.presences.keys().copied().collect();
        agents.sort_unstable();
        for agent in agents {
            let (avatar_first, avatar_last) =
                self.presence_name_parts(agent, &self.presences[&agent]);
            if avatar_first.to_lowercase() == first && avatar_last.to_lowercase() == last {
                return Some(agent);
            }
        }
        None
    }

    /// The presence's two name parts — `ScenePresence.Firstname` and
    /// `Lastname`, taken from the controlling client at construction
    /// (ScenePresence.cs 1200–1201): the NPC seat's look or the viewer's, as
    /// [`Self::presence_name`] joins them. A presence with neither answers the
    /// two empty texts, and no console word is empty, so it never matches.
    ///
    /// `pub(super)` for the remote admin's agent list (Q693, P5.76):
    /// `XmlRpcGetAgentsMethod` 2170 spells `ScenePresence.Name` out and
    /// `SceneGraph.GetScenePresence(firstName, lastName)` 1027–1037 compares the
    /// two parts, and `Scene::presence_rows` in the parent module reads them
    /// through this one accessor rather than carrying a third copy of the two
    /// sources.
    pub(super) fn presence_name_parts(&self, agent: Uuid, avatar: &Avatar) -> (String, String) {
        if let Some(seat) = &avatar.npc {
            return (seat.look.first_name.clone(), seat.look.last_name.clone());
        }
        if let Some(viewer) = self.viewers.get(&agent) {
            return (
                viewer.link.look.first_name.clone(),
                viewer.link.look.last_name.clone(),
            );
        }
        (String::new(), String::new())
    }

    /// The presence wearing `root`, from the presence-side lists: the pin's
    /// `OnScriptStopped` (305) reads the group's `AttachedAvatar` field, and
    /// Ferroan's group-side registry carries no wearer (Q571a). A worn root
    /// no presence holds answers none, as the pin's null presence does (306).
    pub(super) fn wearer_of(&self, root: u32) -> Option<Uuid> {
        self.presences
            .iter()
            .find(|(_, avatar)| avatar.attachments.holds(root))
            .map(|(agent, _)| *agent)
    }

    /// `sp.ControllingClient.IsActive` (306): an NPC's client is always
    /// active (`NPCAvatar.cs` 602); a seated viewer's is its circuit's flag
    /// (`LLClientView.cs` 478, 556, 588), which the viewer link carries. A
    /// presence whose circuit never opened answers inactive here; the pin's
    /// own null check (306) refuses a missing presence before the read.
    pub(super) fn wearer_active(&self, agent: Uuid) -> bool {
        if self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.npc.is_some())
        {
            return true;
        }
        self.viewers
            .get(&agent)
            .is_some_and(|viewer| viewer.link.circuit_open.load(Ordering::Acquire))
    }

    /// `AttachmentsModule.UpdateAttachmentPosition` (979–986): a worn group's
    /// position write and its mark. No caller exists at the pin; the client
    /// handlers that would drive it are P2.13c/d/e. The pin's
    /// `UpdateGroupPosition` (5857) fires `TriggerGroupMove` (5859) first —
    /// an event with no Ferroan counterpart and no subscriber at this part —
    /// and
    /// its attachment branch sets the root's `AttachedPos` (5863); the mark at
    /// 985 is the `HasGroupChanged` P2.13d's asset update gates on.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn update_attachment_position(&self, root: u32, pos: [f32; 3]) {
        if !self.attachments.enabled() {
            return;
        }
        self.objects.set_attached_pos(root, pos);
        self.objects.mark_changed(root);
    }
}

// --- the attach path (Q571c) -------------------------------------------------

/// `Client_OnObjectAttach`'s refusal alert (1481), verbatim, and the only
/// packet that refusal leaves. `SendAgentAlertMessage(text, false)` is the
/// non-modal form, which is [`AvatarPacket::AgentAlert`]: the circuit stamps
/// the viewer's own agent id and prepends the "/" the non-modal rule carries
/// (`LLClientView.cs` 3232–3243). (Q571c)
const TAKE_REFUSAL: &str = "You don't have sufficient permissions to attach this object";

/// The bound's refusal readout (Q571c): `region.attachments`, hard, carrying
/// the configured 38 and the count the presence list's lock found at the
/// append. The row decides this is a Ferroan-side tightening on a path the pin
/// does not bound — the pin reads its count at 677 and takes
/// `sp.AttachmentsSyncLock` at 714, and its frame is single-threaded, so the
/// window between the two cannot open there — and it is in the same category
/// as `region.cross-attachments`, which P2.13f adds for the crossing payload.
/// The refusal leaves no packet and no viewer alert, as at the pin:
/// `Client_OnObjectAttach` 1489–1497 does nothing when `AttachObject` returns
/// false, unlike the `CanTakeObject` refusal at 1479–1481, which sends one,
/// and the pin's only trace is the plain `LogWarning` at 705 ("Max attachments
/// exceded"), which is not a wire or a log contract. (Q571c)
pub(super) fn refuse_attachment_bound(agent: Uuid, observed: usize) {
    let who = agent.to_string();
    hit(&Hit {
        id: ferroan_diag::REGION_ATTACHMENTS,
        kind: Kind::Hard,
        configured: crate::attachments::MAX_AGENT_ATTACHMENTS as u64,
        observed: observed as u64,
        action: Action::Refuse,
        route: "attachments",
        agent_id: Some(&who),
    });
}

/// The point refusal's readout (Q571c): `region.attachment-point`, hard,
/// carrying the configured `AttachmentPoint.LastValid` (55) and the point 671
/// rejected. The pin refuses the same value at 671–675 and leaves only its
/// `LogWarning` at 673, which names the resolved point and not the one the
/// packet asked for; Ferroan keeps that line and reports here as well, because
/// the bound is on outside input — 632's mask leaves the packet's byte anything
/// from 0 to 127, and the two stored bytes 653 and 659 fall back to are each a
/// byte with no range test on the write that puts one there — and a refusal of
/// it owes a readout whether or not the reference leaves one. Like the bound's
/// own, this leaves no packet and no viewer alert: 1489–1497 does nothing when
/// `AttachObject` returns false. (Q571c)
pub(super) fn refuse_attachment_point(agent: Uuid, rejected: u8) {
    let who = agent.to_string();
    hit(&Hit {
        id: ferroan_diag::REGION_ATTACHMENT_POINT,
        kind: Kind::Hard,
        configured: crate::attachments::LAST_VALID_POINT as u64,
        observed: u64::from(rejected),
        action: Action::Refuse,
        route: "attachments",
        agent_id: Some(&who),
    });
}

impl TerrainFrame {
    /// `ObjectAttach` (112, Q571c): the local id the viewer asked to wear, the
    /// packet's `AttachmentPoint` with its `0x80` append bit still on, and the
    /// circuit's own agent as the wearer. One inbound slot and no answer, as
    /// `Client_OnObjectAttach` (`AttachmentsModule.cs` 1454–1503) invokes the
    /// module and returns nothing. The pin's `HandleObjectAttach`
    /// (`LLClientView.cs` 9414–9422) reads `ObjectData[0]` and no later block,
    /// so the circuit posts one call per packet and not per block. (Q571c)
    pub fn object_attach(&self, agent: Uuid, local_id: u32, point: u8) -> Result<(), TerrainError> {
        self.push(Inbound::ObjectAttach {
            agent,
            local_id,
            point,
        })
    }
}

impl Scene {
    /// `AttachmentsModule.Client_OnObjectAttach` (1454–1503) in the pin's
    /// order: the `Enabled` gate (1456), the first debug line (1459–1461), the
    /// presence refusal (1465–1470), the part lookup with its silent null
    /// refusal (1473–1475), the `CanTakeObject` refusal and its alert
    /// (1479–1483), the `0x80` append split (1485–1486) and the save queue the
    /// success arms (1496).
    ///
    /// The pin's `try`/`catch` around 1463–1502 has no Ferroan counterpart:
    /// nothing in this path throws, and the catch's only act is a `LogError`
    /// (`docs/found/Q571c.md`). The presence refusal's log names the viewer's
    /// name and agent id at the pin (1467–1468); Ferroan carries the agent id
    /// and not the name, because the name lives on the viewer link the circuit
    /// owns and the frame reads it only for the console report.
    ///
    /// 1479's `CanTakeObject` is [`Self::can_take`] with `take_copy` false,
    /// which is `PermissionsModule.CanTakeObject` (1964–2003) over the same
    /// rights the region installed on the viewer link — and its
    /// `sog.IsAttachment` refusal (1974–1975) is the object_permissions
    /// engine's attachment arm, so an already-worn group is refused here and
    /// never reaches 684's duplicate refusal. (Q571c)
    pub(super) fn client_on_object_attach(&mut self, agent: Uuid, local_id: u32, point: u8) {
        // 1456–1457: `if (!Enabled) return;`. The pin does not run this handler
        // at all while the module is unregistered, and Ferroan's circuit posts
        // either way, so this is the same answer the ground detach's gate gives.
        if !self.attachments.enabled() {
            return;
        }
        // 1459–1461: the first debug line. The pin interpolates the handler's own
        // `silent` parameter there, and the handler's only caller is
        // `HandleObjectAttach`'s invoke at `LLClientView.cs` 9421, which passes
        // `false`. Ferroan takes no parameter because it has that one caller, so
        // the line names the value. The `false` at 1489 is a different argument:
        // the one this handler passes down to `AttachObject`.
        if self.attachments.debug_level() > 0 {
            tracing::debug!(
                "[ATTACHMENTS MODULE]: Attaching object with localid {local_id} to {agent} point {point} from ground (silent = false)"
            );
        }
        // 1465–1470: `remoteClient.SceneAgent is not ScenePresence sp`.
        if !self.presences.contains_key(&agent) {
            tracing::error!("[ATTACHMENTS MODULE]: Could not find presence {agent}");
            return;
        }
        // 1473–1475: `m_scene.GetSceneObjectPart(objectLocalID)`, and the null
        // refusal, which logs nothing. `root_local` resolves a linkset member
        // to its root, as `part.ParentGroup` does.
        let Some(root) = self.objects.root_local(local_id) else {
            return;
        };
        // 1479–1483: the take refusal and the one alert it sends. The viewer
        // link carries the rights [`Self::can_take`] reads through the
        // object-permission facts, and an agent with no link has nothing to
        // answer with, so the guard stays ahead of the refusal.
        if !self.viewers.contains_key(&agent) {
            return;
        }
        // 1479 asks the *installed* permission module, so this is the whole of
        // the gate and the alert is its alone (Q876). `CanTakeObject` returns
        // `m_bypassPermissionsValue` at 1967, ahead of the `sog.IsAttachment`
        // refusal at 1974, and the facade with no handler registered answers
        // true (`Scene.Permissions.cs` 339): a bypassing region and a
        // handlerless one both take a worn group with no alert from 1481, and
        // what stops the second wear is `AttachObject`'s duplicate refusal at
        // 683–691, which logs nothing. Enforce reaches 1974, whose false is the
        // alert 1481 names. [`Self::can_take`] answers with the flag the pin
        // reads — [`Self::with_target`] carries `IsAttachment` into
        // `ActionPermissions` — and takes the packet's own id rather than
        // `root`, because the registry resolves one: `StoredScene::is_attachment`
        // takes `root_local(local_id)` and tests that, which is the pin's
        // `part.ParentGroup.IsAttachment` over `GetSceneObjectPart(objectLocalID)`,
        // so a packet naming a linkset member is refused for the group that
        // holds it, as 1974–1975 refuses it. `root` below is the same id
        // resolved once more for the writes.
        if !self.can_take(agent, local_id, false) {
            self.send(&agent, AvatarPacket::AgentAlert(TAKE_REFUSAL.to_owned()));
            return;
        }
        // 1485–1486: the append split, before the call.
        let append = point & crate::attachments::APPEND_BIT != 0;
        let point = point & crate::attachments::POINT_MASK;
        // 1488–1489: "Calls attach with a Zero position" — `silent` false,
        // `addToInventory` true and the experience `UUID.Zero`, the three the
        // pin's own call site fixes.
        if self.attach_object(agent, root, point, false, true, append) {
            // 1491–1496: the save queue on success. The pin queues it here and
            // again behind the appearance write's `changed` answer (1415–1421);
            // both arms are the one entry, so the second replaces the first
            // (`AvatarFactoryModule.cs` 404) and one call is the whole of it.
            self.queue_appearance_save(agent, Instant::now());
        }
    }

    /// `AttachmentsModule.AttachObject` (594–601): the `Enabled` gate over the
    /// internal form, with `resumeScripts` false. P2.13f's crossing receiver is
    /// the other caller at the pin, and it arrives off the frame loop, which is
    /// why the bound's re-test sits at the append and not only at 703.
    /// `pub(super)` for Q478's script attach forms — the pin's callers at
    /// `LSLSystemAPI.cs` 3932 and 3968, which reach it through the sibling
    /// module `scene_script_attach`.
    pub(super) fn attach_object(
        &mut self,
        agent: Uuid,
        root: u32,
        point: u8,
        silent: bool,
        add_to_inventory: bool,
        append: bool,
    ) -> bool {
        if !self.attachments.enabled() {
            return false;
        }
        self.attach_object_internal(agent, root, point, silent, add_to_inventory, false, append)
    }

    /// `AttachmentsModule.cs` 1368–1374's failure cleanup, which the rez path
    /// reaches when [`Self::attach_object_internal`] answers false: 1371's
    /// `RemoveAttachment` and 1372's `DeleteSceneObject`, then 1373's null.
    /// Nothing is logged at either step — the `LogWarning` at 1315 and 1319 is
    /// for the `RezObject` that answered null at 1311, not for a seat that
    /// refused. The inventory item stays, because 1303–1305's call passes
    /// `RemoveItem` false, so the wearer can be offered it again. (Q571e)
    pub(super) fn lift_failed_attachment(&mut self, agent: Uuid, root: u32) {
        // The parts' UUIDs read before the group leaves: the contents cache is
        // keyed by them and `part_uuids_of_group` resolves through the runtime
        // maps `remove_group` retires. A seat that refused still had a live
        // group with a live inventory, so its entries can be in that cache.
        let part_uuids = self.part_uuids_of_group(root);
        self.remove_attachment(agent, root);
        // 1372's delete is the two-argument form, so its `removeScripts` is true
        // (`Scene.cs` 2923-2926) and the group's `Control` records end with it,
        // by the one rule every removal door here follows. A group that never ran
        // a script answers an empty list and this drops nothing.
        let leaving = self.leaving_group_items(root);
        self.objects.remove_group(root);
        self.retire_task_inventory_files(&part_uuids);
        self.retire_control_records(&leaving);
    }

    /// The sending half of `CopyAttachments` (`AttachmentsModule.cs` 315–345
    /// at Pin10 `7dbaf74dd6`), reached from the frame's `Departure` arm: what
    /// the presence wears answers as the hop's attachments. The pin clones
    /// each worn group for the new scene (`CloneForNewScene`), writes the
    /// attach offset into the clone root's `GroupPosition` (331–333 —
    /// "Attachment module assumes that GroupPosition holds the offsets...!"),
    /// leaves `IsAttachment` false in memory only (334 — the serializer does
    /// not carry it, so nothing lands here) and snapshots the script state
    /// (336 — Ferroan has none, P4.22, so `state` sends empty and the
    /// receiver drops a non-empty one from a peer).
    ///
    /// The group's snapshot is the stored scene's `crossing_snapshot`,
    /// `begin_crossing`'s read without the in-transit marking: a worn group
    /// is not walking a border. `None` — a hidden root, a child id, a group
    /// that cannot be snapshotted — skips the element; the pin's
    /// `GetAttachments` list holds only seated roots, so this never fires for
    /// a healthy presence.
    pub(super) fn crossing_attachments(&self, agent: Uuid) -> Vec<CrossAttachment> {
        self.attachments_of(agent)
            .into_iter()
            .filter_map(|attachment| {
                let (mut group, modified) =
                    self.objects.crossing_snapshot(attachment.root_local_id)?;
                // 331–333: the clone root's `GroupPosition` takes the attach
                // offset. `attached_pos` carries the same offset through the
                // XML, and the receiver's attach reads it back there.
                let root = group.parts.first_mut()?;
                root.group_position = root.attached_pos;
                Some(CrossAttachment {
                    sog: crate::to_xml2(&group),
                    extra: group.extra_to_xml_string(),
                    modified,
                    state: String::new(),
                })
            })
            .collect()
    }

    /// The receiving half of `CopyAttachments` (`AttachmentsModule.cs`
    /// 347–397 at Pin10 `7dbaf74dd6`), reached from the frame's `Complete`
    /// arm after the returning pose is stored: the departing region's worn
    /// attachments land here, one element at a time, before the `Arrive` that
    /// follows.
    ///
    /// The pin's order, kept. The outer guard (351) is the caller's — the arm
    /// answers only a non-empty list. `IsDeleted` (355) is a structural no-op
    /// because the arm just created or took this presence.
    /// `DeleteAttachmentsFromScene(isp, true)` (357) goes first, so a failed
    /// hop's dress is replaced, never doubled. Each element then passes the
    /// owner filter (371 — `sog is SceneObjectGroup &&
    /// sog.OwnerID.Equals(sp.UUID)`; an object of another owner never lands
    /// and the pin skips it silently), the extra read (902) and the state
    /// (905). The pin decodes every element at the PUT (`AgentData.Unpack`
    /// 892–908); Ferroan decodes here at frame time, the same observable
    /// result because the decode is pure, and one bad element is refused
    /// alone where the pin's `DeserializeObject` would take the whole
    /// `Unpack` with it.
    ///
    /// Each admitted element lands through `Scene.AddSceneObject`'s
    /// attachment branch (`Scene.cs` 3264–3309), reached at the pin through
    /// `IncomingAttechments` (`Scene.cs` 3217–3230) and
    /// `HandleIncomingAttachments` (`EntityTransferModule.cs` 3147–3172),
    /// which adds one group at a time and skips a refusal alone (3161–3167):
    /// the temporary flag first (3266), the add with no client update — the
    /// pin's own reason at 3268–3269: "Don't sent a full update here because
    /// this will cause full updates to be sent twice for attachments on
    /// region crossings, resulting in viewer glitches." — then the one attach
    /// door (3292: `AttachObject(sp, grp, 0, false, false, true,
    /// UUID.Zero)`). A successful attach clears the flag for free
    /// (`attach_root_writes`), which is the pin's `RemFlag` (3295); a refusal
    /// keeps it and logs, the pin's "arrived but failed to attach, setting to
    /// temp" (3297). The pin's `GetScenePresence` cannot answer null here —
    /// the arm holds this presence — so its two failure logs (3297 and 3301)
    /// collapse to the one below.
    ///
    /// Five divergences are recorded in
    /// [docs/found/Q571i.md](../../../../docs/found/Q571i.md): the
    /// estate-ban gate (`EntityTransferModule.cs` 3152) is not ported, as
    /// every add path records (Q78); `GotAttachmentsData` (3170) is written
    /// at the pin and read nowhere, so no gate lands here; the region's
    /// object bound is spent per element where the pin checks no capacity
    /// (D42); the wire `modified` mark is inert at the pin on both branches —
    /// `attachToBackup=false` leaves it (`SceneGraph.cs` 355–359) and the
    /// non-attachment branch overwrites it with true — so the receiver
    /// parses it and carries it no further; and a duplicate refusal here
    /// skips the element alone, where the pin ignores
    /// `AddRestoredSceneObject`'s false (3270) and attaches a group the scene
    /// graph refused.
    pub(super) fn apply_crossed_attachments(
        &mut self,
        agent: Uuid,
        attachments: Vec<CrossAttachment>,
    ) {
        use crate::arrival::{attachment_shaped, clamp_position};

        // 357: the attachments the presence wore are deleted first.
        self.delete_attachments_from_scene(agent);

        for entry in &attachments {
            // `Unpack`'s decode (901), at frame time. A group that does not
            // decode is refused alone.
            let Some(mut group) = crate::from_xml2(&entry.sog) else {
                log::warn!(
                    "ferroan-scene: refused a crossing attachment: its `sog` did not decode"
                );
                continue;
            };
            // 371: the owner filter. The reader refuses a group with no
            // parts, so the root is here; the shape keeps the answer total.
            match group.parts.first() {
                Some(root) if root.owner_id == agent => {}
                _ => continue,
            }
            // 902: `so.ExtraFromXmlString(info["extra"].AsString())`.
            group.extra_from_xml_string(&entry.extra);
            // 905: `so.SetState(state, m_scene)` — Ferroan has no script
            // state to apply (P4.22). A sender here writes it empty; a
            // non-empty one from a peer is dropped with a log.
            if !entry.state.is_empty()
                && let Some(root) = group.parts.first()
            {
                log::warn!(
                    "ferroan-scene: dropped a crossing attachment's script state: {}({})",
                    root.name,
                    root.uuid
                );
            }

            // 3264: `IsAttachmentCheckFull`'s shape half — an arriving group
            // never carries the flag; the deserializer does not set it.
            let shaped = attachment_shaped(&group);
            let mut parts = group.parts.clone();
            let Some((root_uuid, root_name)) =
                parts.first().map(|root| (root.uuid, root.name.clone()))
            else {
                continue;
            };

            // `AddRestoredSceneObject`'s clamp (SceneGraph.cs 303–347): the
            // attachment-shaped root skips it — its `GroupPosition` holds the
            // attach offset, not a placement — and every other shape takes
            // it, written to every part with the root's velocities zeroed
            // when a bound moved it.
            if !shaped {
                let (placed, clamped) =
                    clamp_position(parts[0].group_position, REGION_SIZE, MIN_HEIGHT);
                parts[0].group_position = placed;
                for part in parts[1..].iter_mut() {
                    part.group_position = placed;
                }
                if clamped {
                    parts[0].velocity = [0.0; 3];
                    parts[0].angular_velocity = [0.0; 3];
                    parts[0].acceleration = [0.0; 3];
                }
            }

            // `SceneGraph.AddSceneObject`'s gates (452–465): a zero uuid and
            // an uuid the scene graph already holds are refused, and the
            // refusal skips this element alone, as
            // `HandleIncomingAttachments` 3161–3167 logs and continues. The
            // pin's own attachment branch ignores that false (3270);
            // docs/found/Q571i.md records the divergence.
            if root_uuid.is_nil()
                || self.objects.root_of_uuid(root_uuid).is_some()
                || self.presences.contains_key(&root_uuid)
            {
                log::warn!(
                    "ferroan-scene: refused crossing attachment {}({}): uuid zero or already held",
                    root_name,
                    root_uuid
                );
                continue;
            }

            // The region's object bound, spent per element before the commit
            // (D42 — the pin checks no capacity here; docs/found/Q571i.md).
            if !self.objects.room_for(parts.len() as u64, "cross-attach") {
                log::warn!(
                    "ferroan-scene: refused crossing attachment {}({}): the region's prims are at their bound",
                    root_name,
                    root_uuid
                );
                continue;
            }

            // `AddSceneObject`'s scale clamp (SceneGraph.cs 470–487) and the
            // attach clamp pair, as every runtime add path: the group's root
            // flags and the group's own attachment state decide the bound of
            // every member, not each part's.
            self.objects.clamp_new_group(&mut parts, None);

            // Local ids: 3260–3262 forces them to 0 and `AttachToScene`
            // (SceneObjectGroup.cs 2377–2408) allocates — the root first,
            // its `ParentID` taking 0 for every shape but the attachment's,
            // which keeps the decoded value until the attach overwrites it
            // with the wearer's (2383–2384, `AttachToAgent` 1144); then the
            // children in link order, each the new root's.
            let mut order: Vec<usize> = (1..parts.len()).collect();
            order.sort_by_key(|&index| parts[index].link_num);
            let root_id = self.local_ids.allocate();
            parts[0].local_id = root_id;
            if !shaped {
                parts[0].parent_id = 0;
            }
            for &index in &order {
                parts[index].local_id = self.local_ids.allocate();
                parts[index].parent_id = root_id;
            }

            // 3266: the temporary flag before the add. A successful attach
            // clears it through `attach_root_writes` — the pin's `RemFlag`
            // (3295) — and a refusal leaves it, the pin's "setting to temp".
            if shaped {
                parts[0].flags |= crate::prim_flags::TEMPORARY_ON_REZ;
            }

            // 3270: `AddRestoredSceneObject(sceneObject, false, false,
            // false)` — no client update, per the pin's own reason at
            // 3268–3269. `plan_arrival` with no clients answers the empty
            // schedule that skipped update would, and the receiver offers
            // nothing, as the pin schedules no full update here.
            let schedules = link::plan_arrival(&parts, false);
            let meta = (group.from_item_id, group.rez_parameter.clone());
            // No `CreateSelected`: `RezObject` sets it inside `if (!attachment)`
            // (`InventoryAccessModule.cs` 1082–1088), so a worn group never
            // carries it.
            self.commit_new_group(&parts, &schedules, meta, false);

            // 3290–3304: the attach through the one door. The point is 0 —
            // "wear wherever the object says" — and the receiver's
            // `resolve_point` reads the offset the XML carries back.
            if shaped && !self.attach_object(agent, root_id, 0, false, false, true) {
                log::warn!(
                    "ferroan-scene: attachment {}({}) arrived but failed to attach; it stays temporary",
                    root_name,
                    root_uuid
                );
            }
        }
    }

    /// `AttachmentsModule.AttachObjectInternal` (613–746), in the pin's order.
    ///
    /// Four of the pin's calls have no Ferroan counterpart at this part and
    /// are recorded in [docs/found/Q571c.md](../../../../docs/found/Q571c.md):
    /// `group.DetachFromBackup()` (709), the backup event's subscription, which
    /// Q571a's registry already answers — a seated group leaves the store out
    /// because `isTimeToPersist` returns false for `IsAttachment`;
    /// `TriggerParcelPrimCountTainted()` (via `AttachToAgent` 1131), the parcel
    /// row's "not fired" stance (Q649); `DetachSingleAttachmentToInv` (721),
    /// which is Q571d's second part and not landed, so a wear-replaced group is
    /// lifted off the wearer's list and left in the scene rather than rezzed on
    /// the ground with its inventory row; and `CreateScriptInstances`/
    /// `ResumeScripts` (734–735), which `resumeScripts` false skips here and
    /// the ground detach already records as having no asynchronous door for
    /// the frame thread (D6). The fifth the list carried — `TriggerOnAttach`
    /// (743), the `attach` script event — landed with Q478: the tail below
    /// posts it through `Scene::offer_attach` (`scene_script_attach.rs`).
    ///
    /// The bound is tested twice and the second test is the one that holds. 703
    /// is the pin's own, on the copy `sp.GetAttachments()` took at 677, and
    /// [`Self::add_attachment`] re-reads the presence list and re-tests inside
    /// the list's lock at the append, because the crossing receiver that will
    /// call this writer arrives off the region frame loop. Where the pin's
    /// pre-lock snapshot would admit a second attach in that window, Ferroan
    /// refuses it and reports `region.attachments`. (Q571c)
    ///
    /// Eight arguments, which is the pin's own count and not a Ferroan one.
    /// [`Scene::attach_object`] passes `resumeScripts` false and is the only
    /// caller with the packet's own shape; 1359, inside the rez-from-inventory
    /// path, passes it true and `add_to_inventory` true, which is Q571e's call
    /// at [`Scene::rez_inventory`]. The parameter stays live under its name
    /// because the two halves it selects land in different places — the script
    /// instances the true arm selects in the worker behind the answer, the
    /// `attach` event the false arm selects in the tail below — and the call
    /// site reads which one it asked for.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn attach_object_internal(
        &mut self,
        agent: Uuid,
        root: u32,
        asked: u8,
        silent: bool,
        add_to_inventory: bool,
        resume_scripts: bool,
        append: bool,
    ) -> bool {
        // 619–626: the sitting avatars' refusal. `GetSittingAvatarsCount` counts
        // every sitter on any part of the group, and `sitting_roots` resolves a
        // seated part to its linkset root, so the membership test is the count
        // being above zero.
        if self.sitting_roots().contains(&root) {
            if self.attachments.debug_level() > 0 {
                tracing::debug!(
                    "[ATTACHMENTS MODULE]: Ignoring request to attach object {root} to {agent} since avatars are still sitting on it"
                );
            }
            return false;
        }
        // 628 and 644–660 read the root's live fields. `root_local` above
        // proved the group is live and not hidden, so `group_parts` has it; the
        // arm answers the pin's false rather than panic on a read that cannot
        // miss here.
        let Some((root_part, _parts)) = self.objects.group_parts(root) else {
            return false;
        };
        let absolute = crate::stored_scene::absolute_position(&root_part, &root_part);
        // 632–675: the mask, the four resolution steps and the `LastValid`
        // bound. `attachment_point` reads the registry the way the pin's getter
        // reads the root's `Shape.State` (SceneObjectGroup.cs 445–451).
        let resolved = crate::attachments::resolve_point(
            asked,
            self.objects.attachment_point(root),
            root_part.shape.last_attach_point,
            root_part.attached_pos,
            absolute,
        );
        let resolved = match resolved {
            Ok(resolved) => resolved,
            Err(rejected) => {
                // 671–675: the pin's `LogWarning`, which names the resolved
                // point and not the one the packet asked for.
                tracing::warn!(
                    "[ATTACHMENTS MODULE]: Invalid attachment point {rejected} SP {agent}"
                );
                refuse_attachment_point(agent, rejected);
                return false;
            }
        };
        let point = resolved.point;
        let attach_pos = resolved.pos;

        // 677–701: the copy, the duplicate refusal and the wear-replaced set.
        let attachments = self.attachments_of(agent);
        let uuid = root_part.uuid;
        let mut to_remove: Vec<u32> = Vec::new();
        let mut do_rem_check = !append;
        for attachment in &attachments {
            // 683–691: the duplicate refusal, which logs nothing at the pin
            // (the two `LogWarning` lines above it are commented out).
            if uuid == attachment.uuid {
                return false;
            }
            if do_rem_check && attachment.point == point {
                to_remove.push(attachment.root_local_id);
                // 697–698: without `WearReplacesAll` only the first group at
                // the point leaves, and the check stops.
                if !self.attachments.wear_replaces_all() {
                    do_rem_check = false;
                }
            }
        }

        // 703–707: the bound on the pre-lock snapshot. `to_remove` holds
        // distinct entries of `attachments`, so the subtraction cannot
        // underflow; the saturating form says so without a branch the pin has
        // no counterpart for.
        if attachments.len().saturating_sub(to_remove.len())
            >= crate::attachments::MAX_AGENT_ATTACHMENTS
        {
            refuse_attachment_bound(agent, attachments.len());
            return false;
        }

        // Q887's review FIX 1: the change bound's gate stands here, in front of
        // the wear-replaced lift below and not behind it. That lift takes the
        // list entry and the group-side mark of every group at the point the
        // wear replaces, and the inventory leg at 725–726 is the first place on
        // this path that writes an unread presence's appearance model — so a
        // gate asked only down there refuses the wear *after* the outfit it
        // would have changed has already been taken off: the resident loses the
        // replaced item from view and from the attachment list while the model
        // still holds it, and the region still saves it as worn. Nothing is
        // recorded between the two, so one question here is the whole of it,
        // and it is asked for the same case the leg at 725–726 runs for — an
        // inventory add, on a presence that is not an NPC. A refusal answers
        // false the way the copy refusal below does: the wear is refused before
        // the seat, the groups it would have replaced stay on, and the group it
        // was for keeps the ground it arrived on.
        let is_npc = self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.presence == crate::npc::PresenceType::Npc);
        if add_to_inventory && !is_npc && !self.admits_attachment_change(agent) {
            return false;
        }

        // 709–711: `DetachFromBackup` has no counterpart (above); the point and
        // the offset are written by the seat and [`Self::attach_to_agent`]
        // inside the lock below, in one pass, as the pin's 1146–1148 do.
        //
        // 714: the pin's `lock (sp.AttachmentsSyncLock)`. Ferroan carries no
        // second lock — the presence list's own mutex is the structural
        // equivalent (Q571a) — so the tail runs with the list's lock taken only
        // at the append, where [`Self::add_attachment`] re-tests the bound.
        //
        // 716–723: the wear-replaced groups leave through Q571a's door. The
        // pin's `DetachSingleAttachmentToInv` (916) is Q571d's second part and
        // is not landed, so what lands here is the lift: the list entry and the
        // group-side mark, which is what makes the bound and every reader agree.
        // The group stays in the scene, stored and unworn, where the pin would
        // have rezzed it on the ground and moved its inventory row; that gap is
        // recorded and not silently narrowed.
        for worn in &to_remove {
            // 720: the pin lifts only a group that came out of an inventory,
            // and a temp attachment's item id is zero, so a temp group at the
            // point stays worn and the list grows past the bound. Ferroan
            // mirrors the guard rather than the outcome: the lift is the list
            // and registry half of `DetachSingleAttachmentToInv`, and the rest
            // of that method — the script snapshot, the appearance detach, the
            // ground rez and the inventory row — is Q571d's second part.
            if !self.objects.group_meta(*worn).0.is_nil() {
                self.remove_attachment(agent, *worn);
            }
        }

        // The bound is read once more here, before the first leg on this path
        // whose effect the frame cannot take back. 725–726 posts a take-copy job
        // for a group with no item id and writes an appearance row and arms the
        // save for one with, and the seat at 728 can still refuse — which it
        // does on the temp-at-the-point shape TB408 records, where 703's mirror
        // is credited the whole wear-replace set and 720's guard lifts none of
        // it, so the list still holds 38 when the append reads it. This is the
        // same read [`AttachmentList::room`] makes and the append's is still the
        // one that holds: P2.13f's crossing receiver can seat between the two,
        // and the seat's refusal then answers false through
        // [`Self::attach_to_agent`] so no save is armed behind that one either.
        // (Q571c)
        if let Some(Err(observed)) = self.presences.get(&agent).map(|avatar| {
            avatar
                .attachments
                .room(crate::attachments::MAX_AGENT_ATTACHMENTS)
        }) {
            refuse_attachment_bound(agent, observed);
            return false;
        }

        // 725–726: the inventory add, skipped for an NPC presence. Its answer
        // holds the seat below, and the pin's own order is why: 726 runs
        // `UpdateUserInventoryWithAttachment` and 728 runs `AttachToAgent`, with
        // nothing between them testing the first — but the first is not able to
        // decline, it is able to **throw**. 752–753 take the new item's id out of
        // `AddSceneObjectAsNewAttachmentInInv`'s return, and a copy that made no
        // item throws there instead: `null` dereferenced under the guard at
        // 1191–1192, or `[0]` of the list 1201 indexes. A throw leaves the frame
        // past 728 as well as past 730–743's scripts and attach event, so the
        // group is not worn and stays on the ground.
        //
        // Ferroan cannot throw, so the answer carries the same state: a copy this
        // wear needs that was not admitted refuses the wear here, before the seat,
        // and the group keeps the ground it arrived on. Seating it anyway would
        // wear it with the nil `FromItemID` it arrived with, which 930–932 inside
        // `DetachSingleAttachmentToInv` (916) reads as a temp attachment's and
        // answers with `DeleteSceneObject` — so the resident's own object would be
        // destroyed by the detach of the wear whose copy was refused, and the copy
        // it needed is the one that did not run. Both refusals below are the
        // frame's own — a full hold, and a copy the queue did not admit — rather
        // than the pin's, and both leave the wear unable to publish the id 1205
        // would have written.
        //
        // The group's own rights are not a third one. The pin tests nothing
        // between 725 and 1205, so the copy is asked with
        // [`crate::take::DerezGate::None`]: a `PERM_COPY` gate on this leg would
        // refuse a wear the pin performs, and the loss it buys is larger than the
        // nil `FromItemID` it guards — a nil id costs the next drop, and a
        // refused leg costs the attachment (Q571g). `is_npc` is the gate's own
        // read above, taken before the wear-replaced lift; nothing between the
        // two changes it.
        if add_to_inventory
            && !is_npc
            && !self.update_user_inventory_with_attachment(agent, root, point, append)
        {
            return false;
        }

        // 728: `AttachToAgent`. Its answer is this one's: the caller queues the
        // appearance save behind a true, and a refusal in the window between the
        // read above and the append must not queue one.
        //
        // 730–743: `resumeScripts` picks between the script instances and the
        // `attach` event, and the pin fires one or the other, never both: the
        // `else` runs 743's `TriggerOnAttach(group.LocalId, group.FromItemID,
        // sp.UUID)` alone, which reaches `PhloxEngine.OnAttach` (1315–1323),
        // carries the wearer's key alone and drops the item id, and the event
        // walks to every LSLText item of the prim. The pin fires it behind a
        // seat that cannot refuse and answers true at 745 whatever the seat
        // did; Ferroan's seat can, and a group the seat refused is not worn, so
        // the event rides the seat's answer here (Q478). The instances half has
        // no counterpart at this tail — starting a script is the region's
        // worker's job, which the frame thread cannot reach without blocking on
        // it (D6; the ground detach records the same gap for 895) — and Q571e's
        // rez path passes true and takes its `CreateScriptInstances` from the
        // seeds the answer carries, started by the worker behind this call,
        // which is the pin's own order. The tail posts the event only on the
        // false arm, the packet's own shape. (Q571c, Q478, Q571e)
        let attached = self.attach_to_agent(agent, root, point, attach_pos, silent);
        if attached && !resume_scripts {
            self.offer_attach(root, agent);
        }
        attached
    }

    /// `AttachmentsModule.AttachToAgent` (1122–1181), in the pin's order except
    /// for 1152's seat, which comes first here and why is the comment under it.
    /// It answers whether the seat landed, and that answer is
    /// [`Self::attach_object_internal`]'s: the caller queues the appearance save
    /// behind a true, and the pin's 1152 cannot refuse so its counterpart is
    /// unconditional there and not here.
    ///
    /// 1130's `DeleteFromStorage` is the scene's own storage-delete queue, which
    /// the region's store worker drains; 1131's `TriggerParcelPrimCountTainted`
    /// has no Ferroan counterpart (Q649). 1133–1142's per-part
    /// `RemoveFromPhysics` is [`StoredScene::physics_prims`]'s attachment
    /// refusal read with the dirty mark [`StoredScene::attach_to_agent`] leaves,
    /// so the frame's next sync pass removes the bodies the group had. 1145's
    /// `AttachedAvatar` and 1150's `AttachedExperienceID` have no field: the
    /// group side carries no wearer (Q571a) and the only caller passes
    /// `UUID.Zero` (1489).
    fn attach_to_agent(
        &mut self,
        agent: Uuid,
        root: u32,
        point: u8,
        pos: [f32; 3],
        silent: bool,
    ) -> bool {
        // 1152's seat comes first here, and 1146's and 1149's writes with it,
        // because `Scene::add_attachment` is Q571a's one writer of both halves
        // and its append carries the bound's re-test: a refusal writes neither
        // and the group is left exactly as it arrived. The pin's order is the
        // reverse — the root's five writes at 1144–1150 and the seat at 1152 —
        // and it cannot be otherwise, because its own test at 703 runs before
        // both and its list cannot fill between them on a single-threaded
        // frame. Ferroan's re-test can refuse after the 703 mirror passed,
        // which is the temp-group shape TB408 records, and a refusal that had
        // already written the parent, the offset and the point byte would leave
        // a group the scene calls an attachment and the presence's list does not
        // hold, with its stored row deleted at 1130 on top. The row decides the
        // order against the pin's for that reason, and nothing between the two
        // can observe the difference.
        if self.add_attachment(agent, root, point).is_none() {
            return false;
        }

        // 1130: the group leaves the store, and the parcel prim count's taint
        // at 1131 is the "not fired" stance Q649 records.
        if let Some((root_part, _)) = self.objects.group_parts(root) {
            self.objects.queue_storage_delete(root_part.uuid);
        }
        self.flush_storage_deletes();

        // 1144–1150 and 1180: the parent, the offset, the group position and
        // the `TemporaryOnRez` clear, in one pass. 1144's `sp.LocalId` is the
        // presence's own local id, which the viewer link carries; a presence
        // with no link has none to give and the root keeps the zero it arrived
        // with. 1146's point byte and 1149's group-side flag went with the
        // seat above.
        let parent = self.viewers.get(&agent).map_or(0, |viewer| viewer.local_id);
        self.objects.attach_to_agent(root, pos, parent);

        if !silent {
            // 1154–1169: a private HUD leaves the awareness of every other
            // client. The pin walks `ForEachClient` and tests
            // `client.IsActive && client.AgentId.NotEqual(so.AttachedAvatar)`;
            // Ferroan's open-viewer walk with the wearer excluded is the same
            // set, because a viewer holds a circuit only from `UseCircuitCode`
            // on (`LLClientView.cs` 478, 556, 588).
            if crate::attachments::is_private_attachment_point(point) {
                self.kill_attached_everywhere(root, agent);
            }
            // 1171–1173: the fudge, so the scheduled full update succeeds.
            self.objects.set_selected(root, false);
            // 1175: `ScheduleGroupForUpdate(FullUpdatewithAnimMatOvr)` — a full
            // update on the root and on every child, because 1149 had set
            // `IsAttachment` and `SceneObjectPart.ScheduleUpdate` (3471–3505)
            // ORs `FullUpdate` into every part of an attachment's word. See
            // [`Self::offer_attached`] for the walk and the send side reads the
            // resulting word in `SceneObjectPart.SendScheduledUpdates` (3639).
            self.offer_attached(root);
        }
        true
    }

    /// `AttachmentsModule.UpdateUserInventoryWithAttachment` (748–756).
    ///
    /// 751–753's copy is Q212's take-copy, which Ferroan runs on the region's
    /// take worker and not on this thread, so the worker cannot hand the new
    /// item's id back (D6). The pin does not need it back: it takes the id out
    /// of the copy's own result at 1204 and writes it into `FromItemID` at
    /// 1205. The frame therefore names the id before the job rides and hands the
    /// same one to the worker (`crate::take::TakeJob::named_item`), which uses
    /// it in place of the `UUID.Random()` at `InventoryAccessModule.cs` 881. The
    /// group and the row then carry one id, and 755's appearance write runs for
    /// it exactly as it does for an object that arrived with one.
    ///
    /// What still does not come back is the item's `AssetID`, which 1414 puts in
    /// the appearance record: the worker mints the asset on its own thread and
    /// no reply channel reaches the frame, so the record carries a nil asset and
    /// the `AvatarAppearance.SetAttachment` already-attached refusal
    /// (`AvatarAppearance.cs` 661–664, whose first condition is
    /// `!existingAttachment.AssetID.IsZero()`) never fires on a Ferroan-written
    /// record. That half is Q571c's and stays recorded in
    /// `docs/found/Q571c.md`.
    ///
    /// The answer is whether this wear's inventory leg completed: whether the
    /// group carries an item id, or one was published for the copy that rode.
    /// Both of its refusals are the frame's own — a full hold, and a copy the
    /// queue did not admit — and both carry, because the pin's counterpart does
    /// not seat the group either: 752–753 throw on a copy that made no item and
    /// 728's `AttachToAgent` is past the throw (Q571g). A `false` therefore
    /// leaves the group unworn on the ground, which is the state the pin's
    /// exception leaves it in, and not a wear that happened.
    ///
    /// What may not refuse here is the group's own rights. The pin tests nothing
    /// between 725 and 1205 — see [`crate::take::DerezGate`], which carries the
    /// citations — so this leg asks the copy door with
    /// [`crate::take::DerezGate::None`]. A `PERM_COPY` gate left in place would
    /// answer `false` for a group the pin wears, and the wear that costs is
    /// larger than the nil `FromItemID` it would protect against: a nil id costs
    /// a drop, and a refused leg costs the attachment.
    ///
    /// The change bound's gate is not asked here. Q887's review FIX 1 moved it in
    /// front of the wear-replaced lift in [`Self::attach_object_internal`], this
    /// method's only caller, for the same case it runs for — an inventory add on
    /// a presence that is not an NPC — because a gate asked down here refused the
    /// wear *after* that lift had already taken the replaced groups off, leaving
    /// the outfit the wearer sees and the rows the service holds disagreeing.
    /// Nothing is recorded between the two, so the caller's one question is the
    /// whole of it.
    fn update_user_inventory_with_attachment(
        &mut self,
        agent: Uuid,
        root: u32,
        point: u8,
        append: bool,
    ) -> bool {
        let from_item = self.objects.group_meta(root).0;
        if from_item.is_nil() {
            // 1198–1202: `CopyToInventory(DeRezAction.TakeCopy, the Object
            // folder, …)`. The take worker overrides a take-copy's destination
            // with the Objects folder itself (`crates/ferroan-scene/src/take.rs`
            // 228–233), so the nil here is the packet's own zero and not a
            // folder the region resolves.
            //
            // 1204–1205: the id the copy makes. Naming it here is what lets the
            // two ground-drop doors pass their nil-item guard at 844–846 on the
            // next call — a fresh scripted attach otherwise reads as temporary
            // and cannot be dropped. The write lands after the enqueue because
            // the pin's 1205 runs after its copy: the asset XML the worker
            // serializes keeps the nil the group arrived with, as the pin's
            // does.
            //
            // The pin takes that id out of the item `CopyToInventory` returned
            // (1198–1205), so a copy that never ran leaves `FromItemID` at the
            // zero it arrived with and 844–846 then refuses the drop as a
            // temporary attachment's (Q512). Ferroan's copy rides to the region's
            // worker and can be refused on the way, so both halves follow the
            // copy's answer here: the hold that keeps a drop's delete behind the
            // reply is taken first — a wear with no room to hold one admits no
            // copy rather than publish an id nothing will answer for — and the
            // id is written only once a job rode.
            let named = Uuid::new_v4();
            if !self.arm_attach_copy_wait(agent, named) {
                let who = agent.to_string();
                hit(&Hit {
                    id: ferroan_diag::REGION_ATTACH_COPY_WAITS,
                    kind: Kind::Hard,
                    configured: ATTACH_COPY_WAITS as u64,
                    observed: (ATTACH_COPY_WAITS as u64).saturating_add(1),
                    action: Action::Refuse,
                    route: "attachment-copy-waits",
                    agent_id: Some(&who),
                });
                return false;
            }
            if !self.derez_objects(
                agent,
                crate::take::DerezAction::TakeCopy,
                Uuid::nil(),
                std::slice::from_ref(&root),
                Some(named),
                // The pin runs this copy ungated, so the copy is not asked
                // whether the wearer may take it (`crate::take::DerezGate`). A
                // refusal that reaches the wear caller from here is one of the
                // frame's own — a full hold, a queue that refused — and each of
                // them the pin withholds 728's seat for too, by throwing at
                // 1201 or 1205 rather than by answering.
                crate::take::DerezGate::None,
            ) {
                // No job rode, so no reply will come to answer the hold and no
                // item will exist for the id to name: free the entry and leave
                // the group with the zero it arrived with, as a refused take
                // leaves the prims. The queue's own bound already reported the
                // refusal, and the guard above reported a full hold.
                self.attach_copy_waits.remove(&named);
                return false;
            }
            self.objects.set_from_item(root, named);
            // 755 sits behind 752's `if` and not inside an `else`: the pin shows
            // the attachment in the wearer's inventory for the copied id as it
            // does for one the group arrived with.
            self.show_attach_in_user_inventory(agent, point, named, append);
            return true;
        }
        self.show_attach_in_user_inventory(agent, point, from_item, append);
        true
    }

    /// Take the hold a scripted wear's ground drop waits on (Q512), keyed by the
    /// item id the wear named for its copy, or refuse when [`ATTACH_COPY_WAITS`]
    /// copies are already in flight. An entry leaves on that copy's reply —
    /// [`Scene::attach_copy_answered`], which posts a drop the frame held — or on
    /// the copy worker's notice that the job made no item and so will make no
    /// reply ([`Self::attach_copy_unmade`]).
    fn arm_attach_copy_wait(&mut self, agent: Uuid, item: Uuid) -> bool {
        if self.attach_copy_waits.len() >= ATTACH_COPY_WAITS {
            return false;
        }
        // The id is minted a moment above and a worn group reaches this branch
        // only with a nil `FromItemID`, so it cannot already be held: an entry
        // for it would belong to a copy of a different group, and
        // `Uuid::new_v4` is the pin's `UUID.Random()` (881).
        self.attach_copy_waits.insert(
            item,
            AttachCopyWait {
                agent,
                drop_asked: false,
            },
        );
        true
    }

    /// The copy worker's notice that a job which named this item made no item —
    /// its XML would not serialize, which stops the job as C#'s throw does
    /// (`InventoryAccessModule.cs` 123–146) — so no reply will come to release
    /// the wear's hold and the entry would never leave (Q512). The drop the hold
    /// was keeping is not posted: the pin's 891 deletes the row 1205 already
    /// named, and with no item there is no row to delete. An id the frame never
    /// armed is a copy of some other job and passes.
    pub(super) fn attach_copy_unmade(&mut self, agent: Uuid, item: Uuid) {
        if self.attach_copy_waits.remove(&item).is_some() {
            tracing::debug!(
                "ferroan-scene: the attachment copy of item {item} for {agent} made no item, so the ground drop's delete was released without one"
            );
        }
    }

    /// `AttachmentsModule.ShowAttachInUserInventory` (1391–1423).
    ///
    /// 1409–1411's `GetItem` refusal is not reachable here: the scene holds no
    /// inventory rows and the frame thread does not block on the service
    /// (D6), so a nil item id is the whole of what 1397–1401 can test and the
    /// lookup that would answer null has no counterpart. 1414's asset id is the
    /// inventory item's `AssetID`, which the same gap withholds, so the record
    /// carries a nil asset — which is the shape Q571d's `AttachmentRecord`
    /// already documents for a row the service produced, and it means
    /// `AvatarAppearance.SetAttachment`'s already-attached refusal
    /// (`AvatarAppearance.cs` 661–664, whose first condition is
    /// `!existingAttachment.AssetID.IsZero()`) never fires on a Ferroan-written
    /// record.
    /// Both gaps are recorded in `docs/found/Q571c.md`.
    fn show_attach_in_user_inventory(&mut self, agent: Uuid, point: u8, item: Uuid, append: bool) {
        // 1397–1401
        if item.is_nil() {
            tracing::error!(
                "[ATTACHMENTS MODULE]: Unable to save attachment. Error inventory item ID"
            );
            return;
        }
        // 1403–1407. The chain at 650–669 cannot leave the resolved point at
        // zero — 667's LeftHand fallback is the last step before 671 — so this
        // arm is the pin's and unreachable on this path; it is kept because the
        // method is the appearance write's only door and P2.13e's rez calls it.
        if point == crate::attachments::DEFAULT_POINT {
            tracing::error!(
                "[ATTACHMENTS MODULE]: Unable to save attachment. Error attachment point"
            );
            return;
        }
        // 1413–1414: the append bit rides with the point, as Q571d's model
        // takes it — `set_attachment` strips `0x80` on an append and keeps the
        // point as given on a replace.
        let flag = if append {
            i32::from(crate::attachments::APPEND_BIT)
        } else {
            0
        };
        let raw_point = i32::from(point) | flag;
        let changed = self.presences.get_mut(&agent).is_some_and(|avatar| {
            avatar
                .appearance_attachments
                .set_attachment(raw_point, item, Uuid::nil())
        });
        // 1415–1422: the save queue behind the `changed` answer. The pin's
        // `AvatarFactory is not null` test is Ferroan's `queue_appearance_save`,
        // which skips a child presence before queueing.
        if changed {
            // Q887: the wear is one explicit change of its own, recorded beside
            // the queue it arms and behind the same `changed` answer. The pin
            // needs no record — 1414 wrote `sp.Appearance` and 923 persists that
            // same object — and a presence whose rows were read records nothing
            // either, because its model already carries the wear and its save
            // writes the model. Only the presence the login `getavatar` failed
            // carries one, and that is the presence whose save has to.
            self.note_attachment_change(agent, AttachmentChange::worn(raw_point, item));
            self.queue_appearance_save(agent, Instant::now());
        }
    }

    /// 1175's update schedule for a group the wearer now wears: a full update
    /// on the root **and on every child**. 1175 is
    /// `ScheduleGroupForUpdate(PrimUpdateFlags.FullUpdatewithAnimMatOvr)`, which
    /// `SceneObjectGroup.cs` 4096–4115 schedules on `RootPart` and then on every
    /// part that is not the root, and `SceneObjectPart.ScheduleUpdate`
    /// (3471–3505) ORs `FullUpdate` into the word of every part whose
    /// `ParentGroup.IsAttachment` is true — which 1149 had already set when
    /// 1175 ran. The pin's terse branch is therefore not reached on this path,
    /// and a child of a worn group is sent in full.
    ///
    /// The rule belongs to the group and not to this path, so the ground detach
    /// does not lend it the other way either. `ScheduleTerseUpdate`
    /// (3442–3469) carries the same `IsAttachment` arm and upgrades a terse
    /// schedule to a full one, and `DetachSingleAttachmentToGround` never clears
    /// the flag: `ClearPartAttachmentData` (`SceneObjectGroup.cs` 476–490)
    /// zeroes the attachment point and the part states and leaves `m_isAttachment`
    /// set, and `RemoveAttachment` (`ScenePresence.cs` 5991–5997) touches the
    /// presence's list only. The pin's 902–903 therefore sends a worn group's
    /// children in full as well, and [`Self::offer_detached`]'s terse children
    /// are this side's divergence from the pin rather than a shape to copy.
    /// Q571d owns that schedule.
    ///
    /// `crate::object_change`'s `schedule` states the same rule once already. It
    /// is private to that module and `offer_edit` takes its offers already
    /// decided, so the upgrade is made here instead of being relied on.
    fn offer_attached(&self, root: u32) {
        let Some((root_part, parts)) = self.objects.group_parts(root) else {
            return;
        };
        // The root first, as the pin schedules it, then every other part in the
        // group's own order, each carrying a full update.
        let mut offers = vec![Offer::Full(root_part.local_id)];
        offers.extend(
            parts
                .iter()
                .filter(|part| part.local_id != root_part.local_id)
                .map(|part| Offer::Full(part.local_id)),
        );
        self.offer_edit(&offers);
    }

    /// 1164–1168's kill for every client but the wearer: a private HUD is now
    /// perceivable by its wearer alone, so the others are told the object left
    /// their awareness.
    fn kill_attached_everywhere(&self, root: u32, wearer: Uuid) {
        for (other, _) in self.viewer_order() {
            if other == wearer {
                continue;
            }
            if self.is_open(&other) {
                self.send(&other, AvatarPacket::Kill(vec![root]));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The arrival walk and the two client rezzes (Q571e1)
// ---------------------------------------------------------------------------

impl TerrainFrame {
    /// `AttachmentsModule.RezAttachments`'s gates (`AttachmentsModule.cs`
    /// 399–544) as one answered post, with the caller's real-login test
    /// (`ScenePresence.cs` 2532) in front of them.
    ///
    /// The walk is the port's one part that reads from outside the frame: 495's
    /// `GetMultipleItems` is a service call and the frame thread does no I/O
    /// (D39), so the region fetches what this answers and posts the rezzes back.
    /// Every gate stays here because every gate reads state only the frame
    /// holds — the module's `Enabled`, the presence's rezzed count and its
    /// appearance — and 451's rows are the appearance's own.
    ///
    /// The answer is a plan and not a started walk: the region runs the fetch
    /// and the loop, and a plan it cannot use costs it nothing.
    pub fn attachment_walk(
        &self,
        agent: Uuid,
    ) -> Result<Pending<crate::attachments::AttachmentWalk>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::AttachmentWalk { agent, reply })?;
        Ok(answer)
    }

    /// `sp.Appearance.RemoveAttachment(point, item)` (`AvatarAppearance.cs`
    /// 747–768) as one answered post, the lift 505 and 511 raise for an item the
    /// fetch did not answer or answered with another owner. The answer is
    /// whether a record left, which the pin's two call sites both drop.
    pub fn remove_stored_attachment(
        &self,
        agent: Uuid,
        point: i32,
        item: Uuid,
    ) -> Result<Pending<bool>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::RemoveStoredAttachment {
            agent,
            point,
            item,
            reply,
        })?;
        Ok(answer)
    }

    /// `AttachmentsModule.RezSingleAttachmentFromInventory` (758–761 and
    /// 763–800) as one answered post: packet 395's door. The answer is the
    /// `RezObject` the internal (1279–1382) would call at 1303, or nothing when
    /// a gate refused — the pin's null, which the handler's caller drops.
    ///
    /// The region posts what the answer carries to its own rez worker, which
    /// reads the item and its asset and calls [`TerrainFrame::rez_from_inventory`];
    /// that is the pin's own order, `RezObject` being the module that does the
    /// I/O (`InventoryAccessModule.cs` 902–930) and the seat being the frame's.
    pub fn rez_attachment_from_inv(
        &self,
        agent: Uuid,
        item_id: Uuid,
        point: u8,
    ) -> Result<Pending<Option<inventory_rez::RezObjectRequest>>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::RezAttachmentFromInv {
            agent,
            item_id,
            point,
            reply,
        })?;
        Ok(answer)
    }

    /// `AttachmentsModule.RezMultipleAttachmentsFromInventory` (802–816) as one
    /// answered post: packet 396's door. The answer holds one slot per item the
    /// packet carried, in the packet's own order, and a refused item is the
    /// `None` at its index — the pin's per-item null from
    /// [`TerrainFrame::rez_attachment_from_inv`] inside the `foreach`. The save
    /// queue at 815 is raised here, on the frame thread, and is not the
    /// region's: it is debounced (5 s) and the seat lands behind it.
    pub fn rez_attachments_from_inv(
        &self,
        agent: Uuid,
        items: Vec<(Uuid, u8)>,
    ) -> Result<Pending<Vec<Option<inventory_rez::RezObjectRequest>>>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::RezAttachmentsFromInv {
            agent,
            items,
            reply,
        })?;
        Ok(answer)
    }
}

impl Scene {
    /// `AttachmentsModule.RezAttachments` (399–544) in the pin's order, with
    /// the three reads that need I/O left to the region.
    ///
    /// 404–408's `sp.Appearance is null` has no counterpart: the appearance is
    /// a field on the presence that exists from its birth, so there is no
    /// uninitialised one to warn about, and the warning's text is not carried.
    /// 421–449's `IAttachmentsService` block never runs: 423's `if (attServ is
    /// not null)` is over the service 425's own comment names as never donated,
    /// so `itemData` is empty on every path, `d` at 524 is always null and the
    /// walk always takes the item form at 1303. The NPC branch at 453–487 is
    /// cited and not ported ([`crate::npc::NpcAttachments`] names the same gap):
    /// it rezzes from assets for a presence with no inventory, and an NPC
    /// presence holds no viewer circuit, so 2532's NPC arm raises no walk.
    pub(super) fn rez_attachments(&mut self, agent: Uuid) -> crate::attachments::AttachmentWalk {
        // 2532, the caller's own test: `IsNPC || IsRealLogin(m_teleportFlags)`.
        let npc = self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.presence == crate::npc::PresenceType::Npc);
        let real_login = self.viewers.get(&agent).is_some_and(|viewer| {
            crate::attachments::is_real_login(viewer.link.teleport_flags.load(Ordering::Acquire))
        });
        if !npc && !real_login {
            // 2547's else arm resumes the scripts of what the presence already
            // wears and sends the appearance and the anim pack; Ferroan holds no
            // script event trigger for the frame thread to call, so there is
            // nothing for it to resume and no second notion of a wearer to read.
            return crate::attachments::AttachmentWalk::NotRealLogin;
        }
        // 401–402: `if (!Enabled) return;`. `Enabled` is 111–121's gate, which
        // already carries 1282's `m_invAccessModule is null` — the region's
        // verdict on the shipped `[Modules] InventoryAccessModule` key is the
        // one input the gate reads beside the config (Q571b).
        if !self.attachments.enabled() {
            return crate::attachments::AttachmentWalk::Disabled;
        }
        // 410–416: the viewer has already rezzed attachments. 414's line names
        // the reason; the pin interpolates `sp.Name` and `m_scene.Name` there
        // and Ferroan carries the agent id, as [`Self::client_on_object_attach`]
        // records for the same two interpolations.
        if self.attachments_count(agent) > 0 {
            if self.attachments.debug_level() > 0 {
                tracing::debug!(
                    "[ATTACHMENTS MODULE]: Not doing attachment rez for {agent} in {} as their viewer has already rezzed attachments",
                    self.region_info.sim_name
                );
            }
            return crate::attachments::AttachmentWalk::AlreadyRezzed;
        }
        // 418–419: the debug line every walked arrival raises.
        if self.attachments.debug_level() > 0 {
            tracing::debug!(
                "[ATTACHMENTS MODULE]: Rezzing any attachments for {agent} from simulator-side"
            );
        }
        // 451: `sp.Appearance.GetAttachments()` (`AvatarAppearance.cs` 568–580),
        // flattened, which the pin's own comment notes may hold duplicate
        // points. `StoredAttachment` carries the point and the item and not the
        // asset, because the service writes a nil asset for every row
        // (`IAvatarService.cs` 406 and 411).
        let attachments: Vec<crate::attachments::StoredAttachment> = self
            .presences
            .get(&agent)
            .map(|avatar| {
                avatar
                    .appearance_attachments
                    .get_attachments()
                    .into_iter()
                    // The door projects every model record as a stored item:
                    // the reader's parse emits the pin's clear rows (406)
                    // beside stored ones, but the model never keeps a clear,
                    // so the option's None arm is unreachable here.
                    .map(|record| crate::attachments::StoredAttachment {
                        point: record.point,
                        item: Some(record.item),
                    })
                    .collect()
            })
            .unwrap_or_default();
        // 453–487: the NPC branch, cited and not ported (above).
        if npc {
            return crate::attachments::AttachmentWalk::Npc;
        }
        // 489–493: the item id list, one per appearance row, in the rows' order.
        // 495's `GetMultipleItems` is the region's; 497's null answer is a
        // fetch that failed and the region reads it as nothing walked.
        crate::attachments::AttachmentWalk::Walk { items: attachments }
    }

    /// 505 and 511's `sp.Appearance.RemoveAttachment(attachPoint, itemID)`: the
    /// row leaves the appearance at its exact point, and the point key leaves
    /// with it when the list empties (`AvatarAppearance.cs` 751–766, which the
    /// pin reads with `TryGetValue` and not by search). The worn group is not
    /// touched — an item the fetch did not answer has no group, and an item with
    /// another owner was never rezzed for this presence.
    pub(super) fn remove_stored_attachment(&mut self, agent: Uuid, point: i32, item: Uuid) -> bool {
        self.presences
            .get_mut(&agent)
            .is_some_and(|avatar| avatar.appearance_attachments.remove_attachment(point, item))
    }

    /// `AttachmentsModule.RezSingleAttachmentFromInventory` (763–800) behind
    /// `Client_OnRezSingleAttachmentFromInv` (1429–1443): packet 395's handler
    /// and its body, in the pin's order. Of the handler the frame carries the
    /// presence test and not the debug line at 1431–1433, which says the same
    /// fact 768–771's does and adds only the viewer's name — the one the frame
    /// holds on the viewer link and reads only for the console report, as
    /// `client_on_object_attach`'s refusal above records.
    ///
    /// 768–771's debug line interpolates `(AttachmentPoint)AttachmentPt`, the
    /// enum's own name for the raw value the packet carried, and
    /// [`crate::attachments::attachment_point_name`] is that table: an undefined
    /// value reads as its number, as a C# enum `ToString` does. 777–794 reads
    /// the appearance and not the presence's list, which is the pin's own reason
    /// for it — a viewer's startup attach calls are ignored against the
    /// appearance while the objects are already on the presence.
    ///
    /// 1289–1298's `ActiveGroupId` has no counterpart: Ferroan's circuit holds
    /// no per-client active group, so the group the internal passes to
    /// `RezObject` at 1303 is nil and the frame's membership rule leaves it nil
    /// ([docs/found/Q571e1.md](../../../../../docs/found/Q571e1.md) records it).
    /// The `try`/`catch` around it fails when the client is gone; Ferroan's
    /// circuit drops a packet whose agent is not this one and the handler's own
    /// presence test refuses the agent the frame holds no presence for, so the
    /// refusal the pin's catch answers is that test and not a second one.
    pub(super) fn client_on_rez_single_attachment_from_inv(
        &mut self,
        agent: Uuid,
        item_id: Uuid,
        point: u8,
    ) -> Option<inventory_rez::RezObjectRequest> {
        // 1435–1440: `remoteClient.SceneAgent is not ScenePresence sp`, answered
        // with a `LogError` and null ahead of 763's gate, and naming the agent id
        // for the reason the refusal above gives.
        if !self.presences.contains_key(&agent) {
            tracing::error!("[ATTACHMENTS MODULE]: Could not find presence {agent}");
            return None;
        }
        // 765–766: `if (!Enabled) return null;`.
        if !self.attachments.enabled() {
            return None;
        }
        // 768–771: the first debug line, with the raw point.
        if self.attachments.debug_level() > 0 {
            tracing::debug!(
                "[ATTACHMENTS MODULE]: RezSingleAttachmentFromInventory to point {} from item {item_id} for {agent} in {}",
                crate::attachments::attachment_point_name(point),
                self.region_info.sim_name
            );
        }
        // 777–794: the already-worn test over the appearance's rows.
        let already_on = self.presences.get(&agent).is_some_and(|avatar| {
            avatar
                .appearance_attachments
                .get_attachments()
                .iter()
                .any(|record| record.item == item_id)
        });
        if already_on {
            // 790–792: the refusal's line, still naming the raw point.
            if self.attachments.debug_level() > 0 {
                tracing::debug!(
                    "[ATTACHMENTS MODULE]: Ignoring request by {agent} to wear item {item_id} at {point} since it is already worn"
                );
            }
            return None;
        }
        // 796–797: the append split, before the call.
        let append = point & crate::attachments::APPEND_BIT != 0;
        let point = point & crate::attachments::POINT_MASK;
        self.rez_single_attachment_from_inventory_internal(agent, item_id, point, append)
    }

    /// `AttachmentsModule.RezMultipleAttachmentsFromInventory` (802–816) behind
    /// `Client_OnRezMultipleAttachmentsFromInv` (1445–1452): packet 396's handler
    /// and its body, in the pin's order. The handler carries nothing but its
    /// presence test, whose else arm logs and calls nothing.
    ///
    /// One slot per item the packet carried, in the packet's order, each the
    /// answer of [`Self::client_on_rez_single_attachment_from_inv`] — which is
    /// what the `foreach` at 811–814 calls and what it drops. 815's save queue
    /// is raised here and not by the region: the pin raises it after the loop
    /// and Ferroan's `queue_appearance_save` arms a five-second deadline the
    /// frame's tick reads, so the seat the worker answers behind lands inside
    /// it and the save carries the rows the loop wrote.
    pub(super) fn client_on_rez_multiple_attachments_from_inv(
        &mut self,
        agent: Uuid,
        items: &[(Uuid, u8)],
    ) -> Vec<Option<inventory_rez::RezObjectRequest>> {
        // 1447–1451: `remoteClient.SceneAgent is ScenePresence sp`, whose else
        // arm logs and calls nothing. Both the loop at 811–814 and the save queue
        // at 815 sit behind it, so an agent the frame holds no presence for arms
        // no appearance row write either — `queue_appearance_save` skips only a
        // child, and an entry it writes for an agent with no presence is one
        // nothing removes.
        if !self.presences.contains_key(&agent) {
            tracing::error!("[ATTACHMENTS MODULE]: Could not find presence {agent}");
            return Vec::new();
        }
        // 804–805: `if (!Enabled) return;`, which answers no slots at all.
        if !self.attachments.enabled() {
            return Vec::new();
        }
        // 807–809: the debug line, with the packet's own count.
        if self.attachments.debug_level() > 0 {
            tracing::debug!(
                "[ATTACHMENTS MODULE]: Rezzing {} attachments from inventory for {agent} in {}",
                items.len(),
                self.region_info.sim_name
            );
        }
        let rezzed = items
            .iter()
            .map(|(item_id, point)| {
                self.client_on_rez_single_attachment_from_inv(agent, *item_id, *point)
            })
            .collect();
        // 815: `m_scene.AvatarFactory?.QueueAppearanceSave(sp.UUID)`.
        self.queue_appearance_save(agent, Instant::now());
        rezzed
    }

    /// `AttachmentsModule.RezSingleAttachmentFromInventoryInternal` (1279–1382)
    /// as the `RezObject` request its 1303 call builds. The rest of the method —
    /// the group the call answers, the `FromItemID` a zero item id would need,
    /// `HasGroupChanged`, `LoadScriptState`, the seat at 1359 and its 1368–1374
    /// cleanup — is Q571e's, in `fn rez_inventory`'s attachment arm, and the
    /// worker reaches it through [`TerrainFrame::rez_from_inventory`].
    ///
    /// 1300's `ItemIDNotZero` decides between the two `RezObject` calls and
    /// Ferroan carries only the item form: `RezObjectRequest` has no asset
    /// field, and every caller of the internal on this path passes a nil asset
    /// anyway (799 passes `UUID.Zero`, and the walk's rows carry none). A nil
    /// item id therefore reads as an item the inventory does not hold, which is
    /// what the pin's asset form answers too — `AssetService.Get` on a nil asset
    /// returns null (944–975) — so both end at nothing rezzed and at 1315's
    /// warning, which the worker raises where it learned the item is missing.
    fn rez_single_attachment_from_inventory_internal(
        &mut self,
        agent: Uuid,
        item_id: Uuid,
        point: u8,
        append: bool,
    ) -> Option<inventory_rez::RezObjectRequest> {
        // 1282's `m_invAccessModule is null` is 401's gate (above), so a caller
        // that got here holds the interface.
        // 1303–1305: `RezObject(sp.ControllingClient, itemID, rezGroupID,
        // Vector3.Zero, Vector3.Zero, UUID.Zero, (byte)1, true, false, false,
        // sp.UUID, true)`. The pin's argument order is RayEnd before RayStart
        // and both are zero, so the request carries no ray. `BypassRayCast` is
        // `(byte)1` here and the permissions the worker computes elsewhere; the
        // difference reaches only `DoPreRezWhenFromItem`'s from-user-item arm
        // (1162–1177), and 511's owner test has already put the wearer on the
        // item's owner for the walk while 924 overwrites it for the packet.
        Some(inventory_rez::RezObjectRequest {
            agent,
            item_id,
            group: Uuid::nil(),
            ray_start: [0.0; 3],
            ray_end: [0.0; 3],
            ray_target: Uuid::nil(),
            ray_end_is_intersection: true,
            rez_selected: false,
            attachment: Some(inventory_rez::AttachmentRez { point, append }),
        })
    }
}
