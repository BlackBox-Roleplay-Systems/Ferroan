// Copyright (c) 2026 Ferroan contributors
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
    /// `AttachmentsModule.OnScriptStarted` (290–295) and marks the worn group.
    /// The pin's handler takes the item id beside the local id and never reads
    /// it; the trigger sites are later rows, and the local id is the whole of
    /// the event.
    pub fn script_started(&self, local_id: u32) -> Result<(), TerrainError> {
        self.push(Inbound::ScriptStarted { local_id })
    }

    /// `EventManager.OnStopScript` for one prim (Q571b): the frame runs
    /// `AttachmentsModule.OnScriptStopped` (297–309) and marks behind the
    /// wearer's active-client check.
    pub fn script_stopped(&self, local_id: u32) -> Result<(), TerrainError> {
        self.push(Inbound::ScriptStopped { local_id })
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
