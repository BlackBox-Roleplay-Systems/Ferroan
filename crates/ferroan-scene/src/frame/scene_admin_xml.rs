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
//   Source/OpenSim.Region.Framework/Scenes/Serialization/SceneXmlLoader.cs
//     (LoadPrimsFromXml 44-79: the open gate 49, the reader 51-56, the node
//      walk 58-73 with the `newIDS` reset at 65 and the add at 72, and the
//      unopenable-file throw at 78; DeserializeGroupFromXml2 225-228;
//      SavePrimsToXml 82-101: the `<scene>` lines 87 and 98, `GetEntities`
//      89 and the per-group `WriteLine` 94; SavePrimsToXml2 128-133;
//      SavePrimListToXml2 166-186 and 188-221: the writer 190, the `<scene>`
//      line 193, the commented-out per-group `WriteLine` 209-211, the group
//      write 210, the `</scene>` line 217 and the stream flush 218;
//      LoadPrimsFromXml2 235-240 and 261-289: the reader 265-267, the node
//      walk 269-283 and the `startScripts` branch 276-283)
//   Source/OpenSim.Region.Framework/Scenes/Serialization/SceneObjectSerializer.cs
//     (FromOriginalXmlFormat 56-75: the sanitize 57 and the catch-to-null
//      67-72; FromXml2Format 277-349: the null on failure)
//   Source/OpenSim.Region.Framework/Scenes/SceneManager.cs
//     (LoadCurrentSceneFromXml 236-240, SaveCurrentSceneToXml 224-234,
//      SaveCurrentSceneToXml2 246-250 and LoadCurrentSceneFromXml2 261-265:
//      the serialiser?. hops the admin methods reach)
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//     (XmlRpcLoadXMLMethod 1829-1881: the `m_requestLock` 1836, the hardcoded
//      `newIDS` `true` at 1859 and the format dispatch 1856-1868;
//      XmlRpcSaveXMLMethod 1883-1932)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (AddNewSceneObject 2821-2824 and its three-argument form 2839-2852)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (AddNewSceneObject 376-386; AddSceneObject 444-534: the null gate
//      446-450, the zero-uuid refusal 451-456, the already-held refusal
//      458-463, the `m_clampPrimSize` loop 474-487, `Entities.Add` 501 and
//      `ScheduleGroupForUpdate` 523-524)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (AttachToScene 2378-2413: the `RegionHandle` stamp 2381, the root's
//      fresh `LocalId` 2385-2386, `PartsInLinkOrder` 2390 and the children
//      loop 2391-2406; ResetIDs 3971-3990)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (ResetIDs 3242-3249)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The frame half of the Q734 admin scene XML: the document parse, the
//! per-node read, the add walk and the save assembly behind the remote
//! admin's `xml_version` 1 and 2 methods.
//!
//! The division the pin does not have: the body (the region's
//! `remote_admin.rs`) owns the file and the URL — the open gate
//! (`SceneXmlLoader.cs` 49 and its throw at 78), the fetch, the
//! `scene-xml-bytes` charge and the member set — and hands the frame the
//! document bytes; the frame owns what the pin's `SceneXmlLoader` statics
//! own, the parse, the walk, the add and the assembly. The pin's
//! `m_requestLock` around the load (`RemoteAdminPlugin.cs` 1836) is the
//! body's too: one frame answers one request per iteration, so two loads
//! interleave nothing the pin's lock would have separated.
//!
//! The parse is `parse_document`, the strict single-root form: the pin's
//! `doc.Load` (`SceneXmlLoader.cs` 56 and 267) dies the same way on a
//! malformed document, and the body throws the text as stands. A v1
//! document first rides [`crate::xml::sanitize_xml`], the fold the
//! pin's `FromOriginalXmlFormat` runs on every node (`SceneObjectSerializer.cs`
//! 57) and Ferroan's OAR original read already carries; a document that is
//! not valid UTF-8 parses as it stands, the pin's reader having no text
//! layer to fold.
//!
//! What the pin's `doc.FirstChild` walk (58 and 269) does with a document
//! whose first child is not the scene root — an XML declaration or a leading
//! comment — is to iterate that node's own children, which are none, and
//! load zero groups without an error. Ferroan's parse skips the prolog and
//! reads the scene root, so it loads the groups such a document holds.
//! Comment nodes between the groups ride the same divergence: the pin
//! iterates `ChildNodes` with the comments in them and a comment node is a
//! null read that v1 dies on (below) and v2 skips, while Ferroan's
//! `elements()` walks the elements only. `docs/found/Q734.md` records both.
//!
//! The per-node read is the pin's own deserializer's Ferroan counterpart:
//! v1's node is [`crate::xml::read_original`]'s root and v2's is
//! [`crate::xml::read_xml2`]'s — the same readers the OAR and crossing
//! paths run, so the linkset and task-item bounds come along inside them and
//! the document carries one byte charge, the body's. The v1 read resets the
//! group's ids because the admin path hardcodes `newIDS: true`
//! (`RemoteAdminPlugin.cs` 1859 → `SceneXmlLoader.cs` 65); the v2 walk has
//! no reset (`SceneXmlLoader.cs` 274-275) and the uuids stand as written.
//!
//! A node that reads as null is fatal on v1 and skipped on v2, and the
//! difference is the pin's own: `FromOriginalXmlFormat` catches every failure
//! and answers null (`SceneObjectSerializer.cs` 67-72), so v1's `obj.ResetIDs`
//! dereferences the null and the load dies with the null-reference the body
//! reports; v2's null rides `AddNewSceneObject` into `AddSceneObject`'s null
//! gate (`SceneGraph.cs` 446-450), which logs and the walk goes on. Neither
//! path rolls back: the groups a document added before its fatal or skipped
//! node stay added, as the pin's loop leaves them.
//!
//! The add walk is [`super::oar_objects`]'s place walk minus its position
//! clamp: the pin's XML path goes through `AddNewSceneObject` and never the
//! restored-object clamp (`SceneGraph.cs` 300-347) the OAR row carries, so a
//! document's positions stand as written. What remains is the pin's own
//! sequence — the zero-uuid and already-held refusals (451-463), the scale
//! clamp (474-487 and `AttachToScene`'s 2408), the fresh local ids (2385-2406),
//! the scheduled full update (523-524) and the commit. The one bound the pin
//! does not carry is Ferroan's own: the `room_for` charge is D42's, spent
//! before any local id is drawn, as on every runtime add. No counterpart
//! exists for `InvalidateDeepEffectivePerms` (`SceneXmlLoader.cs` 73 — Ferroan
//! stores no effective-perm cache), `StartParcelTracking` (531, inert per
//! Q78), `TriggerObjectAddedToScene` (`Scene.cs` 2843 — Ferroan has no event
//! bus) or the script instances the v2 walk's `startScripts` branch would
//! start (`SceneXmlLoader.cs` 276-283 — the admin path passes false, and
//! script start is Phase 4's).
//!
//! The save assembles the pin's own text: `SavePrimsToXml`'s
//! `WriteLine("<scene>\n")` (87) and `WriteLine("</scene>\n")` (98) with the
//! per-group `WriteLine` (94) between them, and `SavePrimListToXml2`'s
//! `WriteLine("<scene>")` (193) and `WriteLine("</scene>")` (217) with the
//! per-group write commented out (209-211), so the v2 groups run together.
//! `WriteLine` appends `Environment.NewLine`, which is `\n` on the Linux
//! oracle host the evidence is recorded on and `\r\n` on the pin's Windows —
//! Ferroan writes the fixed LF the host measures, and `docs/found/Q734.md`
//! records the divergence. The pin's v2 writer is not another of them: the
//! `XmlTextWriter` over the stream (190) is never disposed, but it writes
//! through, and the recorded v2 save carries the complete document —
//! `fixtures/remote-admin/xml-heightmap.json` case 22 measures it, its
//! groups running together inside the shell this save assembles the same
//! way.
//! Neither format writes script state — Ferroan stores none (Phase 4) — and
//! the pin's v1 `ToOriginalXmlFormat` does, `docs/found/Q734.md` records
//! that too. The group walk is [`StoredScene::live_roots`], the
//! `GetEntities()` counterpart (89 and 269's scene), sorted where the pin's
//! entity dictionary is unordered, and each group is
//! [`StoredScene::snapshot_group`]'s — the one the backup, the take, the
//! crossing and the buy copy all serialize, so the admin save cannot drift
//! from them.

use super::*;

use ferroan_llsd::xml::{Element, parse_document};

/// The `xml_version` member of the admin XML methods
/// (`RemoteAdminPlugin.cs` 1850-1868 and 1902-1920): [`Self::Original`] is
/// `"1"`, the form `SavePrimsToXml` and `LoadPrimsFromXml` carry, and
/// [`Self::Xml2`] is `"2"`, the form `SavePrimsToXml2` and
/// `LoadPrimsFromXml2` carry. The body maps the member's text to this and
/// throws the pin's `unknown Xml{0} format` for anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneXmlFormat {
    /// `"1"` — the original XML format.
    Original,
    /// `"2"` — the XML2 format.
    Xml2,
}

/// The load's refusal (Q734): the body maps each to the pin's own throw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SceneXmlLoadRefusal {
    /// A node the v1 reader cannot read. The pin's `newIDS` reset dereferences
    /// the null `FromOriginalXmlFormat` answers (`SceneXmlLoader.cs` 61-65),
    /// and the load dies with the null-reference the body reports. The v2
    /// walk's null nodes are skipped, not fatal, so this refusal is v1's
    /// alone.
    NullNode,
    /// The document did not parse — Ferroan's parser text as it stands. The
    /// pin dies the same way: its `doc.Load` (`SceneXmlLoader.cs` 56 and 267)
    /// throws the `XmlException` the body reports.
    Parse(String),
}

/// The document parse: the strict single-root form the pin's `doc.Load`
/// answers, with the v1 sanitize the pin's serializer runs on every node
/// (`SceneObjectSerializer.cs` 57). A document that is not valid UTF-8 parses
/// as it stands — the sanitize folds text, and there is no text to fold.
fn parse_root(document: &[u8], format: SceneXmlFormat) -> Result<Element, SceneXmlLoadRefusal> {
    let parsed = match format {
        SceneXmlFormat::Original => match std::str::from_utf8(document) {
            Ok(text) => parse_document(crate::xml::sanitize_xml(text).as_bytes()),
            Err(_) => parse_document(document),
        },
        SceneXmlFormat::Xml2 => parse_document(document),
    };
    parsed.map_err(|error| SceneXmlLoadRefusal::Parse(error.to_string()))
}

/// One `<scene>` child as a group: the pin's `FromOriginalXmlFormat` /
/// `DeserializeGroupFromXml2` on the node's `OuterXml`, with the v1 reset the
/// admin path's hardcoded `newIDS` reaches. `None` is the pin's null.
fn read_node(node: &Element, format: SceneXmlFormat, now: u32) -> Option<ObjectGroup> {
    let mut group = match format {
        SceneXmlFormat::Original => crate::xml::read_original(node, now)?,
        SceneXmlFormat::Xml2 => crate::xml::read_xml2(node, now)?,
    };
    if format == SceneXmlFormat::Original {
        // `obj.ResetIDs()` (SceneXmlLoader.cs 65): fresh uuids, fresh
        // inventory ids, `LocalId` zeroed — [`crate::oar::reset_group_ids`]
        // is the reset every Ferroan `newIDS` path runs.
        crate::oar::reset_group_ids(&mut group);
    }
    Some(group)
}

impl Scene {
    /// The load half of the admin XML methods (Q734): parse, walk and add,
    /// in the document's order. The body owns the open gate, the fetch and
    /// the byte charge; this is the `SceneXmlLoader` walk itself.
    pub(super) fn admin_load_xml(
        &mut self,
        document: &[u8],
        format: SceneXmlFormat,
    ) -> Result<(), SceneXmlLoadRefusal> {
        let root = parse_root(document, format)?;
        let now = crate::xml::unix_now();
        for node in root.elements() {
            match read_node(node, format, now) {
                Some(group) => self.admin_xml_add(group),
                None if format == SceneXmlFormat::Original => {
                    // The pin's `obj.ResetIDs` dereferences the null and the
                    // load dies here, the groups it already added staying
                    // added (SceneXmlLoader.cs 61-65).
                    return Err(SceneXmlLoadRefusal::NullNode);
                }
                None => {
                    // `SceneGraph.AddSceneObject`'s null gate (446-450): the
                    // pin logs the null object and the walk goes on with the
                    // next node.
                    log::warn!(
                        "ferroan-scene: the admin XML scene document held a node the v2 reader could not read; it was skipped"
                    );
                }
            }
        }
        Ok(())
    }

    /// The save half of the admin XML methods (Q734): the pin's assembly over
    /// every live group, as text — the body owns the file. `WriteLine`'s
    /// `Environment.NewLine` is the fixed LF the Linux oracle host measures;
    /// the module docs carry the divergence. The pin's v2 writer is never
    /// disposed but writes through, so its recorded save is the complete
    /// document this one answers.
    pub(super) fn admin_save_xml(&self, format: SceneXmlFormat) -> String {
        let mut document = String::new();
        document.push_str(match format {
            // `WriteLine("<scene>\n")` (87): the literal's own newline and
            // the line's.
            SceneXmlFormat::Original => "<scene>\n\n",
            // `WriteLine("<scene>")` (193).
            SceneXmlFormat::Xml2 => "<scene>\n",
        });
        for root in self.objects.live_roots() {
            // The group the backup, the take, the crossing and the buy copy
            // all serialize — the overlay, the link order and the hidden-part
            // refusal included — so the admin save cannot drift from them.
            let Some(group) = self.objects.snapshot_group(root) else {
                continue;
            };
            match format {
                SceneXmlFormat::Original => {
                    document.push_str(&crate::xml::to_original_xml_in_region(
                        &group,
                        self.region_handle,
                    ));
                    // The per-group `WriteLine` (94): the newline the next
                    // group's XML does not carry.
                    document.push('\n');
                }
                SceneXmlFormat::Xml2 => {
                    // The per-group `WriteLine` is commented out (209-211):
                    // the groups run together, as the pin's text does.
                    document.push_str(&crate::xml::to_xml2_in_region(&group, self.region_handle));
                }
            }
        }
        document.push_str(match format {
            SceneXmlFormat::Original => "</scene>\n\n",
            SceneXmlFormat::Xml2 => "</scene>\n",
        });
        document
    }

    /// One document group into the scene (Q734): the add walk
    /// [`super::oar_objects`]'s place runs, minus its position clamp — the
    /// pin's XML path goes through `AddNewSceneObject` (`Scene.cs`
    /// 2821-2852) and never the restored-object clamp (`SceneGraph.cs`
    /// 300-347), so the document's positions stand as written and
    /// `AttachToScene` stamps only the region handle and the fresh ids.
    fn admin_xml_add(&mut self, mut group: ObjectGroup) {
        let mut parts = std::mem::take(&mut group.parts);
        if parts.is_empty() {
            // The readers refuse a group with no part, so this is the total
            // shape only.
            log::warn!(
                "ferroan-scene: the admin XML scene document held a group with no part; it was not placed"
            );
            return;
        }

        // `SceneGraph.AddSceneObject` 451-456 and 458-463: a zero uuid and a
        // uuid the scene already holds are both refused. The pin logs an
        // error for the first and a debug for the second; both are warnings
        // here, as on the OAR row.
        if parts[0].uuid.is_nil() {
            log::warn!(
                "ferroan-scene: tried to add admin XML object {} with a zero uuid; it was not placed",
                parts[0].name
            );
            return;
        }
        if self.objects.root_of_uuid(parts[0].uuid).is_some()
            || self.presences.contains_key(&parts[0].uuid)
        {
            log::warn!(
                "ferroan-scene: the scene graph already contains admin XML object {} {}; it was not placed",
                parts[0].name,
                parts[0].uuid
            );
            return;
        }

        // The region's object bound has no C# counterpart on this path — the
        // pin checks no capacity on its XML load — but it is Ferroan's
        // documented bound (D42), every other runtime add path spends it
        // before it commits, and this one spends it before any local id is
        // drawn.
        if !self.objects.room_for(parts.len() as u64, "admin-xml-in") {
            log::warn!(
                "ferroan-scene: refused admin XML object {}({}): the region's prims are at their bound; it was not placed",
                parts[0].name,
                parts[0].uuid
            );
            return;
        }

        // `AddSceneObject`'s `m_clampPrimSize` loop (474-487) and the scale
        // clamp `AttachToScene` reaches through `ApplyPhysics`
        // (2408, the method at 3150, into `ApplyPhysicsToParts` at 3163);
        // `clamp_new_group` is that pair, as on the OAR row.
        self.objects.clamp_new_group(&mut parts, None);

        // `AttachToScene` (2378-2413) draws only the zeros: a part whose
        // `LocalId` the document gave it keeps that id — the root at
        // 2385-2386, the children at 2401-2402 in `PartsInLinkOrder`'s stable
        // order — every child's `ParentID` becomes the root's (2404), and the
        // root's own parent is zeroed for the box shapes a document carries
        // (2383-2384). The read leaves the document's ids on the parts
        // (`xml_read`'s `apply_part`, 327 and 359; `finish_parts`, 248-267,
        // zeroes only the root's parent), and the v1 walk zeroes them first
        // (`read_node`'s reset, the pin's `ResetIDs` at `SceneObjectPart.cs`
        // 3242-3249), so the guard decides per format: v1 always draws, v2
        // keeps what the document wrote. The recording does not witness this:
        // `xml-heightmap.json`'s two `pre_saved` cases are saves the replay runs
        // before the case's own request, and it compares them with the id values
        // masked out, so neither shows an id surviving a load. The guard stands
        // on the pin's code read above.
        let mut order: Vec<usize> = (1..parts.len()).collect();
        order.sort_by_key(|&index| parts[index].link_num);
        if parts[0].local_id == 0 {
            parts[0].local_id = self.local_ids.allocate();
        }
        let root_id = parts[0].local_id;
        parts[0].parent_id = 0;
        for &index in &order {
            if parts[index].local_id == 0 {
                parts[index].local_id = self.local_ids.allocate();
            }
            parts[index].parent_id = root_id;
        }

        // `ScheduleGroupForUpdate` (523-524): the group's full update with
        // the anim and material override, reached from the XML path through
        // `AddNewSceneObject`'s `sendClientUpdates: true` (`Scene.cs`
        // 2821-2824), and skipped while no client is connected, as the pin's
        // skips it.
        let clients = self.viewers.keys().any(|agent| self.is_open(agent));
        let schedules = link::plan_arrival(&parts, clients);

        // The commit installs the group over the runtime layer and stamps the
        // root the dirty mark `HasGroupChanged` leaves (`SceneGraph.cs`
        // 381-382), so the next backup persists the group where the document
        // placed it.
        let meta = (group.from_item_id, group.rez_parameter);
        // No `CreateSelected`: a document places a group already built, and only
        // `RezObject`'s `RezSelected` arm asks for the flag.
        self.commit_new_group(&parts, &schedules, meta, false);
        self.offer_scheduled(&parts, &schedules);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1_GROUP: &str = concat!(
        "<SceneObjectGroup><RootPart><SceneObjectPart>",
        "<UUID>71234567-89ab-cdef-0123-456789abcdef</UUID>",
        "</SceneObjectPart></RootPart><OtherParts /></SceneObjectGroup>"
    );
    const V2_GROUP: &str = concat!(
        "<SceneObjectGroup><SceneObjectPart>",
        "<UUID>71234567-89ab-cdef-0123-456789abcdef</UUID>",
        "</SceneObjectPart></SceneObjectGroup>"
    );

    fn document(group: &str) -> Vec<u8> {
        format!("<scene>\n{group}\n</scene>\n").into_bytes()
    }

    /// The document parse is the strict form: an unclosed root is the refusal
    /// carrying the parser's own text, in both formats.
    #[test]
    fn a_malformed_document_is_the_parse_refusal_carrying_the_parser_s_text() {
        for format in [SceneXmlFormat::Original, SceneXmlFormat::Xml2] {
            match parse_root(b"<scene>", format) {
                Err(SceneXmlLoadRefusal::Parse(text)) => assert!(
                    text.contains("byte"),
                    "the refusal must carry the parser's own position: {text}"
                ),
                other => panic!("an unclosed root must not parse: {other:?}"),
            }
        }
    }

    /// The v1 read resets the ids, because the admin path hardcodes
    /// `newIDS: true` (`RemoteAdminPlugin.cs` 1859).
    #[test]
    fn a_v1_node_reads_and_resets_its_uuid() {
        let root =
            parse_root(document(V1_GROUP).as_slice(), SceneXmlFormat::Original).expect("parses");
        let node = root.elements().next().expect("one group");
        let group = read_node(node, SceneXmlFormat::Original, 0).expect("the node reads");
        assert_ne!(
            group.parts[0].uuid.to_string(),
            "71234567-89ab-cdef-0123-456789abcdef",
            "the v1 read must reset the document's uuid"
        );
        assert_eq!(group.parts[0].local_id, 0, "the reset zeroes the local id");
    }

    /// The v2 walk has no reset (`SceneXmlLoader.cs` 274-275): the uuids and
    /// the ids stand as written.
    #[test]
    fn a_v2_node_reads_and_keeps_its_uuid() {
        let root = parse_root(document(V2_GROUP).as_slice(), SceneXmlFormat::Xml2).expect("parses");
        let node = root.elements().next().expect("one group");
        let group = read_node(node, SceneXmlFormat::Xml2, 0).expect("the node reads");
        assert_eq!(
            group.parts[0].uuid.to_string(),
            "71234567-89ab-cdef-0123-456789abcdef",
            "the v2 read must keep the document's uuid"
        );
    }

    /// A node that is not a group reads as the pin's null, in both formats.
    #[test]
    fn a_node_that_is_not_a_group_reads_as_none() {
        let root = parse_root(b"<NotAGroup />", SceneXmlFormat::Original).expect("parses");
        assert!(read_node(&root, SceneXmlFormat::Original, 0).is_none());
        assert!(read_node(&root, SceneXmlFormat::Xml2, 0).is_none());
    }
}
