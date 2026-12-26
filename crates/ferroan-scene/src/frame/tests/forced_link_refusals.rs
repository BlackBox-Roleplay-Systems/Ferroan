// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q541 (P4.G21.2) — the refusals a forced link call produces, proved on the
//! frame rather than recorded.
//!
//! The row's claim is that "a forced call skips the script-permission question
//! and nothing else". The gate half of that claim — the master switch, the
//! threat level and the shipped estate line — cannot be proved here at all, and
//! is not tried: a recording cannot produce a `PERMISSION_CHANGE_LINKS` refusal
//! from a forced call because there is no mask to refuse, so the gate refusals
//! live in the oracle's `shipped`, `switch-off` and `threat` sections
//! (`fixtures/script-oracle/forced-link.txt`) and the permission ones live here,
//! and the two are kept apart for that reason. What is proved below is the other
//! half: which checks [`Scene::create_link_core`] and
//! [`Scene::break_link_core`] still run after their gate, and that every one of
//! their refusals is silent and changes nothing.
//!
//! Each of the three writes is driven beside its `ll` twin over the same
//! layout, and that is the only way the skip can be witnessed at all: a forced
//! call leaves no trace of the permission question it skipped, so the `ll`
//! refusal over the same scene is the witness. Every layout here carries an
//! item whose grant has no `PERMISSION_CHANGE_LINKS` bit, which is the pin's
//! own test's `PermsMask = 0`, and the pin recorded all three refusals at
//! `fixtures/script-oracle/link-unlink.txt` 44-61, 146-163 and 194-211; the
//! two break controls pin the recording's own error text.
//!
//! The last case is not a refusal but a read answer no recorded case reaches:
//! `osGetLinkNumber`'s minimum-keeping arm needs two parts under one name, and
//! every prim the recording builds carries a distinct one. It sits here for the
//! same reason the gate refusals do — the recording cannot carry it — and its
//! expectation is the pin's C# at 6899-6906 rather than a fixture.
//!
//! The pin's bodies are `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10
//! `7dbaf74dd6`: the three writes at 12631-12635, 12638-12642 and 12645-12649,
//! and the three cores they open — `CreateLinkCore` 6847-6878 whose doc at
//! 6839-6846 names it as the door both `llCreateLink` and `osForceCreateLink`
//! take, `BreakLinkCore` 6899-6955 whose doc at 6898 names the door
//! `osForceBreakLink` takes, and `BreakAllLinksCore` 6985-7000. The checks the
//! forced bodies skip are `llCreateLink`'s mask gate 6806-6812, granter gate
//! 6815-6819 and two edit checks 6825-6833, `llBreakLink`'s mask gate
//! 6888-6893 and `llBreakAllLinks`'s 6970-6974 with its granter gate
//! 6975-6979. The pin's own executable statement that the skip is the pin's and
//! not an approximation is `Tests/InWorldz.Phlox.Tests/NumbersFormattingTests.cs`
//! 31 with `ForceBreakAllLinksNeedsNoChangeLinksPermission` 434-442, which sets
//! `r.Self.PermsMask = 0` and asserts `PrimCount == 1` over
//! `Assert.Empty(r.Errors)`.
//!
//! The structure read-back is the whole witness for the breaks, and that is a
//! fact about the handler and not about this file: `Scene::run_lsl_delink`
//! (frame.rs 24228-24257) answers `SceneValue::Void` on the empty plan and on
//! the committed one alike, so a refused break and a successful break carry the
//! same answer and only the structure tells them apart.

use super::*;

/// The owner both objects carry unless a case takes it away — the agent every
/// script oracle set's items are granted by (`tools/script-oracle/Program.cs`
/// 33), and the one the pin's owner check at 6857 compares against.
fn fl_owner() -> Uuid {
    Uuid::from_u128(0x2222)
}

/// The part the calling script sits in, and the `ll` and forced calls' host.
fn fl_caller() -> Uuid {
    Uuid::from_u128(0x5410_0001)
}

/// The part a create names as its target.
fn fl_target() -> Uuid {
    Uuid::from_u128(0x5410_0002)
}

/// The calling script's inventory item.
fn fl_item() -> Uuid {
    Uuid::from_u128(0x541_0101)
}

/// One part. `grant` is the owner's permission grant on the item, `None` being
/// the fresh item the three no-permission sections of
/// `frame/tests/link_unlink_replay.rs` run over; `link_num` is the part's place
/// in its group, a solo's root numbering 0 and a linked set's root 1 with its
/// children 2 up.
fn fl_part(
    uuid: Uuid,
    owner: Uuid,
    owner_mask: u32,
    link_num: i32,
    grant: Option<i32>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.name = "Q541".to_owned();
    part.owner_id = owner;
    part.owner_mask = owner_mask;
    // A stored part carries its base mask off its own row (`objects.rs` 1028,
    // written back out at `xml.rs` 443) and `blank_part()` leaves it at zero
    // (`xml_read.rs` 1049), so the parts below install the value a rezzed root
    // carries (`script_rez.rs` 1867). Every write this file drives commits
    // through `commit_parts`, which reads it: `LinksetPermissions::from_parts`
    // clamps the effective owner mask by `(root.base_mask & PERM_ALL_EFFECTIVE)
    // | PERM_MOVE` (`client_flags.rs` 137), so a zero would hand the committed
    // part `PERM_MOVE` alone.
    part.base_mask = ferroan_types::PERM_ALL_EFFECTIVE;
    part.link_num = link_num;
    if let Some(mask) = grant {
        let mut row = crate::xml::blank_item(1);
        row.item_id = fl_item();
        row.inv_type = INV_TYPE_LSL;
        row.asset_type = ASSET_TYPE_LSL_TEXT;
        row.running = true;
        row.perms_granter = owner;
        row.perms_mask = mask;
        part.items.push(row);
    }
    part
}

fn fl_group(parts: Vec<ObjectPart>) -> ObjectGroup {
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// A frame over `groups`, with the edit mode the pin answers where no
/// permissions module is registered. `NoModule` answers true before any rule
/// (docs/found/Q507.md), so the scene cannot be the refuser in any case below
/// and every silence is the handler's own. A forced call runs no edit check at
/// all, so for the three writes the mode is not even reachable; it is set the
/// same way throughout so the `ll` control in the first test is compared against
/// a scene whose only remaining refusals are the mask and granter gates.
fn fl_frame(groups: Vec<ObjectGroup>) -> TerrainFrame {
    let frame = TerrainFrame::with_objects(None, Arc::new(groups), None)
        .expect("the frame opens over the parts");
    frame
        .set_edit_permissions(PermissionMode::NoModule)
        .expect("the mode is set")
        .blocking_wait()
        .expect("the mode lands");
    frame
}

/// Two solos over the two owner masks, the caller's item carrying `grant` and
/// the target owned by `target_owner`.
fn fl_solos(
    caller_mask: u32,
    target_mask: u32,
    grant: Option<i32>,
    target_owner: Uuid,
) -> TerrainFrame {
    let owner = fl_owner();
    let caller_part = fl_part(fl_caller(), owner, caller_mask, 0, grant);
    let target_part = fl_part(fl_target(), target_owner, target_mask, 0, None);
    fl_frame(vec![
        fl_group(vec![caller_part]),
        fl_group(vec![target_part]),
    ])
}

/// One linkset of two: the caller the root at 1 and the target its child at 2.
fn fl_linked(caller_mask: u32, target_mask: u32, grant: Option<i32>) -> TerrainFrame {
    let owner = fl_owner();
    let caller_part = fl_part(fl_caller(), owner, caller_mask, 1, grant);
    let target_part = fl_part(fl_target(), owner, target_mask, 2, None);
    fl_frame(vec![fl_group(vec![caller_part, target_part])])
}

/// One linkset of three: the caller the root at 1, the target its child at 2
/// and `fl_third()` its grandchild at 3, each carrying `names[i]` where every
/// other layout here carries the one default name. Two of the three may be the
/// same name, which is the case the link number's minimum-keeping arm needs.
fn fl_third() -> Uuid {
    Uuid::from_u128(0x5410_0003)
}

fn fl_named(
    caller_mask: u32,
    target_mask: u32,
    grant: Option<i32>,
    names: [&str; 3],
) -> TerrainFrame {
    let owner = fl_owner();
    let mut parts = vec![
        fl_part(fl_caller(), owner, caller_mask, 1, grant),
        fl_part(fl_target(), owner, target_mask, 2, None),
        fl_part(fl_third(), owner, target_mask, 3, None),
    ];
    for (part, name) in parts.iter_mut().zip(names) {
        part.name = (*name).to_owned();
    }
    fl_frame(vec![fl_group(parts)])
}

/// The three fields the structure read-back reports for each of `uuids`: the
/// part's uuid, its link number and its root's uuid. A solo reads
/// `(uuid, 0, uuid)` and a child of the caller reads `(uuid, 2, caller)`.
fn fl_structure(frame: &TerrainFrame, uuids: &[Uuid]) -> Vec<(Uuid, i32, Uuid)> {
    uuids
        .iter()
        .map(|uuid| {
            let part = frame
                .objects
                .local_id_of_uuid(*uuid)
                .unwrap_or_else(|| panic!("no live part carries {uuid}"));
            let num = frame
                .objects
                .part_link_num(part)
                .unwrap_or_else(|| panic!("the part {uuid} has no link number"));
            let root = frame
                .objects
                .root_local(part)
                .unwrap_or_else(|| panic!("the part {uuid} has no root"));
            let root_uuid = frame
                .objects
                .part_uuid(root)
                .unwrap_or_else(|| panic!("the root of {uuid} has no uuid"));
            (*uuid, num, root_uuid)
        })
        .collect()
}

/// One scene call through the bridge's own request shape, answered by the frame
/// thread. The nil session is the form the sibling scene-call tests hold for a
/// handler that never reads the call's session (Q510).
fn fl_call(
    frame: &TerrainFrame,
    caller: Uuid,
    func: i32,
    texts: Vec<Vec<u8>>,
    ints: Vec<i32>,
) -> SceneAnswer {
    let local = frame
        .objects
        .local_id_of_uuid(caller)
        .expect("the frame holds the caller");
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: ferroan_scripting::SceneCall {
                func,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner: ferroan_scripting::SceneOwner::Local(u64::from(local)),
                item: Some(fl_item()),
                args: ferroan_scripting::SceneArgs {
                    texts,
                    ints,
                    ..Default::default()
                },
            },
            reply: tx,
        })
        .expect("the call is posted");
    rx.recv_timeout(std::time::Duration::from_secs(20))
        .expect("the frame answered")
}

/// The refusal's own answer shape — no error text and no pause, which is what
/// 6844-6845 owes a forced caller — and the linkset the refusal leaves behind.
/// `expected` is a parameter because a refusal is silent over whatever scene it
/// arrived at: two solos stay two solos and a linked pair stays a linked pair.
fn fl_refused(
    answer: SceneAnswer,
    structure: Vec<(Uuid, i32, Uuid)>,
    expected: Vec<(Uuid, i32, Uuid)>,
    why: &str,
) {
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the refusal carries no error and no sleep: {why}"
    );
    assert_eq!(structure, expected, "the refusal changed nothing: {why}");
}

/// `osForceCreateLink` skips the script-permission question: the item's grant
/// carries no `PERMISSION_CHANGE_LINKS` bit in any case below, which is the
/// pin's own test's `PermsMask = 0`, and the forced call links anyway.
///
/// The control is the `ll` twin over the same two solos with the same fresh
/// item, which refuses at the mask gate (6806-6812) and links nothing, and the
/// pin recorded that over this very layout at
/// `fixtures/script-oracle/link-unlink.txt` 44-61 — the call at 50, the shout
/// at 59 and both parts still solos at 60-61, which is the structure asserted
/// below. Q507's replay drives that section; Q507's frame test at
/// frame.rs 38518-38688 is the *edit* gate's witness and names itself as such
/// at 38512-38514, so the structure is what this case compares on and the two
/// calls are measured against a scene that really did refuse. The forced call
/// then answers the success the pin's body owes: `CreateLinkCore`'s own
/// `ScriptSleep(1000)` at 6876 and no shout, because 12634 calls the core as a
/// statement and drops the string it returns.
#[test]
fn a_forced_create_skips_the_grant_the_ll_call_needs() {
    let owner = fl_owner();
    let caller = fl_caller();
    let target = fl_target();
    let both = ferroan_types::PERM_ALL_AND_EXPORT;

    let refused = fl_solos(both, both, Some(0), owner);
    fl_call(
        &refused,
        caller,
        SCENE_CREATE_LINK,
        vec![target.to_string().into_bytes()],
        vec![1],
    );
    assert_eq!(
        fl_structure(&refused, &[caller, target]),
        vec![(caller, 0, caller), (target, 0, target)],
        "the ll call whose grant carries no bit links nothing (6806-6812), so the \
         forced case below is compared against a scene that really did refuse"
    );

    let frame = fl_solos(both, both, Some(0), owner);
    let answer = fl_call(
        &frame,
        caller,
        SCENE_OS_FORCE_CREATE_LINK,
        vec![target.to_string().into_bytes()],
        vec![1],
    );
    assert_eq!(
        answer,
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: None,
        },
        "the forced create owes the core's own second and no shout (6876, 6844-6845)"
    );
    assert_eq!(
        fl_structure(&frame, &[caller, target]),
        vec![(caller, 1, caller), (target, 2, caller)],
        "the target is taken into the caller's group at link 2 with no grant bit"
    );
}

/// The two checks `CreateLinkCore` keeps and the forced body cannot skip: the
/// shared owner and both roots' modify bit (6857-6860), and the
/// already-one-linkset no-op (6865). Each refusal is silent and links nothing,
/// and the pin's 12634 has no text to shout in any of the three.
#[test]
fn a_forced_create_keeps_the_owner_and_both_roots_modify_checks() {
    let owner = fl_owner();
    let caller = fl_caller();
    let target = fl_target();
    let both = ferroan_types::PERM_ALL_AND_EXPORT;
    let no_modify = ferroan_types::PERM_ALL_AND_EXPORT_NO_MOD;
    let other = Uuid::from_u128(0x5410_0009);

    // The caller's own root refuses (6857-6860's modify bit read off each root).
    let frame = fl_solos(no_modify, both, Some(0), owner);
    fl_refused(
        fl_call(
            &frame,
            caller,
            SCENE_OS_FORCE_CREATE_LINK,
            vec![target.to_string().into_bytes()],
            vec![1],
        ),
        fl_structure(&frame, &[caller, target]),
        vec![(fl_caller(), 0, fl_caller()), (fl_target(), 0, fl_target())],
        "the script's own object is not modifiable by its owner",
    );

    // The target refuses, the caller's object editable, so this is the arm that
    // runs and not the one above.
    let frame = fl_solos(both, no_modify, Some(0), owner);
    fl_refused(
        fl_call(
            &frame,
            caller,
            SCENE_OS_FORCE_CREATE_LINK,
            vec![target.to_string().into_bytes()],
            vec![1],
        ),
        fl_structure(&frame, &[caller, target]),
        vec![(fl_caller(), 0, fl_caller()), (fl_target(), 0, fl_target())],
        "the target is not modifiable by its owner",
    );

    // The owner check: the target belongs to another agent, so the two roots do
    // not share an owner and 6857-6860 refuses before the modify bit is read.
    let frame = fl_solos(both, both, Some(0), other);
    fl_refused(
        fl_call(
            &frame,
            caller,
            SCENE_OS_FORCE_CREATE_LINK,
            vec![target.to_string().into_bytes()],
            vec![1],
        ),
        fl_structure(&frame, &[caller, target]),
        vec![(fl_caller(), 0, fl_caller()), (fl_target(), 0, fl_target())],
        "the target is owned by another agent",
    );

    // 6865: `if (group1 == group2) return null; // already in same linkset`.
    // The call is not a refusal with a reason but a no-op, and it answers the
    // bare void the core's null return becomes at 12634 — no sleep, because the
    // sleep at 6876 is past the return.
    let frame = fl_linked(both, both, Some(0));
    let answer = fl_call(
        &frame,
        caller,
        SCENE_OS_FORCE_CREATE_LINK,
        vec![target.to_string().into_bytes()],
        vec![1],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the already-linked case runs nothing and sleeps nothing (6865)"
    );
    assert_eq!(
        fl_structure(&frame, &[caller, target]),
        vec![(caller, 1, caller), (target, 2, caller)],
        "the linkset is untouched"
    );
}

/// `osForceBreakLink` skips `llBreakLink`'s mask gate (6888-6893) — and the pin
/// gives it no granter gate either, which `llCreateLink` and `llBreakAllLinks`
/// both carry — and then answers the link number with the core's own four
/// silences: the invalid numbers below `LINK_THIS` (6934), the three set shapes
/// (6938-6941), `LINK_THIS` (6942-6944) and the root (6950-6951).
///
/// The number a script ported from SL passes for `LINK_ROOT` is `0`, and Phlox
/// reads `0` as the root part through `GetLinkNumPart` (4194-4198, "unlike SL
/// 0 or 1 will mean root"), so the root refusal fires and the call is silent in
/// every linkset. Phlox's own `LINK_ROOT` is 1 (`SlConst.cs` 134-138) and that
/// is the number that delinks the children.
///
/// The first case is the control, and it is the half of the row's claim no
/// recording of a forced call can carry: a forced call leaves no trace of the
/// permission question it skipped, so the only witness that something was
/// skipped is the `ll` call refusing over the same layout. The pin recorded
/// that refusal at `fixtures/script-oracle/link-unlink.txt` 146-163 — the call
/// at 152, the shout at 161 and both parts still linked at 162-163 — and
/// Q507's replay drives that section, so the text pinned here is the
/// recording's own error line decoded and not a second spelling of it.
#[test]
fn a_forced_break_needs_no_grant_and_zero_is_silence() {
    let caller = fl_caller();
    let target = fl_target();
    let both = ferroan_types::PERM_ALL_AND_EXPORT;

    // The control: `llBreakLink` over the same pair with the same fresh item
    // refuses at the mask gate (6888-6893) and delinks nothing, so every
    // forced case below is compared against a scene that really did refuse.
    let refused = fl_linked(both, both, Some(0));
    assert_eq!(
        fl_call(&refused, caller, SCENE_BREAK_LINK, vec![], vec![2]),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: Some("Script error: llBreakLink: PERMISSION_CHANGE_LINKS not set".to_owned()),
        },
        "the ll break whose grant carries no bit refuses at the mask gate with \
         the pin's own second (6888-6893, link-unlink.txt 161)"
    );
    assert_eq!(
        fl_structure(&refused, &[caller, target]),
        vec![(caller, 1, caller), (target, 2, caller)],
        "the ll break delinks nothing (link-unlink.txt 162-163)"
    );

    // 0: the root part, which the core refuses to break this way (6951).
    let frame = fl_linked(both, both, Some(0));
    fl_refused(
        fl_call(&frame, caller, SCENE_OS_FORCE_BREAK_LINK, vec![], vec![0]),
        fl_structure(&frame, &[caller, target]),
        vec![(caller, 1, caller), (target, 2, caller)],
        "link number 0 resolves to the root, which 6951 refuses",
    );

    // -5 is below `LINK_THIS` (-4), so 6934 returns before a part is resolved.
    let frame = fl_linked(both, both, Some(0));
    fl_refused(
        fl_call(&frame, caller, SCENE_OS_FORCE_BREAK_LINK, vec![], vec![-5]),
        fl_structure(&frame, &[caller, target]),
        vec![(caller, 1, caller), (target, 2, caller)],
        "an invalid link number below LINK_THIS",
    );

    // 2 names the child, and runs over a grant that carries no bit.
    let frame = fl_linked(both, both, Some(0));
    let answer = fl_call(&frame, caller, SCENE_OS_FORCE_BREAK_LINK, vec![], vec![2]);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the break carries no pause of its own"
    );
    assert_eq!(
        fl_structure(&frame, &[caller, target]),
        vec![(caller, 0, caller), (target, 0, target)],
        "the child is delinked and both are solos again"
    );

    // Phlox's LINK_ROOT, 1: every child delinks, which over a two-part set is
    // the same result as naming the child.
    let frame = fl_linked(both, both, Some(0));
    fl_call(
        &frame,
        caller,
        SCENE_OS_FORCE_BREAK_LINK,
        vec![],
        vec![crate::frame::LINK_ROOT],
    );
    assert_eq!(
        fl_structure(&frame, &[caller, target]),
        vec![(caller, 0, caller), (target, 0, target)],
        "LINK_ROOT delinks every child (6904-6928)"
    );
}

/// `osForceBreakAllLinks` skips both of `llBreakAllLinks`'s gates — the mask
/// gate (6970-6974) and the granter gate (6975-6979) — which is the difference
/// the pin's own test states at `NumbersFormattingTests.cs` 31 and proves
/// executably at 434-442 with `PermsMask = 0`, `Assert.Empty(r.Errors)` and
/// `PrimCount == 1`. `BreakAllLinksCore`'s one guard is `PrimCount < 2` (6990),
/// so a solo runs nothing and answers the bare void.
///
/// The first case is the control for the reason the break's is, over the layout
/// the pin recorded `llBreakAllLinks()` refusing at:
/// `fixtures/script-oracle/link-unlink.txt` 194-211, the shout at 209 and both
/// parts still linked at 210-211. Its pause is left out of the assertion
/// because the frame's chat throttle sets it and the pin's body sets none.
#[test]
fn a_forced_break_all_needs_no_grant_and_a_solo_runs_nothing() {
    let caller = fl_caller();
    let target = fl_target();
    let both = ferroan_types::PERM_ALL_AND_EXPORT;

    // The control: `llBreakAllLinks` over the same pair with the same fresh
    // item refuses at its mask gate (6970-6974) and delinks nothing.
    let refused = fl_linked(both, both, Some(0));
    let (value, shout) = match fl_call(&refused, caller, SCENE_BREAK_ALL_LINKS, vec![], vec![]) {
        SceneAnswer::ValueDelayed {
            value,
            sleep_ms: _,
            shout,
        } => (value, shout),
        other => panic!("the ll break-all answers the mask gate's delayed void, got {other:?}"),
    };
    assert_eq!(value, SceneValue::Void, "the refusal carries no value");
    assert_eq!(
        shout.as_deref(),
        Some("Script error: llBreakAllLinks: PERMISSION_CHANGE_LINKS not set"),
        "the refusal carries the pin's own shout (6970-6974, link-unlink.txt \
         209); the pause is the frame's chat throttle and not the pin's, so it \
         is not pinned here"
    );
    assert_eq!(
        fl_structure(&refused, &[caller, target]),
        vec![(caller, 1, caller), (target, 2, caller)],
        "the ll break-all delinks nothing (link-unlink.txt 210-211)"
    );

    let frame = fl_linked(both, both, Some(0));
    let answer = fl_call(
        &frame,
        caller,
        SCENE_OS_FORCE_BREAK_ALL_LINKS,
        vec![],
        vec![],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the break-all carries no pause, no HasGroupChanged and no schedule"
    );
    assert_eq!(
        fl_structure(&frame, &[caller, target]),
        vec![(caller, 0, caller), (target, 0, target)],
        "every child is delinked with the event inside the loop (6995-6999)"
    );

    // 6990: a solo has nothing to break, and the guard is silent.
    let owner = fl_owner();
    let solo = fl_solos(both, both, Some(0), owner);
    let answer = fl_call(
        &solo,
        caller,
        SCENE_OS_FORCE_BREAK_ALL_LINKS,
        vec![],
        vec![],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "a solo answers the bare void"
    );
    assert_eq!(
        fl_structure(&solo, &[caller]),
        vec![(caller, 0, caller)],
        "the solo is untouched (6990)"
    );
}

/// `osGetLinkNumber` answers the **lowest** link number of every named part,
/// and this is the one branch of the read no recorded case reaches: every prim
/// `ForcedLink.cs` builds carries a distinct name, so the recording's seven
/// sections never put two parts under one name and the minimum-keeping arm is
/// the only place the pin's smaller-of-the-two rule lives. Three parts of one
/// linkset below carry two names, one of them twice, and the answer is the
/// smaller number rather than the last part's.
///
/// The expectation is the pin's C# and not a recording. `SceneObjectGroup.cs`
/// 6899-6906 keeps the smaller number when a name is already in the map (the
/// comparison at 6902-6903), and no test in `Tests/InWorldz.Phlox.Tests` gives
/// two parts one name and asks for a link number — `LinksetNameNumberBreakTests.cs`
/// 84-85 is the closest, at `p[0]` and `p[2]` under distinct names. The two
/// other answers are the pin's own: a name one part carries answers that part
/// (6910-6914) and a name no part holds and no sitter wears answers -1 (6934),
/// which `OsslReadOnlyTests.cs` 138 records as `"link=0|nolink=-1"`.
#[test]
fn the_link_number_answers_the_lowest_of_two_parts_that_share_a_name() {
    let caller = fl_caller();
    let target = fl_target();
    let third = fl_third();
    let both = ferroan_types::PERM_ALL_AND_EXPORT;

    let frame = fl_named(both, both, Some(0), ["Root", "Shared", "Shared"]);
    assert_eq!(
        fl_structure(&frame, &[caller, target, third]),
        vec![(caller, 1, caller), (target, 2, caller), (third, 3, caller)],
        "the three-part linkset the three answers below are read from"
    );
    assert_eq!(
        fl_call(
            &frame,
            caller,
            SCENE_OS_GET_LINK_NUMBER,
            vec![b"Shared".to_vec()],
            vec![]
        ),
        SceneAnswer::Value(SceneValue::Int(2)),
        "the name two parts carry answers the lower link number (6902-6903) \
         and not the last part's 3"
    );
    assert_eq!(
        fl_call(
            &frame,
            caller,
            SCENE_OS_GET_LINK_NUMBER,
            vec![b"Root".to_vec()],
            vec![]
        ),
        SceneAnswer::Value(SceneValue::Int(1)),
        "a name one part carries answers that part (6910-6914)"
    );
    assert_eq!(
        fl_call(
            &frame,
            caller,
            SCENE_OS_GET_LINK_NUMBER,
            vec![b"Nope".to_vec()],
            vec![]
        ),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "a name no part holds and no sitter wears answers -1 (6934)"
    );
}
