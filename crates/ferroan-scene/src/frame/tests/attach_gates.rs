// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q478's (P4.G9.4) attach gates and list answers the recording's rig cannot
//! reach, driven at the handler: the detach's four later gates and its 4029
//! tail, the options form's positive entries, and the two attach forms' own
//! arguments and refusals.
//!
//! Every case here answers a review finding against
//! `src/frame/scene_script_attach.rs`, and each is measured against the
//! recording or the pin's text rather than assumed.
//! `fixtures/script-oracle/attach.lsl` runs its one `llDetachFromAvatar()` at
//! line 48, before the first
//! `llAttachToAvatar(CHEST)` at line 50, so the three plain-form sections reach
//! only the not-worn gate at `LSLSystemAPI.cs` 4015, and the other two batteries
//! never detach at all. Of the four options-form reads the three batteries make,
//! `lfo` (`[1, 1, 1, 5]`) and `lf3` (`[1, 5]`) name points nobody is worn at and
//! `h4` (`[1, 31, 1, 1]`) names the HUD's own private point, which 10359's first
//! clause drops before the set is read, so no section ever holds an entry the
//! second clause let through.
//!
//! The wear runs through the packet door, the way `frame/tests/attach.rs` does
//! for Q571c, because the LSL door will not produce these states:
//! `llAttachToAvatar`'s own permission gate (3917-3921) reads the same
//! `PermsMask` bit 4018 reads, so a group whose grant lacks `PERMISSION_ATTACH`
//! can never be worn by the call the recording runs, while
//! `Client_OnObjectAttach` (`AttachmentsModule.cs` 1454-1503) reads no mask at
//! all. The fixture is Q571c's, imported from `frame/tests/attach.rs` the way
//! `detach.rs` imports `attachments.rs`'s `unescape_oracle_line`: one wearer, one
//! module install, one door. The detach's grants are the recording's own three
//! rows — `fresh`'s zero granter and empty mask, `granted`'s owner with 32 and
//! `other-granter`'s second agent with 32, the three `grant` lines of
//! `attach.txt`.
//!
//! What these tests witness, and what they cannot. The shout is the one answer
//! that tells the detach's later states apart: 4016-4017, 4023-4024, 4027-4028
//! and 4029 all answer the pin's silent void, so the three silence cases prove
//! the gate runs and that the state is reachable — and since the tail now calls
//! Q571h's inventory form, all three read the group as still worn afterwards: a
//! port that dropped the null-item or the granter gate would lift the group the
//! assertion sees, while the wearer case's state is defended twice over, by the
//! gate and by the inventory form's own presence guard. The shout and the
//! tail's detach are observable now, in both directions: the tail lifts the
//! group off the wearer's list and the scene deletes it, and a port that kept
//! it worn would fail the case at the foot of the file. The options
//! form's three reads are observable in both directions too: the entries, their
//! order, and each half of 10359's disjunction beside 10351-10353's key test.
//! The two attach forms are observable in both directions too, and in a way the
//! recording cannot be: 3932 and 3968 answer the pin's ignored value either way,
//! so the wear and the point the group lands on are the witness. The temp form's
//! non-owner leg is witnessed in both of its branches too — the refusal shout
//! for a wearer without the transfer right, which is why this file seats the
//! second agent and holds it, and the transfer for one with it, whose witness
//! is the owner moved, the grants zeroed and the group worn at the point.
//!
//! The dispatch arms are not re-witnessed here — the recording's replay drives
//! all seven through the engine and the frame's own match table — so each call
//! names its handler and carries the id the binding posts.

use super::attach::{
    attach_group, attach_post, attach_scene, bound_guard, root_of_uuid, wearer, worn_item,
};
use super::*;
use ferroan_scripting::SceneArgs;

/// The group's uuid, Q571c's first admitted group and the one its default scene
/// wears, so the fixture's part is the part every case beside this one admits.
const FIRST_GROUP: u128 = 0x1111_1111_2222_4333_8444_5555_5555_5551;

/// The second group's uuid, the one `two_worn_at_chest` in `frame/tests/attach.rs`
/// admits between its first and its third.
const SECOND_GROUP: u128 = 0x1111_1111_2222_4333_8444_5555_5555_5553;

/// The script item's id in the fixture's rows. The recording carries none — the
/// pin's rez posts a random one, which `attach_replay.rs`'s own constant and its
/// reasoning carry — and nothing compares the two: the grant hangs off the row,
/// so a case reads it by the id the call names and the part holds a row under it.
const GATES_SCRIPT_ITEM: u128 = 0x478_0012;

/// The recording's `other` agent, `00000000-0000-0000-0000-000047800003`, which
/// is the `other-granter` section's granter. 4024 compares the row's granter to
/// the part's owner and reads no presence, so which non-owner it is does not
/// matter; what matters is that it is not the owner, and this is the one the
/// recording's own refusal names.
const NON_OWNER: u128 = 0x478_0003;

/// `SlConst.PERMISSION_ATTACH` (211 at Pin10), the bit 4018 tests. Written as the
/// pin's number and not as `scene_permissions.rs`'s `PERM_ATTACH`, so a grant
/// made with it answers the gate only if Ferroan's own constant is the bit the
/// pin's is: a Ferroan constant moved off 32 would leave these groups ungranted
/// and fail the four cases that wear one.
const ATTACH_PERM: i32 = 32;

/// The two points the options form's cases name, the recording's head values
/// (`attach.txt`'s `point chest 1` and `point lhand 5`, which `attach_replay.rs`'s
/// tie test ties to the pin's enum and to `crate::attachments::LEFT_HAND_POINT`).
/// Chest is the point the batteries attach at and is not a private point, so a
/// case at it isolates 10359's second clause from its first; LHand is the other
/// point the recording names and one the fixture never wears at.
const CHEST: u8 = 1;
const LHAND: u8 = 5;

/// One group of the fixture with the grant hung off its root as a script row —
/// the shape `script_item_grant` (`stored_scene.rs` 170-175) reads, the row under
/// the call's own item id whose asset type is `ASSET_TYPE_LSL_TEXT`. The two type
/// columns are the recording's head values, tied to Ferroan's own constants by
/// `attach_replay.rs`'s tie test.
fn script_group(uuid_tail: u128, granter: Uuid, mask: i32) -> crate::ObjectGroup {
    let mut group = attach_group(uuid_tail, worn_item());
    let mut script = crate::xml::blank_item(1);
    script.item_id = Uuid::from_u128(GATES_SCRIPT_ITEM);
    script.inv_type = INV_TYPE_LSL;
    script.asset_type = ASSET_TYPE_LSL_TEXT;
    script.running = true;
    script.perms_granter = granter;
    script.perms_mask = mask;
    group.parts[0].items.push(script);
    group
}

/// `groups` worn at Chest through the packet door, in the order given, every wear
/// past the first with the append bit on so 1485-1486 splits it off and Q571c's
/// wear-replace (692-700) leaves the groups already at the point. The answer is
/// the scene, the part uuids in the order given and the roots, each resolved
/// through the scene and each asserted worn: a case whose post was refused would
/// be reading a gate the pin's body never reaches.
fn worn(groups: Vec<(u128, crate::ObjectGroup)>) -> (Scene, Vec<Uuid>, Vec<u32>) {
    let parts: Vec<Uuid> = groups
        .iter()
        .map(|(tail, _)| Uuid::from_u128(*tail))
        .collect();
    let (mut scene, _feed, _save) =
        attach_scene(groups.into_iter().map(|(_, group)| group).collect());
    let mut roots = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let root = root_of_uuid(&scene, *part);
        let point = if index == 0 {
            CHEST
        } else {
            CHEST | crate::attachments::APPEND_BIT
        };
        attach_post(&mut scene, wearer(), root, point);
        assert!(
            scene.objects.is_attachment(root),
            "the packet door did not wear the group at {part}, so the case below is \
             not the state it names"
        );
        roots.push(root);
    }
    (scene, parts, roots)
}

/// A root's uuid, read off the scene the way `attached_list`
/// (`scene_script_attach.rs` 80-92) reads it, so a case compares the handler's
/// answer to the group's own key and not to a literal the fixture and the handler
/// could both be wrong about.
fn root_uuid(scene: &Scene, root: u32) -> Uuid {
    scene
        .objects
        .view(root)
        .map(|view| view.part.uuid)
        .unwrap_or_else(|| panic!("local id {root} is not in the scene"))
}

/// One scene call at one of the row's handlers, the five fields the bridge
/// carries. `func` is the id the binding posts
/// (`crates/ferroan-scripting/src/bindings/detach_from_avatar.cpp` 40 and its
/// sibling for the list form) and the handler does not read it — the dispatch arm
/// does — so the field carries the real constant rather than a placeholder. The
/// call stops one step short of the frame's request channel because the arm is
/// the replay's, not this file's.
fn gate_call(func: i32, owner: Uuid, item: Option<Uuid>, args: SceneArgs) -> SceneCall {
    SceneCall {
        func,
        owner: SceneOwner::Part(owner),
        session: SessionId::Item(Uuid::nil()),
        item,
        args,
    }
}

/// The detach's call: no arguments, the part the script belongs to and the item
/// its permissions hang off — the pin's `m_host` and `GetInventorySelf`'s row
/// (4014 and 4016-4017).
fn detach_call(part: Uuid, item: Option<Uuid>) -> SceneCall {
    gate_call(SCENE_DETACH_FROM_AVATAR, part, item, SceneArgs::default())
}

/// The detach's call over the fixture's own row.
fn fixture_detach_call(part: Uuid) -> SceneCall {
    detach_call(part, Some(Uuid::from_u128(GATES_SCRIPT_ITEM)))
}

/// One of the two attach forms' call: the part the script belongs to, the item
/// its permissions hang off, and the one integer argument the pin casts to
/// `uint` at 3932 and 3968. Neither form reads an avatar of its own — 3928 and
/// 3959 read the granter's presence — so the call names no wearer and the case
/// seats one.
fn attach_form_call(func: i32, part: Uuid, point: i32) -> SceneCall {
    gate_call(
        func,
        part,
        Some(Uuid::from_u128(GATES_SCRIPT_ITEM)),
        SceneArgs {
            ints: vec![point],
            ..SceneArgs::default()
        },
    )
}

/// The options form's call: the avatar the read names as its first text argument,
/// and one options list. The handler reads no host and no item — 10342-10362 has
/// neither read — so the two fields carry the fixture's part and row and nothing
/// is asserted of them.
fn options_call(avatar: Uuid, options: Vec<ListValue>) -> SceneCall {
    gate_call(
        SCENE_GET_ATTACHED_LIST_FILTERED_LIST,
        avatar,
        Some(Uuid::from_u128(GATES_SCRIPT_ITEM)),
        SceneArgs {
            texts: vec![avatar.hyphenated().to_string().into_bytes()],
            lists: vec![options],
            ..SceneArgs::default()
        },
    )
}

/// The answer `attached_list` gives one set of keys, hyphenated and in the order
/// given: the text 10360 appends (`grp.UUID.ToString()`) and the encoding
/// the engine sniffs to the pin's `TYPE_KEY`.
fn keys(uuids: &[Uuid]) -> SceneAnswer {
    SceneAnswer::Value(SceneValue::List(
        uuids
            .iter()
            .map(|uuid| ListValue::Text(uuid.hyphenated().to_string().into_bytes()))
            .collect(),
    ))
}

// ── The detach's later gates (Q478) ──────────────────────────────────────────

/// 4018-4022: a grant whose mask holds no `PERMISSION_ATTACH` hears the pin's
/// plain `ShoutError`, the one answer that tells this state from the three silent
/// ones below. The grant is the recording's `fresh` row — the zero granter and
/// the empty mask — and the group is worn anyway, through the door that reads no
/// mask, which is the state the recording's rig cannot produce. The shout's text
/// is the pin's own body under `ShoutError`'s `"Script error: "` prefix
/// (658-663), written out rather than built by `script_error_shout` so the test
/// does not compare the handler to itself. The zero granter also pins the order:
/// 4018 runs ahead of 4024, so a port that read the granter first would answer
/// this case the silence the next case carries.
#[test]
fn the_detach_shouts_when_the_grant_holds_no_attach_permission() {
    let (mut scene, parts, _roots) = worn(vec![(
        FIRST_GROUP,
        script_group(FIRST_GROUP, Uuid::nil(), 0),
    )]);
    assert_eq!(
        scene.scene_detach_from_avatar(&fixture_detach_call(parts[0])),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 0,
            shout: Some(
                "Script error: llDetachFromAvatar: PERMISSION_ATTACH not granted.".to_owned()
            ),
        },
        "4018-4022 shouts for a mask without PERMISSION_ATTACH"
    );
}

/// 4016-4017: a call that names no item — the rezzed drive's shape, which
/// `SceneCall`'s own `item` documents — answers the pin's null item and its
/// silent return. The group is worn and its grant is the owner's with the permission, so
/// every other gate this file drives would pass, and the null row is the only
/// thing between the call and 4029 — which now detaches, so the case reads the
/// group as still worn and a port that dropped the gate reddens.
#[test]
fn the_detach_is_silent_for_a_call_that_names_no_item() {
    let (mut scene, parts, roots) = worn(vec![(
        FIRST_GROUP,
        script_group(FIRST_GROUP, wearer(), ATTACH_PERM),
    )]);
    assert_eq!(
        scene.scene_detach_from_avatar(&detach_call(parts[0], None)),
        SceneAnswer::Value(SceneValue::Void),
        "4016-4017 answers nothing for the pin's null item"
    );
    assert!(
        scene.objects.is_attachment(roots[0]),
        "and the null row lifts nothing ahead of 4029"
    );
}

/// 4023-4024: a grant the owner did not make answers the pin's silent return. The
/// grant is the recording's `other-granter` row — the second agent with 32 — and
/// the group is worn, so the call passes 4014-4017 and reaches 4024. Since the
/// tail now calls Q571h's inventory form, this case is a mutation witness and
/// not only a characterization pin: dropping the comparison would let the call
/// run to the tail and lift the group the assertion reads as still worn.
#[test]
fn the_detach_is_silent_for_a_granter_who_is_not_the_owner() {
    let (mut scene, parts, roots) = worn(vec![(
        FIRST_GROUP,
        script_group(FIRST_GROUP, Uuid::from_u128(NON_OWNER), ATTACH_PERM),
    )]);
    assert_eq!(
        scene.scene_detach_from_avatar(&fixture_detach_call(parts[0])),
        SceneAnswer::Value(SceneValue::Void),
        "4023-4024 answers nothing for a granter who is not the owner"
    );
    assert!(
        scene.objects.is_attachment(roots[0]),
        "and the gate ahead of 4029 lifts nothing"
    );
}

/// 4027-4028: a worn group whose wearer the region does not hold answers the
/// pin's silent return. The departure door no longer produces the state:
/// Q571h's landing runs the pin's `DeRezAttachments` (`Scene.cs` 4083) at
/// `Request::Remove`, so the group leaves with the wearer and nothing is
/// marked. What remains is the state the pin's own null check at 4028
/// defends — a group the presence-side lists no longer name while the
/// registry still marks it worn, which is what `OnScriptStopped`'s read
/// (`AttachmentsModule.cs` 305-306) reads the same way — so the case builds
/// it directly: the wearer's presence leaves the map with its list, and no
/// other door runs. The mark is asserted before and after, so the case is the
/// state and not a group never worn.
#[test]
fn the_detach_is_silent_for_a_worn_group_whose_wearer_is_gone() {
    let (mut scene, parts, roots) = worn(vec![(
        FIRST_GROUP,
        script_group(FIRST_GROUP, wearer(), ATTACH_PERM),
    )]);
    let root = roots[0];
    assert_eq!(
        scene.wearer_of(root),
        Some(wearer()),
        "the fixture wears the group before it takes the wearer"
    );
    scene.presences.remove(&wearer());
    assert!(
        scene.objects.is_attachment(root),
        "taking the wearer lifts nothing, so the group is still marked worn"
    );
    assert_eq!(scene.wearer_of(root), None, "and no presence holds it");
    assert_eq!(
        scene.scene_detach_from_avatar(&fixture_detach_call(parts[0])),
        SceneAnswer::Value(SceneValue::Void),
        "4027-4028 answers nothing for a wearer the region does not hold"
    );
    assert!(
        scene.objects.is_attachment(root),
        "and the refusal lifts nothing"
    );
}

/// 4029's tail: a grant the owner made with the permission, a group worn and a
/// wearer present — every gate passed — calls Q571h's
/// `detach_single_attachment_to_inv` (`scene_attachment_save.rs`, landed by
/// this row's merge of origin/main) with the wearer and the group's root, and
/// answers the pin's void. The group leaves the way the inventory form takes
/// it: off the wearer's list and out of the scene, which is what separates
/// this tail from the three silences above — a port that kept the group worn
/// would fail here, and one that answered anything but the void would fail
/// the answer. The fixture's group came from the inventory (`worn_item()`),
/// so the method takes its save branch and posts the inventory save; the gate
/// scene wires no save worker, and the post drops with the warning
/// `post_attachment_save` records for that shape.
#[test]
fn the_detach_answers_the_pins_void_and_the_group_leaves_the_wearer() {
    let (mut scene, parts, roots) = worn(vec![(
        FIRST_GROUP,
        script_group(FIRST_GROUP, wearer(), ATTACH_PERM),
    )]);
    let root = roots[0];
    assert_eq!(
        scene.scene_detach_from_avatar(&fixture_detach_call(parts[0])),
        SceneAnswer::Value(SceneValue::Void),
        "4029's tail answers the pin's void"
    );
    assert_eq!(
        scene.wearer_of(root),
        None,
        "the inventory form lifts the group off the wearer's list"
    );
    assert!(
        scene.objects.view(root).is_none(),
        "and the scene deletes the group"
    );
    assert!(
        !scene.objects.is_attachment(root),
        "the attachment registry has retired it"
    );
}

// ── The options form's positive result (Q478) ────────────────────────────────

/// 10359's second clause, positively: two groups worn at Chest, one append bit
/// apart, and `[FILTER_INCLUDE, chest]` returns both keys in the order they were
/// worn. No recorded section holds an entry — `lfo` and `lf3` name points nobody
/// is worn at and `h4` names the HUD's private point — so replacing the clause
/// with `false` passes all of them, which is the review's finding. The order is
/// the pin's own: 10356-10360 walks `sp.GetAttachments()`, the presence list the seat
/// appended to.
#[test]
fn the_options_form_lists_the_groups_at_the_named_point_in_wear_order() {
    let (scene, _parts, roots) = worn(vec![
        (FIRST_GROUP, attach_group(FIRST_GROUP, worn_item())),
        (SECOND_GROUP, attach_group(SECOND_GROUP, worn_item())),
    ]);
    assert_eq!(scene.attachments_count(wearer()), 2, "both groups are worn");
    let uuids = [root_uuid(&scene, roots[0]), root_uuid(&scene, roots[1])];
    assert_eq!(
        scene.scene_get_attached_list_filtered_list(&options_call(
            wearer(),
            vec![ListValue::Int(1), ListValue::Int(CHEST as i32)]
        )),
        keys(&uuids),
        "10359's second clause admits the groups at the named point, in wear order"
    );
}

/// The other half of the same disjunction: an options list naming a point nobody
/// is worn at lists nothing, so a port that dropped `points.Contains` — the
/// clause the review's mutation replaces with `false` from the other side — fails
/// here while passing the recording. LHand is the recording's own other point
/// (`lf3` names it) and the fixture never wears at it.
#[test]
fn the_options_form_lists_nothing_for_a_point_nobody_is_worn_at() {
    let (scene, _parts, _roots) = worn(vec![(FIRST_GROUP, attach_group(FIRST_GROUP, worn_item()))]);
    assert_eq!(
        scene.scene_get_attached_list_filtered_list(&options_call(
            wearer(),
            vec![ListValue::Int(1), ListValue::Int(LHAND as i32)]
        )),
        keys(&[]),
        "10359's second clause drops the group at another point"
    );
}

/// 10351-10353's key test: a pair whose first entry is not the integer 1 adds no
/// point, so the set stays empty and 10359's first disjunct lists every public
/// group. The recording cannot carry this either — all three of its option lists
/// lead with 1 — and a port that took the pair's second entry whatever the first
/// was lists nothing here and passes all of them.
#[test]
fn the_options_form_lists_every_public_group_when_no_pair_names_a_point() {
    let (scene, _parts, roots) = worn(vec![
        (FIRST_GROUP, attach_group(FIRST_GROUP, worn_item())),
        (SECOND_GROUP, attach_group(SECOND_GROUP, worn_item())),
    ]);
    assert_eq!(
        scene.scene_get_attached_list_filtered_list(&options_call(
            wearer(),
            vec![ListValue::Int(2), ListValue::Int(CHEST as i32)]
        )),
        keys(&[root_uuid(&scene, roots[0]), root_uuid(&scene, roots[1])]),
        "10351-10353 skips a pair whose key is not FilterInclude, so the set is empty"
    );
}

// ── The two attach forms (Q478) ──────────────────────────────────────────────

/// 3932's `(uint)attach_point` against 632's mask. The argument is an `i32` and
/// the door takes a byte, so the question is which value 632 sees: a narrowing
/// keeps the low eight bits and 632 keeps the low seven of them, so the two
/// agree for every argument the LSL door can carry, and 129 reaches the bound as
/// 1 — Chest, under `LastValid` — and wears, exactly as the pin's own 129 does.
/// A review reading took the narrowing for a divergence and this case is the
/// measurement that answers it: the mask runs inside `resolve_point` ahead of
/// 671-675's bound and not after it, so no argument lands where the packet
/// door's own mask at 1486 would not have. The wear is the witness and not the
/// answer, because 3932 ignores what the door returns.
#[test]
fn the_attach_point_reaches_the_mask_the_way_the_pins_does() {
    let (mut scene, _feed, _save) =
        attach_scene(vec![script_group(FIRST_GROUP, wearer(), ATTACH_PERM)]);
    let part = Uuid::from_u128(FIRST_GROUP);
    let root = root_of_uuid(&scene, part);
    assert!(
        !scene.objects.is_attachment(root),
        "the group starts unworn, so 3925's gate is not what wears it"
    );
    assert_eq!(
        scene.scene_attach_to_avatar(&attach_form_call(SCENE_ATTACH_TO_AVATAR, part, 129)),
        SceneAnswer::Value(SceneValue::Void),
        "3932 answers the pin's ignored value"
    );
    assert!(
        scene.objects.is_attachment(root),
        "129 masks to 1 at 632 and wears, as the pin's own 129 does"
    );
    assert_eq!(
        scene.objects.attachment_point(root),
        CHEST,
        "and it lands on the point the mask left, not on the argument"
    );
}

/// The same walk from the other side. 200 is inside a byte, so no narrowing can
/// decide it: 632 leaves 72, which is above `LastValid` and 671-675 refuses, and
/// the pin refuses the same 72. The case pins the mask and the bound together,
/// and with the wear above it brackets 632 from both sides.
///
/// It takes `bound_guard` as well. The refusal it causes reports
/// `region.attachment-point`, and the case in `attach.rs` that reads that id's
/// delta would otherwise count it as a second hit; `attach.rs` documents the
/// guard and names this case beside the replay's `granted` section, the other
/// place Q478 drives the id.
#[test]
fn the_attach_point_above_the_bound_is_refused_after_the_mask() {
    let _guard = bound_guard();
    let (mut scene, _feed, _save) =
        attach_scene(vec![script_group(FIRST_GROUP, wearer(), ATTACH_PERM)]);
    let part = Uuid::from_u128(FIRST_GROUP);
    let root = root_of_uuid(&scene, part);
    assert_eq!(
        scene.scene_attach_to_avatar(&attach_form_call(SCENE_ATTACH_TO_AVATAR, part, 200)),
        SceneAnswer::Value(SceneValue::Void),
        "the refusal is the module's own and 3932 ignores it either way"
    );
    assert!(
        !scene.objects.is_attachment(root),
        "632 leaves 72, above LastValid, so 671-675 refuses and nothing is worn"
    );
}

/// 3962-3966: the temp form's non-owner leg, the loudest answer the row adds and
/// the one no recorded section reaches — every battery's group is worn by its own
/// owner and `attach_replay.rs` says so outright, so deleting the leg left the
/// whole suite green. A grant the second agent made with the permission, that
/// agent present and not a child agent, and a group whose owner is someone else:
/// the pin asks `GiveToTempWearer` (3977-4010), whose one false cause is the
/// missing transfer right at 3979, and this fixture's group carries none — its
/// blank `base_mask` masks the transfer bit `from_parts` forces onto the empty
/// owner masks out of the effective owner perms, so the gate reads false. The
/// wearer hears the pin's own `ScriptShoutError` text with the throttle's 15 ms
/// (269-273) and nothing changes. The text is written out from the pin and not
/// built by `script_error_shout`, so a paraphrase fails here, and the group is
/// asserted unworn after, so a port that shouted and then wore would fail too.
#[test]
fn the_temp_form_refuses_a_wearer_without_the_transfer_right() {
    let granter = Uuid::from_u128(NON_OWNER);
    let (mut scene, _feed, _save) =
        attach_scene(vec![script_group(FIRST_GROUP, granter, ATTACH_PERM)]);
    // 3959-3960 reads the granter's presence, so the leg is unreachable without
    // one, and a child agent answers the same silence: the seat is the one
    // `frame/tests/detach.rs` gives its own second agent.
    scene.presences.insert(
        granter,
        Avatar::new(granter, pose_at([64.0, 64.0, 25.0]), false, serials()),
    );
    let part = Uuid::from_u128(FIRST_GROUP);
    let root = root_of_uuid(&scene, part);
    assert!(
        !scene.objects.is_attachment(root),
        "3956 refuses a group already worn, so the case starts unworn"
    );
    assert_eq!(
        scene.scene_attach_to_avatar_temp(&attach_form_call(
            SCENE_ATTACH_TO_AVATAR_TEMP,
            part,
            CHEST as i32
        )),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 15,
            shout: Some("Script error: llAttachToAvatarTemp: No permission to transfer".to_owned()),
        },
        "3962-3966 refuses a wearer who is not the owner, and says so"
    );
    assert!(
        !scene.objects.is_attachment(root),
        "and the refusal wears nothing"
    );
}

/// 3962-3966's other branch: the same leg with the transfer right set, and the
/// pin's success path end to end — `GiveToTempWearer`'s store half
/// (`give_to_temp_wearer`, `stored_scene.rs`) commits, the handler posts the
/// `Changed.OWNER` event per part and offers the root's properties and full
/// update, and the leg falls through to the door (3968), so the group is worn
/// at the point the call names. The fixture's root carries the transfer bit on
/// its `base_mask`, the one word `from_parts` needs to leave the bit in the
/// effective owner perms, and its click action is set: `GiveToTempWearer`
/// resets the sale type and price (4004-4005) and leaves the click action,
/// where the buy's reset zeroes it (148-150), so a port that reused the buy's
/// commit fails the click-action assertion here. The grant zeroing (3992-3997
/// and `ChangeInventoryOwner`'s) is witnessed by the fixture's own script row,
/// whose grant the transfer must leave zeroed, and the item-owner move by the
/// propagate default. The `Changed.OWNER` posts are not observable here: the
/// gate scene runs no script thread and `post_part_changed` answers nothing
/// without one (D39), so the event's witness is the state beside it.
#[test]
fn the_temp_form_transfers_the_group_to_a_wearer_with_the_transfer_right() {
    let granter = Uuid::from_u128(NON_OWNER);
    let mut group = script_group(FIRST_GROUP, granter, ATTACH_PERM);
    // 3979's bit: with it in `base_mask`, `from_parts` leaves the forced
    // transfer in the effective owner perms and the gate reads true.
    group.parts[0].base_mask |= ferroan_types::PERM_TRANSFER;
    // The buy's reset zeroes this and `GiveToTempWearer`'s does not
    // (4004-4005 against 148-150), so the case tells the two commits apart.
    group.parts[0].click_action = 3;
    let (mut scene, _feed, _save) = attach_scene(vec![group]);
    // 3959-3960 reads the granter's presence, as the refusal case above seats.
    scene.presences.insert(
        granter,
        Avatar::new(granter, pose_at([64.0, 64.0, 25.0]), false, serials()),
    );
    let part = Uuid::from_u128(FIRST_GROUP);
    let root = root_of_uuid(&scene, part);
    assert_eq!(
        scene.scene_attach_to_avatar_temp(&attach_form_call(
            SCENE_ATTACH_TO_AVATAR_TEMP,
            part,
            CHEST as i32
        )),
        SceneAnswer::Value(SceneValue::Void),
        "3962-3966's success path answers the pin's void: the transfer ran, \
         the door ran and 3968 ignores its answer"
    );
    let root_part = scene.objects.parts_of(root).unwrap().0;
    assert_eq!(root_part.owner_id, granter, "3981 moved the owner");
    assert_eq!(
        root_part.group_id,
        Uuid::nil(),
        "with the packet-less group"
    );
    let script = root_part
        .items
        .iter()
        .find(|item| item.item_id == Uuid::from_u128(GATES_SCRIPT_ITEM))
        .expect("the fixture's script row");
    assert_eq!(
        (script.perms_granter, script.perms_mask),
        (Uuid::nil(), 0),
        "the transfer zeroed the grant (3992-3997 and ChangeInventoryOwner's)"
    );
    assert_eq!(
        script.owner_id, granter,
        "the contents followed with the owner (3987)"
    );
    assert_eq!(
        (root_part.sale_type, root_part.sale_price),
        (crate::buy::SALE_TYPE_NOT, 10),
        "4004-4005 reset the sale"
    );
    assert_eq!(root_part.click_action, 3, "and left the click action");
    assert!(
        scene.objects.is_attachment(root),
        "3968 then wore the group"
    );
    assert_eq!(
        scene.wearer_of(root),
        Some(granter),
        "on the wearer's own list"
    );
}
