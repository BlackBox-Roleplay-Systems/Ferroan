// From HalcyonGrid/phlox (Source/Halcyon.Phlox/Types/LSLList.cs, commit e805a56).
// Licence: Apache License 2.0, see ThirdPartyLicenses/Phlox.txt.
// Modified 2026 by Legion Builds.
//
// The Apache License 2.0 text is licenses/Phlox.txt (NOTICE.md), as the pin's
//   ThirdPartyLicenses/Phlox.txt is.
//
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.CoreModules/World/Media/Moap/MoapModule.cs,
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/SlConst.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/World/Media/Moap/MoapModule.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/InWorldz.Phlox/Types/LSLList.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q490's six prim media bindings (P4.G10.4): the set, the get and the clear
//! of a prim's media on the script's own part and on one link.
//!
//! The pin's six bodies are `LSLSystemAPI.cs` 14878-14913 at Pin10
//! 7dbaf74dd6 and its three helpers at 14917-15045, over
//! `IMoapModule.GetMediaEntry` / `SetMediaEntry` / `ClearMediaEntry`
//! (`MoapModule.cs` 140-211). The write side is already Q609's:
//! [`Scene::object_media_write`] with [`crate::media_write::MediaWrite::SetEntry`],
//! the door `TerrainFrame::set_media_entry` and `clear_media_entry` take, so a
//! script's set runs the pin's one order — the entry into the part's own list
//! (192), the `x-mv:` version with `UUID.Zero` (194), the texture's
//! `MediaFlags` bit (196), the group change and the anim schedule (198-199) —
//! and this module adds only what the capability path has none of: the
//! `PRIM_MEDIA_*` rule walk, the link selection, the `ALL_SIDES` clear and the
//! three status codes.
//!
//! Every one of the six bodies opens with `ScriptSleep(1000)` (14880, 14885,
//! 14892, 14897, 14904, 14909), and here it is unconditional — not one of the
//! `[InWorldz.Phlox]` anti-abuse settings the chat, bot and notecard sleeps sit
//! under (`LSLSystemAPI.cs` 253-256) — so every answer rides
//! [`SceneAnswer::ValueDelayed`] with that millisecond count, the shape Q369's
//! `llDialog` sends for its own 1 s (`frame.rs` 19519-19523). The pin's
//! `TriggerScriptChangedEvent(Changed.MEDIA)` (200) has no Ferroan counterpart
//! yet; [docs/found/Q609.md](../../../../docs/found/Q609.md) records it for the write
//! the capability takes, and this row's sets and clears reach the same gap
//! through the same door.
//!
//! The frame thread answers these calls (D39: it owns the scene state, and the
//! writes it applies run in frame order because the frame applies them).
//!
//! The pin's fourth status, `LSL_STATUS_NOT_SUPPORTED` (1004), is the three
//! helpers' null-module branch — 14923 for the get's empty list, 14975 for the
//! set and 15031 for the clear — and it has no counterpart here. A Ferroan
//! scene has no module registry to hold or not hold one: the frame owns the
//! media state directly, which is why Q609's door takes no module argument.
//! The branch is not merely rare at the pin either — this row's first
//! recording run measured it, every write answering 1004 and every read the
//! empty list on a scene with no `IMoapModule` registered
//! ([docs/found/Q490.md](../../../../docs/found/Q490.md)) — so its absence is a
//! structural fact about Ferroan and not an unexercised arm.

use super::*;

use crate::MediaFace;

/// The `PRIM_MEDIA_*` codes (`SlConst.cs` 249-263 at Pin10). The pin's two
/// switches read the same fifteen numbers, and YEngine's six bodies
/// (`LSL_Api.cs` 12798, 12804, 12923, 12929, 13047, 13053) the same.
const PRIM_MEDIA_ALT_IMAGE_ENABLE: i32 = 0;
/// `PRIM_MEDIA_CONTROLS` (1): the read answers 0 for `MediaControls.Standard`
/// and 1 for anything else (14937), and the write stores Standard for 0 and
/// Mini for every other value (14992).
const PRIM_MEDIA_CONTROLS: i32 = 1;
/// `PRIM_MEDIA_CURRENT_URL` (2).
const PRIM_MEDIA_CURRENT_URL: i32 = 2;
/// `PRIM_MEDIA_HOME_URL` (3).
const PRIM_MEDIA_HOME_URL: i32 = 3;
/// `PRIM_MEDIA_AUTO_LOOP` (4).
const PRIM_MEDIA_AUTO_LOOP: i32 = 4;
/// `PRIM_MEDIA_AUTO_PLAY` (5).
const PRIM_MEDIA_AUTO_PLAY: i32 = 5;
/// `PRIM_MEDIA_AUTO_SCALE` (6).
const PRIM_MEDIA_AUTO_SCALE: i32 = 6;
/// `PRIM_MEDIA_AUTO_ZOOM` (7).
const PRIM_MEDIA_AUTO_ZOOM: i32 = 7;
/// `PRIM_MEDIA_FIRST_CLICK_INTERACT` (8).
const PRIM_MEDIA_FIRST_CLICK_INTERACT: i32 = 8;
/// `PRIM_MEDIA_WIDTH_PIXELS` (9).
const PRIM_MEDIA_WIDTH_PIXELS: i32 = 9;
/// `PRIM_MEDIA_HEIGHT_PIXELS` (10).
const PRIM_MEDIA_HEIGHT_PIXELS: i32 = 10;
/// `PRIM_MEDIA_WHITELIST_ENABLE` (11).
const PRIM_MEDIA_WHITELIST_ENABLE: i32 = 11;
/// `PRIM_MEDIA_WHITELIST` (12).
const PRIM_MEDIA_WHITELIST: i32 = 12;
/// `PRIM_MEDIA_PERMS_INTERACT` (13).
const PRIM_MEDIA_PERMS_INTERACT: i32 = 13;
/// `PRIM_MEDIA_PERMS_CONTROL` (14).
const PRIM_MEDIA_PERMS_CONTROL: i32 = 14;

/// The pin's `LSL_STATUS_OK` (14966): what the set and the clear answer when
/// the write ran. The get answers no status — it answers a list.
const LSL_STATUS_OK: i32 = 0;
/// `LSL_STATUS_MALFORMED_PARAMS` (14969), the set walk's `default` arm
/// (15016).
const LSL_STATUS_MALFORMED_PARAMS: i32 = 1000;
/// `LSL_STATUS_NOT_FOUND` (14967): the set's and the clear's face outside the
/// side count (14971, 15040), and both link forms' selection that holds no one
/// part (14888, 14912). The get answers an empty list for the same miss.
const LSL_STATUS_NOT_FOUND: i32 = 1003;

/// The six bodies' `ScriptSleep(1000)`.
const MEDIA_SLEEP_MS: u32 = 1000;

/// One face's stored media entry, the three shapes `GetMediaEntry`
/// (`MoapModule.cs` 140-171) reads out of `part.Shape.Media`.
enum FaceEntry {
    /// `part.Shape.Media` is null (148-151): the pin's `me` stays null and the
    /// set builds a `new MediaEntry()` (14978).
    NoList,
    /// The face is past the stored list's own length, so `media[face]` (155)
    /// throws `IndexOutOfRangeException`. Neither body catches it, so the
    /// engine stops the script and [`SceneAnswer::Failed`] is the bridge's
    /// shape for a pin throw. A list shorter than the side count is reachable:
    /// the capability's update on a listless prim stores the request's own
    /// length (`run_update`'s first branch, `media_write.rs` 378-397), and the
    /// request may carry fewer faces than the prim has.
    PastList,
    /// The stored entry, `None` being the pin's null one — the shape the object
    /// reader never stores and a media update or a `SetMediaEntry` does
    /// (`MediaFacts::entries`, `stored_scene.rs` 1389-1396).
    Entry(Option<MediaFace>),
}

impl Scene {
    // ── The Q490 prim media bindings ───────────────────────────────────────
    //
    // A gone part is the pin's null host: the three prim forms dereference
    // `m_host` with no check (14919, 14971 and 15040 each read
    // `part.GetNumberOfSides()`), so the body throws and the engine stops the
    // script, which is [`SceneAnswer::Failed`]. The three link forms reach
    // `GetLinkParts` (7050-7053), whose null host yields nothing, so
    // `GetSingleLinkPart` answers null and the selection miss is the pin's own
    // 1003 or empty list.

    /// `llSetPrimMediaParams` (14878-14882): `ScriptSleep(1000)` then
    /// `SetPrimMediaParams(m_host, face, parms)`.
    pub(super) fn scene_set_prim_media_params(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone_host("llSetPrimMediaParams");
        };
        let (Some(&face), Some(rules)) = (call.args.ints.first(), call.args.lists.first()) else {
            return SceneAnswer::Failed(
                "llSetPrimMediaParams arrived without its face or its rules".into(),
            );
        };
        self.set_media_params(local_id, face, rules)
    }

    /// `llSetLinkMedia` (14883-14889): the same helper over the one part
    /// `GetSingleLinkPart(link)` selects, and 1003 when that selection holds
    /// no part.
    pub(super) fn scene_set_link_media(&self, call: &SceneCall) -> SceneAnswer {
        let (Some(&link), Some(&face), Some(rules)) = (
            call.args.ints.first(),
            call.args.ints.get(1),
            call.args.lists.first(),
        ) else {
            return SceneAnswer::Failed(
                "llSetLinkMedia arrived without its link, face or rules".into(),
            );
        };
        let Some(host) = self.scene_owner_local(&call.owner) else {
            // 7052-7053: a null host's `GetLinkParts` yields nothing, so the
            // selection holds no part and the body answers 1003.
            return self.media_answer(SceneValue::Int(LSL_STATUS_NOT_FOUND));
        };
        match self.get_single_link_part(host, link) {
            Some(part) => self.set_media_params(part.local_id, face, rules),
            None => self.media_answer(SceneValue::Int(LSL_STATUS_NOT_FOUND)),
        }
    }

    /// `llGetPrimMediaParams` (14890-14894): `ScriptSleep(1000)` then
    /// `GetPrimMediaParams(m_host, face, parms)`.
    pub(super) fn scene_get_prim_media_params(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone_host("llGetPrimMediaParams");
        };
        let (Some(&face), Some(rules)) = (call.args.ints.first(), call.args.lists.first()) else {
            return SceneAnswer::Failed(
                "llGetPrimMediaParams arrived without its face or its rules".into(),
            );
        };
        self.get_media_params(local_id, face, rules)
    }

    /// `llGetLinkMedia` (14895-14901): the same helper over
    /// `GetSingleLinkPart(link)`, and an empty `LSLList` — the get's own miss,
    /// not the set's 1003 — when that selection holds no part.
    pub(super) fn scene_get_link_media(&self, call: &SceneCall) -> SceneAnswer {
        let (Some(&link), Some(&face), Some(rules)) = (
            call.args.ints.first(),
            call.args.ints.get(1),
            call.args.lists.first(),
        ) else {
            return SceneAnswer::Failed(
                "llGetLinkMedia arrived without its link, face or rules".into(),
            );
        };
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return self.media_answer(SceneValue::List(Vec::new()));
        };
        match self.get_single_link_part(host, link) {
            Some(part) => self.get_media_params(part.local_id, face, rules),
            None => self.media_answer(SceneValue::List(Vec::new())),
        }
    }

    /// `llClearPrimMedia` (14902-14906): `ScriptSleep(1000)` then
    /// `ClearPrimMedia(m_host, face)`.
    pub(super) fn scene_clear_prim_media(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone_host("llClearPrimMedia");
        };
        let Some(&face) = call.args.ints.first() else {
            return SceneAnswer::Failed("llClearPrimMedia arrived without its face".into());
        };
        self.clear_media(local_id, face)
    }

    /// `llClearLinkMedia` (14907-14913): the same helper over
    /// `GetSingleLinkPart(link)`, and 1003 when that selection holds no part.
    pub(super) fn scene_clear_link_media(&self, call: &SceneCall) -> SceneAnswer {
        let (Some(&link), Some(&face)) = (call.args.ints.first(), call.args.ints.get(1)) else {
            return SceneAnswer::Failed(
                "llClearLinkMedia arrived without its link or its face".into(),
            );
        };
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return self.media_answer(SceneValue::Int(LSL_STATUS_NOT_FOUND));
        };
        match self.get_single_link_part(host, link) {
            Some(part) => self.clear_media(part.local_id, face),
            None => self.media_answer(SceneValue::Int(LSL_STATUS_NOT_FOUND)),
        }
    }

    /// `GetLinkParts`'s one part (7115-7124): the selection's part when it
    /// holds exactly one, and null when it holds none or more than one. The
    /// pin's loop returns null on the second part it sees and keeps walking
    /// after that; this answers on the second, which is the same answer.
    /// [`Scene::get_link_parts`] is the port of the selection itself, so the
    /// two resolvers of `GetLinkParts` name the same part (D-Q499).
    fn get_single_link_part(&self, host: u32, link: i32) -> Option<ObjectPart> {
        let mut found: Option<ObjectPart> = None;
        for part in self.get_link_parts(host, link) {
            if found.is_some() {
                return None;
            }
            found = Some(part);
        }
        found
    }

    /// `SetPrimMediaParams` (14964-15022) over one part: the face check, the
    /// stored entry or the pin's `new MediaEntry()`, the paired rule walk and
    /// the store.
    fn set_media_params(&self, local_id: u32, face: i32, rules: &[ListValue]) -> SceneAnswer {
        let Some(part) = self.objects.script_part(local_id) else {
            return gone_host("llSetPrimMediaParams");
        };
        // 14971: the face check runs before the entry is read, so a face
        // outside the side count answers 1003 without touching the part. A
        // side count at or below zero — a closed tube's −4, the bound
        // `MediaFacts::sides` proves — refuses every face, as the pin's
        // `face > -5` does.
        let sides = crate::prim_appearance::number_of_sides(&part.shape);
        if face < 0 || face > sides - 1 {
            return self.media_answer(SceneValue::Int(LSL_STATUS_NOT_FOUND));
        }
        // 14977-14978: the stored entry, or the pin's default.
        let mut entry = match face_entry(&part, face) {
            FaceEntry::PastList => {
                // 155: `media[face]` past the stored list's own length throws,
                // and nothing in the body catches it.
                return SceneAnswer::Failed(
                    "llSetPrimMediaParams: the stored media list is shorter than its face, which the pin's media[face] throws on"
                        .into(),
                );
            }
            FaceEntry::Entry(Some(stored)) => stored,
            // 14978: a null entry, and no list at all, both build the default.
            FaceEntry::Entry(None) | FaceEntry::NoList => default_media_face(),
        };
        // 14981-15018: the paired walk.
        if !apply_set_rules(&mut entry, rules) {
            // 15016: the `default` arm returns before the store at 15020, so
            // nothing the walk wrote reaches the part.
            return self.media_answer(SceneValue::Int(LSL_STATUS_MALFORMED_PARAMS));
        }
        self.store_entry(part.uuid, face, Some(entry))
    }

    /// `GetPrimMediaParams` (14917-14962) over one part: the face check, the
    /// entry, then one answer per code the list carries. An empty list is the
    /// answer for a face outside the side count (14919), a null entry (14925)
    /// and any code the switch does not carry (14958), which throws the whole
    /// answer away rather than stopping at the unknown code.
    fn get_media_params(&self, local_id: u32, face: i32, rules: &[ListValue]) -> SceneAnswer {
        let empty = || self.media_answer(SceneValue::List(Vec::new()));
        let Some(part) = self.objects.script_part(local_id) else {
            return gone_host("llGetPrimMediaParams");
        };
        let sides = crate::prim_appearance::number_of_sides(&part.shape);
        if face < 0 || face > sides - 1 {
            return empty();
        }
        let entry = match face_entry(&part, face) {
            FaceEntry::PastList => {
                return SceneAnswer::Failed(
                    "llGetPrimMediaParams: the stored media list is shorter than its face, which the pin's media[face] throws on"
                        .into(),
                );
            }
            // 14925-14926: a null entry, or no list at all, answers the empty
            // list.
            FaceEntry::Entry(Some(entry)) => entry,
            FaceEntry::Entry(None) | FaceEntry::NoList => return empty(),
        };
        match read_rules(&entry, rules) {
            Some(values) => self.media_answer(SceneValue::List(values)),
            None => empty(),
        }
    }

    /// `ClearPrimMedia` (15024-15045) over one part. `ALL_SIDES` (38, −1) is
    /// tested first and clears every face below the side count, one
    /// `ClearMediaEntry` each — so the version bumps once per face, as at the
    /// pin — and the negative face that the next check would refuse is the
    /// selector rather than a miss.
    fn clear_media(&self, local_id: u32, face: i32) -> SceneAnswer {
        let Some(part) = self.objects.script_part(local_id) else {
            return gone_host("llClearPrimMedia");
        };
        let sides = crate::prim_appearance::number_of_sides(&part.shape);
        if face == ALL_SIDES {
            // 15033-15037: every face in order. A side count at or below zero
            // loops zero times and still answers 0, as the pin's does. A face
            // whose write throws stops the loop with the faces already cleared
            // in place, which is what the pin's uncaught exception leaves.
            let limit = usize::try_from(sides.max(0)).unwrap_or(0);
            for index in 0..limit {
                let Some(clear_face) = i32::try_from(index).ok() else {
                    break;
                };
                if let Err(error) = self.write_entry(part.uuid, clear_face, None) {
                    return write_refusal("llClearPrimMedia", error);
                }
            }
            return self.media_answer(SceneValue::Int(LSL_STATUS_OK));
        }
        // 15040-15041: the face check, with no entry read before it.
        if face < 0 || face > sides - 1 {
            return self.media_answer(SceneValue::Int(LSL_STATUS_NOT_FOUND));
        }
        match self.write_entry(part.uuid, face, None) {
            Ok(()) => self.media_answer(SceneValue::Int(LSL_STATUS_OK)),
            Err(error) => write_refusal("llClearPrimMedia", error),
        }
    }

    /// The store: Q609's `SetMediaEntry` door (177-201). The version's update id
    /// is `UUID.Zero` as the pin's 194 writes it for a script-driven set, and
    /// `crate::media_write::run_set_entry` hardcodes it (`media_write.rs` 1057)
    /// rather than carrying it in: the `Uuid::nil()` this passes is the acting
    /// agent, which feeds the gates and reaches no stored field. `Ok` is the
    /// pin's completed write; the `Err` is an exception the pin's body does not
    /// catch, so the engine stops the script and [`write_refusal`] turns it into
    /// that.
    fn write_entry(
        &self,
        prim: Uuid,
        face: i32,
        entry: Option<MediaFace>,
    ) -> Result<(), crate::media_write::MediaError> {
        self.object_media_write(
            Uuid::nil(),
            prim,
            crate::media_write::MediaWrite::SetEntry { face, entry },
        )
    }

    /// The two callers of [`Scene::write_entry`] that answer a status: the
    /// face check has already run, so `FaceInvalid` is unreachable and answers
    /// the same 1003 rather than a refusal.
    fn store_entry(&self, prim: Uuid, face: i32, entry: Option<MediaFace>) -> SceneAnswer {
        match self.write_entry(prim, face, entry) {
            Ok(()) => self.media_answer(SceneValue::Int(LSL_STATUS_OK)),
            Err(crate::media_write::MediaError::FaceInvalid) => {
                self.media_answer(SceneValue::Int(LSL_STATUS_NOT_FOUND))
            }
            Err(error) => write_refusal("llSetPrimMediaParams", error),
        }
    }

    /// An answer carrying the bodies' `ScriptSleep(1000)` (14880 and the five
    /// beside it).
    fn media_answer(&self, value: SceneValue) -> SceneAnswer {
        SceneAnswer::ValueDelayed {
            value,
            sleep_ms: MEDIA_SLEEP_MS,
            shout: None,
        }
    }
}

/// The pin's null host: the three prim forms dereference `m_host` with no
/// check, so the body throws and the engine stops the script.
fn gone_host(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!("{function}: the calling part is gone, which the pin's null host throws on").into(),
    )
}

/// An exception the pin's body does not catch, as the bridge refuses it. The
/// variant names which of the pin's throws it is, for the readout.
fn write_refusal(function: &str, error: crate::media_write::MediaError) -> SceneAnswer {
    SceneAnswer::Failed(
        format!(
            "{function}: the media write ended as the pin's {error:?}, which nothing in the body catches"
        )
        .into(),
    )
}

/// `media[face]` (`MoapModule.cs` 155) for one face. The callers run the pin's
/// face check first, so a negative face never reaches here; the `try_from`
/// answers [`FaceEntry::PastList`] rather than panicking, because the pin's own
/// index expression would have thrown on it.
fn face_entry(part: &ObjectPart, face: i32) -> FaceEntry {
    match part.shape.media_entries.as_ref() {
        None => FaceEntry::NoList,
        Some(list) => match usize::try_from(face).ok().and_then(|index| list.get(index)) {
            None => FaceEntry::PastList,
            Some(slot) => FaceEntry::Entry(slot.clone()),
        },
    }
}

/// The pin's `new MediaEntry()` (14978): every field at its default, which is
/// what `OpenMetaverse/Primitives/ObjectMedia.cs` 60-199 at libomv
/// `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b` constructs and what
/// the stored-column reader answers for a map carrying none of the fifteen
/// keys (`payloads.rs`'s `media_face`). The two URL fields are `None`, which the read renders as the
/// empty text exactly as `me.CurrentURL ?? string.Empty` (14939-14940) does,
/// and the whitelist is `None`, which the read answers with the empty text as
/// 14949-14950 does.
fn default_media_face() -> MediaFace {
    MediaFace {
        alt_image_enable: false,
        auto_loop: false,
        auto_play: false,
        auto_scale: false,
        auto_zoom: false,
        controls: 0,
        current_url: None,
        first_click_interact: false,
        height_pixels: 0,
        home_url: None,
        perms_control: 0,
        perms_interact: 0,
        whitelist: None,
        whitelist_enable: false,
        width_pixels: 0,
    }
}

/// `SetPrimMediaParams`'s walk (14981-15018): `while (i < rules.Length - 1)`,
/// the code at `i` and the value at `i + 1`, so a trailing code with no value
/// is dropped and an empty list stores the default entry and answers 0.
/// `false` is the `default` arm's `LSL_STATUS_MALFORMED_PARAMS`, which returns
/// before the store.
///
/// The code is read through [`crate::particles::get_lsl_integer_item`], the
/// port of `GetLSLIntegerItem` (`LSLList.cs` 414-435) Q506's rules walk
/// already runs: an int is itself, a float through
/// `LslConvert.FloatToInteger`, a text or key through `Encoding.CastToInt`,
/// and every other element 0 — which is code 0, `PRIM_MEDIA_ALT_IMAGE_ENABLE`,
/// as it is at the pin. The value is read inside the arm that takes it, as the
/// pin's `switch` does, so the `default` arm reads nothing.
fn apply_set_rules(entry: &mut MediaFace, rules: &[ListValue]) -> bool {
    let mut index = 0usize;
    while index + 1 < rules.len() {
        let code = crate::particles::get_lsl_integer_item(&rules[index]);
        index += 1;
        let matched = match code {
            PRIM_MEDIA_ALT_IMAGE_ENABLE => {
                entry.alt_image_enable = rules_int(rules, index) != 0;
                true
            }
            PRIM_MEDIA_CONTROLS => {
                // 14991-14993: Standard for 0, Mini for every other value.
                entry.controls = if rules_int(rules, index) == 0 { 0 } else { 1 };
                true
            }
            PRIM_MEDIA_CURRENT_URL => {
                entry.current_url = Some(rules_text(rules, index));
                true
            }
            PRIM_MEDIA_HOME_URL => {
                entry.home_url = Some(rules_text(rules, index));
                true
            }
            PRIM_MEDIA_AUTO_LOOP => {
                entry.auto_loop = rules_int(rules, index) != 0;
                true
            }
            PRIM_MEDIA_AUTO_PLAY => {
                entry.auto_play = rules_int(rules, index) != 0;
                true
            }
            PRIM_MEDIA_AUTO_SCALE => {
                entry.auto_scale = rules_int(rules, index) != 0;
                true
            }
            PRIM_MEDIA_AUTO_ZOOM => {
                entry.auto_zoom = rules_int(rules, index) != 0;
                true
            }
            PRIM_MEDIA_FIRST_CLICK_INTERACT => {
                entry.first_click_interact = rules_int(rules, index) != 0;
                true
            }
            // 15001-15002: the two pixel counts take the integer as it is. The
            // pin bounds neither, and neither does this: the value is an `i32`
            // the boundary already charged against `script.scene-list-bytes`
            // (docs/LIMITS.md), and a width or a height the pin would store it
            // answers the same number.
            PRIM_MEDIA_WIDTH_PIXELS => {
                entry.width_pixels = rules_int(rules, index);
                true
            }
            PRIM_MEDIA_HEIGHT_PIXELS => {
                entry.height_pixels = rules_int(rules, index);
                true
            }
            PRIM_MEDIA_WHITELIST_ENABLE => {
                entry.whitelist_enable = rules_int(rules, index) != 0;
                true
            }
            PRIM_MEDIA_WHITELIST => {
                // 15004-15008: the text splits on every comma and each part is
                // trimmed; nothing is escaped on the way in, and the count is
                // the pin's own — the text the boundary charged is the bound.
                let text = rules_text(rules, index);
                entry.whitelist = Some(
                    text.split(',')
                        .map(str::trim)
                        .map(str::to_owned)
                        .collect::<Vec<String>>(),
                );
                true
            }
            // 15010-15014: `(MediaPermission)(byte)(int)`, so the stored value
            // is the low byte of the script's integer and a negative one wraps
            // to 128..=255. `media_write.rs` 291-292 records the same truncation
            // for the wire's own integer.
            PRIM_MEDIA_PERMS_INTERACT => {
                entry.perms_interact = rules_int(rules, index) as u8 as i32;
                true
            }
            PRIM_MEDIA_PERMS_CONTROL => {
                entry.perms_control = rules_int(rules, index) as u8 as i32;
                true
            }
            _ => false,
        };
        index += 1;
        if !matched {
            return false;
        }
    }
    true
}

/// `GetPrimMediaParams`'s walk (14929-14961): one answer per code, in the
/// list's own order, and `None` for the `default` arm (14958) that throws the
/// whole answer away.
fn read_rules(entry: &MediaFace, rules: &[ListValue]) -> Option<Vec<ListValue>> {
    let mut out = Vec::with_capacity(rules.len());
    for rule in rules {
        let code = crate::particles::get_lsl_integer_item(rule);
        let value = match code {
            // 14935: the pin adds 0 whatever the entry holds — the read never
            // looks at `EnableAlterntiveImage`, and YEngine's arm at
            // `LSL_Api.cs` 12847-12849 carries the same literal under its own
            // "Not implemented". [docs/found/Q490.md](../../../../docs/found/Q490.md)
            // records it and the TB row it is filed as.
            PRIM_MEDIA_ALT_IMAGE_ENABLE => ListValue::Int(0),
            PRIM_MEDIA_CONTROLS => ListValue::Int(if entry.controls == 0 { 0 } else { 1 }),
            PRIM_MEDIA_CURRENT_URL => ListValue::Text(
                entry
                    .current_url
                    .as_deref()
                    .unwrap_or("")
                    .as_bytes()
                    .to_vec(),
            ),
            PRIM_MEDIA_HOME_URL => {
                ListValue::Text(entry.home_url.as_deref().unwrap_or("").as_bytes().to_vec())
            }
            PRIM_MEDIA_AUTO_LOOP => ListValue::Int(flag(entry.auto_loop)),
            PRIM_MEDIA_AUTO_PLAY => ListValue::Int(flag(entry.auto_play)),
            PRIM_MEDIA_AUTO_SCALE => ListValue::Int(flag(entry.auto_scale)),
            PRIM_MEDIA_AUTO_ZOOM => ListValue::Int(flag(entry.auto_zoom)),
            PRIM_MEDIA_FIRST_CLICK_INTERACT => ListValue::Int(flag(entry.first_click_interact)),
            PRIM_MEDIA_WIDTH_PIXELS => ListValue::Int(entry.width_pixels),
            PRIM_MEDIA_HEIGHT_PIXELS => ListValue::Int(entry.height_pixels),
            PRIM_MEDIA_WHITELIST_ENABLE => ListValue::Int(flag(entry.whitelist_enable)),
            PRIM_MEDIA_WHITELIST => match entry.whitelist.as_deref() {
                // 14950: a null list answers the empty text.
                None => ListValue::Text(Vec::new()),
                // 14949-14954: every entry escaped through
                // `Uri.EscapeDataString` and joined with ", ".
                Some(list) => ListValue::Text(join_escaped(list)),
            },
            PRIM_MEDIA_PERMS_INTERACT => ListValue::Int(entry.perms_interact),
            PRIM_MEDIA_PERMS_CONTROL => ListValue::Int(entry.perms_control),
            _ => return None,
        };
        out.push(value);
    }
    Some(out)
}

/// The pin's `me.AutoLoop ? 1 : 0` and the five beside it (14941-14945,
/// 14948) — the six reads that answer a stored boolean as 1 or 0.
fn flag(value: bool) -> i32 {
    i32::from(value)
}

/// One rules element read as an integer, `GetLSLIntegerItem`
/// (`LSLList.cs` 414-435) through Q506's port.
fn rules_int(rules: &[ListValue], index: usize) -> i32 {
    match rules.get(index) {
        Some(value) => crate::particles::get_lsl_integer_item(value),
        None => 0,
    }
}

/// One rules element read as a string, `GetLSLStringItem` (`LSLList.cs`
/// 437-464). A text or key element is its own bytes, which is what the three
/// string codes carry; an int is its digits; and a float, a vector, a rotation,
/// a nested list or a null answers the empty text, where the pin's last arm is
/// `object.ToString()` — a float its six-fractional-digit rendering, a vector
/// and a rotation their own overrides, a list the type's name and a null a
/// throw. No media rule carries one of those: the three string codes are a URL,
/// a home URL and a comma-separated whitelist, and
/// [docs/found/Q490.md](../../../../docs/found/Q490.md) records the divergence.
fn rules_text(rules: &[ListValue], index: usize) -> String {
    match rules.get(index) {
        Some(ListValue::Text(bytes)) | Some(ListValue::Key(bytes)) => {
            String::from_utf8_lossy(bytes).into_owned()
        }
        Some(ListValue::Int(int)) => int.to_string(),
        _ => String::new(),
    }
}

/// `string.Join(", ", urls)` over the escaped entries (14949-14954). The
/// escape is `Uri.EscapeDataString`, which
/// [`ferroan_scripting::escape_url`] ports as `llEscapeURL`'s own body
/// (16025) — the same call the pin makes here — so the whitelist's read and
/// `llEscapeURL` answer one rule.
fn join_escaped(list: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    for (index, url) in list.iter().enumerate() {
        if index > 0 {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(&ferroan_scripting::escape_url(url.as_bytes()));
    }
    out
}
