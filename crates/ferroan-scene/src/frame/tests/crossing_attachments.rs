// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q571i (P2.13f2) — the crossing pair's frame half: `CopyAttachments`'
//! sender (315–345) and receiver (347–397) at Pin10 `7dbaf74dd6`, over
//! `Scene.AddSceneObject`'s attachment branch (3264–3309) and
//! `IncomingAttechments`/`HandleIncomingAttachments`
//! (`Scene.cs` 3217–3230, `EntityTransferModule.cs` 3147–3172), whose
//! one-group-at-a-time loop is what lets a bad element be refused alone here.
//!
//! The sender writes the attach offset into the clone root's `GroupPosition`
//! (331–333), carries the store's changed mark as `modified` and sends the
//! script state empty (P4.22). The receiver deletes first (357), so a crossing
//! back replaces the dress and never doubles it, then per element: the owner
//! filter (371), the extra read (902), the state drop (905), the
//! `AddRestoredSceneObject` clamp for every shape but the attachment's
//! (`SceneGraph.cs` 303–347), the duplicate gate (`SceneGraph.cs` 452–465),
//! the per-element bound the pin does not check (D42), the temporary flag
//! (3266), the add with no client update (3268–3270), and the one attach door
//! (3292) whose success clears the flag for free (3295) and whose refusal
//! keeps it (3297).
//!
//! Every verdict below is a pin line, not a Ferroan round trip: the two-way
//! case at the foot of the file is the one exception the row's evidence names
//! — Ferroan to Ferroan — and even there the assertions read the sender's own
//! output against the receiver's own gate. The fixture comparison above it
//! reads the pin's own recording of both directions, case by case, and the
//! region's pack-slice test reads the wire half of the same recording. The
//! row's divergences are in
//! [docs/found/Q571i.md](../../../../../docs/found/Q571i.md).

use super::*;
use crate::terse::ViewerFeed;

/// The attach offset the fixture wears and the sender must write into the
/// clone root's `GroupPosition` (331–333). Distinct from any world placement,
/// as the fixture's own is; the write is witnessed where the two fields part
/// ways — `the_sender_carries_the_written_offset_not_the_stale_field` below.
const OFFSET: [f32; 3] = [1.5, -0.5, 2.25];

/// A position the pin's `UpdateGroupPosition` attachment branch
/// (`SceneObjectGroup.cs` 5861–5863) writes into `AttachedPos` alone,
/// parting the two fields the way that branch does — unlike `OFFSET`, which
/// the attach door (1147–1148) writes into both.
const RELOCATED: [f32; 3] = [7.25, -3.5, 1.0];

/// Chest, the point the fixture wears. `LastValid` admits it and the private
/// HUD range (31–38) does not, so the receiver's attach leaves no kill
/// packet behind.
const CHEST: u8 = 1;

/// The worn group's root uuid; its child is the next id.
const WORN: u128 = 0x571f_0000_0000_4000_8000_0000_0000_00a1;

/// The group's owner, which is also the avatar both scenes seat: a crossing
/// carries the same avatar to the next region, so the departing and arriving
/// sides of the two-way test below share one uuid.
fn wearer() -> Uuid {
    Uuid::from_u128(0x571f_0000_0000_4000_8000_0000_0000_0004)
}

fn other_agent(tail: u128) -> Uuid {
    Uuid::from_u128(0x571f_0000_0000_4000_8000_0000_0000_0000 | tail)
}

/// The item id a worn group carries, so the extra's `ExtraFromItemID` leg
/// (902) has a value to carry.
fn worn_item() -> Uuid {
    Uuid::from_u128(0x571f_0000_0000_4000_8000_0000_0000_00b1)
}

/// One arriving group: a two-prim box whose root already carries the shape
/// `IsAttachmentCheckFull` (3264) tests — pcode 9 with a state byte above
/// zero — the attach offset in both `GroupPosition` and `AttachedPos`, and
/// the extra's item id. `state` is the shape's point byte; zero makes the
/// group plain, which is test 9's fixture.
fn cross_group(tail: u128, owner: Uuid, state: u8) -> crate::ObjectGroup {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(tail);
    root.name = "Cross HUD".to_owned();
    root.owner_id = owner;
    root.group_position = OFFSET;
    root.attached_pos = OFFSET;
    root.shape.pcode = 9;
    root.shape.scale = [1.0, 1.0, 1.0];
    root.shape.state = state;
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(tail + 1);
    child.link_num = 1;
    child.shape.pcode = 9;
    child.shape.scale = [1.0, 1.0, 1.0];
    child.group_position = OFFSET;
    crate::ObjectGroup {
        from_item_id: worn_item(),
        rez_parameter: None,
        parts: vec![root, child],
    }
}

/// The module's resolved section, the two reads `Initialise` (64–76) makes,
/// as Q571c's rig installs it.
fn attach_config(
    enabled: bool,
    wear_replaces_all: bool,
) -> crate::attachments::AttachmentsModuleConfig {
    crate::attachments::AttachmentsModuleConfig {
        enabled,
        wear_replaces_all,
    }
}

/// Install a resolved section through the frame's own door and answer its
/// active state, as Q571c's rig does.
fn install_attach_module(
    scene: &mut Scene,
    config: crate::attachments::AttachmentsModuleConfig,
) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::AttachmentsConfig {
            config,
            inventory_access: true,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// A cull setting with the viewer cache off, as Q571c's is.
fn cross_interest() -> crate::culling::CullSettings {
    crate::culling::settings(false, false, 5000.0, 32.0)
}

/// One seated viewer with an open circuit, the shape the attach door's
/// `sp.LocalId` read (1144) takes the root's parent from.
fn seat_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at([64.0, 64.0, 25.0]), false, serials()),
    );
    let feed = Arc::new(ViewerFeed::with_objects(
        scene.board.clone(),
        Arc::clone(&scene.objects),
    ));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(true)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: "Dee".to_owned(),
            last_name: "Cross".to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    let (reply, done) = pending();
    assert!(answer(
        Request::Attach { agent, link, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let _ = done.blocking_wait().unwrap();
    feed
}

/// The departing side: the group admitted carrying the wear's end state —
/// the attach offset in `AttachedPos` and the Chest point byte in the root's
/// `Shape.State`, the two writes the wear path makes (`AttachmentsModule.cs`
/// 1147–1148 and `set_attachment`) — and seated on the presence list the
/// sender reads. The sender reads the presence list and the admitted store,
/// so neither the module nor a parcel is part of its rig.
fn worn_scene() -> (Scene, u32) {
    let mut scene = object_scene(vec![cross_group(WORN, wearer(), CHEST)], cross_interest());
    seat_viewer(&mut scene, wearer());
    let root = root_of_uuid(&scene, Uuid::from_u128(WORN));
    assert!(
        scene.add_attachment(wearer(), root, CHEST).is_some(),
        "the group seats at Chest"
    );
    (scene, root)
}

/// The arriving side: the module active, the wearer seated and the save
/// channel held open, as Q571c's attach scene is — the receiver's attach door
/// is the same one the wear tests drive.
fn receiver_scene() -> (Scene, tokio::sync::mpsc::Receiver<AppearanceSave>) {
    let mut scene = object_scene(vec![], cross_interest());
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(wearer(), 0)));
    let (save_tx, save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    seat_viewer(&mut scene, wearer());
    assert!(
        install_attach_module(&mut scene, attach_config(true, true)),
        "the module is active past the gate"
    );
    (scene, save_rx)
}

/// One element as the sender writes it: the group's own XML2, its extra and
/// the two marks. `modified` false and `state` empty are the sender's
/// defaults; a case that needs another value builds its own entry.
fn entry_of(group: &crate::ObjectGroup) -> CrossAttachment {
    CrossAttachment {
        sog: crate::to_xml2(group),
        extra: group.extra_to_xml_string(),
        modified: false,
        state: String::new(),
    }
}

/// A group's root local id, resolved through the scene rather than assumed,
/// as Q571c's does.
fn root_of_uuid(scene: &Scene, uuid: Uuid) -> u32 {
    scene
        .objects
        .root_of_uuid(uuid)
        .unwrap_or_else(|| panic!("the group {uuid} is not admitted"))
}

/// The root's live part, as every state read below takes it.
fn root_part(scene: &Scene, local_id: u32) -> Arc<crate::ObjectPart> {
    scene
        .objects
        .view(local_id)
        .map(|view| view.part)
        .unwrap_or_else(|| panic!("local id {local_id}"))
}

/// The `Complete` arm driven the way the region's scene-call bridge drives
/// it: the pose answers, then the attachments land.
fn complete_hop(
    scene: &mut Scene,
    agent: Uuid,
    position: [f32; 3],
    attachments: Vec<CrossAttachment>,
) {
    let mut hop = standing_return(position);
    hop.attachments = attachments;
    let (reply, landed) = pending();
    assert!(answer(
        Request::Complete { agent, hop, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let _pose = landed.blocking_wait().unwrap();
}

/// The `Departure` arm driven the way the circuit's hop task drives it.
fn departure_of(scene: &mut Scene, agent: Uuid) -> Option<Departure> {
    let (reply, said) = pending();
    assert!(answer(
        Request::Departure { agent, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    said.blocking_wait().unwrap()
}

// --- the sender (Q571i) -------------------------------------------------------

/// 331–333: the clone root's `GroupPosition` takes the attach offset, the
/// extra carries the item id (902's own leg on the sending side) and the
/// script state goes out empty (P4.22). The child rides along with its own
/// uuid, which is what lets the receiver hang it off the new root.
#[test]
fn the_sender_writes_the_attach_offset_into_the_clone_root() {
    let (scene, _root) = worn_scene();
    let attachments = scene.crossing_attachments(wearer());
    assert_eq!(attachments.len(), 1, "one worn group, one element");
    let entry = &attachments[0];
    let mut group = crate::from_xml2(&entry.sog).expect("the sog decodes");
    assert_eq!(group.parts.len(), 2, "the linkset rides whole");
    assert_eq!(group.parts[0].uuid, Uuid::from_u128(WORN));
    assert_eq!(
        group.parts[0].group_position, OFFSET,
        "331–333: the offset is what the clone's position holds"
    );
    assert_eq!(group.parts[0].attached_pos, OFFSET, "the offset rides too");
    assert_eq!(
        group.parts[0].shape.state, CHEST,
        "the wear's point byte rides the sog — the destination's resolve_point reads it back"
    );
    // The item id rides the extra, not the sog: the pin's `ToXml2Format`
    // (`SceneObjectSerializer.cs`) writes no `FromItemID` at all, and the
    // receiver's `ExtraFromXmlString` (902's twin) is the leg that puts it
    // back.
    assert_eq!(
        group.from_item_id,
        Uuid::nil(),
        "the sog alone carries none"
    );
    group.extra_from_xml_string(&entry.extra);
    assert_eq!(
        group.from_item_id,
        worn_item(),
        "the extra puts the item id back, {}",
        entry.extra
    );
    assert!(!entry.modified, "an unedited wear reports clean");
    assert!(
        entry.state.is_empty(),
        "P4.22: Ferroan holds no script state"
    );
}

/// The divergence the 333 write exists to answer — the state no sender rig
/// above reaches, because every healthy wear writes the attach door's two
/// fields (1147–1148) from one offset. The pin's `UpdateGroupPosition`
/// attachment branch (`SceneObjectGroup.cs` 5861–5863) sets `AttachedPos`
/// and leaves `GroupPosition` underneath, and Ferroan's twin
/// (`update_attachment_position`, Q571b) does the same; the client handlers
/// that drive it at the pin are P2.13c/d/e, so the door is test-driven here
/// exactly as Q571b drives it. A crossing-back is the shape that exposes it:
/// the dress lands through the `Complete` arm with the two fields equal, the
/// position write parts them, and the sender's clone (331–333 — "Attachment
/// module assumes that GroupPosition holds the offsets...!") must carry the
/// written offset out, not the field underneath. Without the write the
/// clone's position key answers the landing's placement, and no fixture
/// case catches it: the recording's harness writes the fixture offset
/// into both fields of every group that crosses (its own header says so),
/// so the sender-side position the replay compares answers the same value
/// with or without the write.
#[test]
fn the_sender_carries_the_written_offset_not_the_stale_field() {
    let (mut scene, _save_rx) = receiver_scene();
    let entry = entry_of(&cross_group(WORN, wearer(), CHEST));
    complete_hop(&mut scene, wearer(), [64.0, 64.0, 25.0], vec![entry]);
    let root = root_of_uuid(&scene, Uuid::from_u128(WORN));
    scene.update_attachment_position(root, RELOCATED);
    let part = root_part(&scene, root);
    assert_eq!(part.attached_pos, RELOCATED, "the 5863 write lands");
    assert_ne!(
        part.group_position, part.attached_pos,
        "the two fields part ways, as they do at the pin"
    );
    let attachments = scene.crossing_attachments(wearer());
    assert_eq!(attachments.len(), 1, "the moved dress is one element");
    let group = crate::from_xml2(&attachments[0].sog).expect("the sog decodes");
    assert_eq!(group.parts[0].uuid, Uuid::from_u128(WORN));
    assert_eq!(
        group.parts[0].group_position, RELOCATED,
        "331–333: the clone's position takes the written offset, not the field underneath"
    );
    assert_eq!(
        group.parts[0].attached_pos, RELOCATED,
        "the offset rides too"
    );
}

/// `modified` is the store's own changed mark, read at the snapshot
/// (`crossing_snapshot`), not recomputed from the wire: a worn group the
/// store marks dirty answers true.
#[test]
fn the_sender_reports_the_stores_changed_mark() {
    let (scene, root) = worn_scene();
    assert!(!scene.crossing_attachments(wearer())[0].modified);
    assert!(
        scene
            .objects
            .set_text(root, Some("Renamed".to_owned()), None),
        "the write the mark follows"
    );
    assert!(
        scene.crossing_attachments(wearer())[0].modified,
        "the store's dirty mark is the wire's `modified`"
    );
}

/// A presence that wears nothing answers an empty list, and the arm answers
/// it as a departure with empty attachments; a presence the frame has never
/// seen answers nothing at all, which is the arm's `None` and not a refusal.
#[test]
fn a_bare_presence_answers_the_departure_with_no_attachments() {
    let mut scene = object_scene(vec![], cross_interest());
    seat_viewer(&mut scene, wearer());
    assert!(scene.crossing_attachments(wearer()).is_empty());
    let departure = departure_of(&mut scene, wearer()).expect("the seated presence answers");
    assert!(
        departure.attachments.is_empty(),
        "the camera fields ride, the dress does not"
    );
    assert!(
        departure_of(&mut scene, other_agent(9)).is_none(),
        "an absent presence answers nothing"
    );
}

// --- the receiver (Q571i) -----------------------------------------------------

/// The landing itself, through the `Complete` arm the region's bridge drives:
/// the shaped group arrives, passes the gates, commits and goes through the
/// one door (3292). The success clears the temporary flag for free (3295's
/// `RemFlag`), gives the root the wearer's local id as its parent (1144),
/// hangs the child off the new root, and leaves the offset and the point
/// byte the wire carried.
#[test]
fn the_receiver_lands_the_worn_group_through_the_complete_arm() {
    let (mut scene, _save) = receiver_scene();
    complete_hop(
        &mut scene,
        wearer(),
        [64.0, 64.0, 25.0],
        vec![entry_of(&cross_group(WORN, wearer(), CHEST))],
    );
    assert_eq!(scene.attachments_count(wearer()), 1, "the group is worn");
    let root = root_of_uuid(&scene, Uuid::from_u128(WORN));
    assert!(scene.objects.is_attachment(root), "the group-side mark");
    assert_eq!(
        scene.objects.attachment_point(root),
        CHEST,
        "the point byte"
    );
    let part = root_part(&scene, root);
    assert_eq!(part.attached_pos, OFFSET, "the offset survives the ride");
    assert_eq!(
        part.parent_id,
        scene.viewers[&wearer()].local_id,
        "1144 gives the root the wearer's local id"
    );
    assert_eq!(
        part.flags & crate::prim_flags::TEMPORARY_ON_REZ,
        0,
        "3295's RemFlag lands for free with the seat"
    );
    // The child's own id, resolved through the group: `root_of_uuid` answers
    // the linkset's root for any member, so it cannot name the child.
    let (_, parts) = scene
        .objects
        .group_parts(root)
        .expect("the landed group's parts");
    let child = parts
        .iter()
        .map(|part| part.local_id)
        .find(|id| *id != root)
        .expect("the group's child");
    assert_eq!(
        root_part(&scene, child).parent_id,
        root,
        "the child hangs off the new root"
    );
}

/// 357's delete-first: the dress the presence already wears is removed
/// before the elements land, so a crossing back — the same uuid arriving
/// again — replaces it and never doubles it. The witness is the root's new
/// local id: a duplicate refusal would have left the old group in place, and
/// a double add would have answered two.
#[test]
fn a_crossing_back_replaces_the_dress_and_never_doubles_it() {
    let (mut scene, root) = worn_scene();
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(wearer(), 0)));
    let (save_tx, save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    assert!(
        install_attach_module(&mut scene, attach_config(true, true)),
        "the module is active past the gate"
    );
    let entry = entry_of(&cross_group(WORN, wearer(), CHEST));
    complete_hop(&mut scene, wearer(), [64.0, 64.0, 25.0], vec![entry]);
    assert_eq!(scene.attachments_count(wearer()), 1, "one, not two");
    let again = root_of_uuid(&scene, Uuid::from_u128(WORN));
    assert_ne!(
        again, root,
        "the old group left through 357's delete and the new one took its id"
    );
    assert!(scene.objects.is_attachment(again));
    assert_eq!(
        root_part(&scene, again).flags & crate::prim_flags::TEMPORARY_ON_REZ,
        0
    );
    let _ = save_rx;
}

/// 371's owner filter: an element whose root belongs to another avatar is
/// skipped silently — it never lands, and the refusal of one element does
/// not stop the ones beside it. The nil owner fails the same filter, as the
/// pin's zero-owner gate (3241) would refuse it downstream.
#[test]
fn an_element_of_another_owner_never_lands() {
    let (mut scene, _save) = receiver_scene();
    complete_hop(
        &mut scene,
        wearer(),
        [64.0, 64.0, 25.0],
        vec![
            entry_of(&cross_group(WORN, other_agent(7), CHEST)),
            entry_of(&cross_group(WORN + 8, Uuid::nil(), CHEST)),
            entry_of(&cross_group(WORN + 16, wearer(), CHEST)),
        ],
    );
    assert!(
        scene.objects.root_of_uuid(Uuid::from_u128(WORN)).is_none(),
        "another avatar's group never lands"
    );
    assert!(
        scene
            .objects
            .root_of_uuid(Uuid::from_u128(WORN + 8))
            .is_none(),
        "a zero owner never lands"
    );
    assert_eq!(
        scene.attachments_count(wearer()),
        1,
        "the wearer's own element lands beside the two refusals"
    );
    assert!(
        scene
            .objects
            .is_attachment(root_of_uuid(&scene, Uuid::from_u128(WORN + 16)))
    );
}

/// One bad element is refused alone: an undecodable `sog` skips its element
/// (the receiver's `Unpack` divergence — the pin's `DeserializeObject` would
/// take the whole array with it) and the elements beside it land.
#[test]
fn an_undecodable_sog_is_refused_alone() {
    let (mut scene, _save) = receiver_scene();
    let good = entry_of(&cross_group(WORN, wearer(), CHEST));
    let bad = CrossAttachment {
        sog: "this is not a scene object".to_owned(),
        extra: String::new(),
        modified: false,
        state: String::new(),
    };
    complete_hop(&mut scene, wearer(), [64.0, 64.0, 25.0], vec![bad, good]);
    assert_eq!(scene.attachments_count(wearer()), 1, "the good one lands");
    assert!(
        scene
            .objects
            .is_attachment(root_of_uuid(&scene, Uuid::from_u128(WORN)))
    );
}

/// `SceneGraph.AddSceneObject`'s duplicate gate (452–465): a second element
/// carrying a uuid the scene already holds is refused alone. The pin ignores
/// that false at 3270 and attaches the refused group anyway; the row records
/// the divergence and Ferroan's refusal skips the element.
#[test]
fn a_duplicate_uuid_is_refused_alone() {
    let (mut scene, _save) = receiver_scene();
    let entry = entry_of(&cross_group(WORN, wearer(), CHEST));
    complete_hop(
        &mut scene,
        wearer(),
        [64.0, 64.0, 25.0],
        vec![entry.clone(), entry],
    );
    assert_eq!(scene.attachments_count(wearer()), 1, "the first lands");
    assert!(
        scene
            .objects
            .is_attachment(root_of_uuid(&scene, Uuid::from_u128(WORN))),
        "worn once"
    );
}

/// The stale row beside the runtime twin — the shape the `root_of_uuid`
/// fall-through exists for (Q571i). The hop's own delete-first (357) takes
/// the old dress out, and the admitted uuid's row outlives the group:
/// `admit` is the stored map's only insert, where the pin's map sheds the
/// uuid at the delete (`SceneGraph.cs` 593's `m_scenePartsByID.Remove`). A
/// batch carrying that uuid twice then meets the duplicate gate (452–465)
/// twice: the first element lands and takes a runtime twin, and the second
/// must be refused through the twin. A `root_of_uuid` that answered the
/// stale row's `None` without falling through would let the second element
/// enter the scene beside the first; the attach door's own uuid check
/// (683–691) would refuse its worn half, so the witness is the scene's
/// census — one two-prim group landed, not two.
#[test]
fn a_stale_row_does_not_let_the_second_element_land() {
    let (mut scene, root) = worn_scene();
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(wearer(), 0)));
    let (save_tx, save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    assert!(
        install_attach_module(&mut scene, attach_config(true, true)),
        "the module is active past the gate"
    );
    let entry = entry_of(&cross_group(WORN, wearer(), CHEST));
    complete_hop(
        &mut scene,
        wearer(),
        [64.0, 64.0, 25.0],
        vec![entry.clone(), entry],
    );
    assert_eq!(
        scene.attachments_count(wearer()),
        1,
        "the dress is not doubled"
    );
    assert_eq!(
        scene.objects.runtime_ids().len(),
        2,
        "the refused element never entered the scene: one two-prim group, not two"
    );
    let again = root_of_uuid(&scene, Uuid::from_u128(WORN));
    assert_ne!(again, root, "the new group took the uuid");
    assert!(scene.objects.is_attachment(again));
    let _ = save_rx;
}

/// The other shape of an arriving group: one that is not attachment-shaped
/// takes `AddRestoredSceneObject`'s clamp (SceneGraph.cs 303–347) — the
/// placed position written to every part, the velocities zeroed when a bound
/// moved it — lands with its parent at zero, carries no temporary flag (3266
/// is the attachment's) and goes through no attach door.
#[test]
fn a_plain_arrival_lands_clamped_and_unworn() {
    let (mut scene, _save) = receiver_scene();
    let mut plain = cross_group(WORN + 24, wearer(), 0);
    plain.parts[0].group_position = [-5.0, 128.0, 40.0];
    plain.parts[0].velocity = [1.0, 2.0, 3.0];
    plain.parts.truncate(1);
    complete_hop(
        &mut scene,
        wearer(),
        [64.0, 64.0, 25.0],
        vec![entry_of(&plain)],
    );
    let root = root_of_uuid(&scene, Uuid::from_u128(WORN + 24));
    let part = root_part(&scene, root);
    assert_eq!(
        part.group_position,
        [1.0, 128.0, 40.0],
        "the clamp's lower bound, as the arrival tests record it"
    );
    assert_eq!(
        part.velocity, [0.0; 3],
        "a bound that moved it zeroes the velocities"
    );
    assert_eq!(
        part.parent_id, 0,
        "only the attachment's root takes a parent"
    );
    assert_eq!(
        part.flags & crate::prim_flags::TEMPORARY_ON_REZ,
        0,
        "3266 is the attachment branch's"
    );
    assert_eq!(scene.attachments_count(wearer()), 0, "nothing is worn");
    assert!(!scene.objects.is_attachment(root));
}

/// 3294–3297's other arm: when the attach door refuses, the group stays in
/// the scene wearing the temporary flag — the pin's "arrived but failed to
/// attach, setting to temp". With the module inactive the door answers false
/// at its gate (594–601), which is the refusal the case drives.
#[test]
fn a_failed_attach_leaves_the_group_temporary() {
    let mut scene = object_scene(vec![], cross_interest());
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(wearer(), 0)));
    let (save_tx, save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    seat_viewer(&mut scene, wearer());
    assert!(
        !install_attach_module(&mut scene, attach_config(false, true)),
        "the module is inactive, so the door refuses"
    );
    complete_hop(
        &mut scene,
        wearer(),
        [64.0, 64.0, 25.0],
        vec![entry_of(&cross_group(WORN, wearer(), CHEST))],
    );
    let root = root_of_uuid(&scene, Uuid::from_u128(WORN));
    assert_ne!(
        root_part(&scene, root).flags & crate::prim_flags::TEMPORARY_ON_REZ,
        0,
        "3297: the flag the failed attach leaves"
    );
    assert_eq!(scene.attachments_count(wearer()), 0, "the door refused");
    assert!(!scene.objects.is_attachment(root));
    let _ = save_rx;
}

/// 905's state leg: Ferroan holds no script state to apply (P4.22), so a
/// peer's non-empty state is dropped with a log and the element still lands.
/// The receiver indexes by the payload's own elements, one loop counter and
/// no state — the shape `docs/found/Q571f.md`'s TB425 bullet asks of any
/// port that reads the receiver's state index.
#[test]
fn a_peers_script_state_is_dropped_and_the_entry_still_lands() {
    let (mut scene, _save) = receiver_scene();
    complete_hop(
        &mut scene,
        wearer(),
        [64.0, 64.0, 25.0],
        vec![CrossAttachment {
            state: "a peer's script state".to_owned(),
            ..entry_of(&cross_group(WORN, wearer(), CHEST))
        }],
    );
    assert_eq!(
        scene.attachments_count(wearer()),
        1,
        "the state is not a gate"
    );
    assert!(
        scene
            .objects
            .is_attachment(root_of_uuid(&scene, Uuid::from_u128(WORN)))
    );
}

// --- the fixture comparison (Q571i) -------------------------------------------

/// The fixture's seven case ids, in the order the oracle writes them.
const CROSS_CASES: [&str; 7] = [
    "sender-empty",
    "sender-two-worn",
    "receiver-clean",
    "receiver-replaces",
    "receiver-other-owner",
    "receiver-all-refused",
    "receiver-undecodable",
];

/// The header lines the fixture carries before and between the cases, which
/// name sources and harness decisions rather than any case's answer.
const CROSS_HEADER_KEYS: [&str; 6] = ["pin", "openmetaverse", "env", "source", "sender", "harness"];

/// The keys this replay compares. Every one of them must be carried by the
/// fixture, so a key the oracle drops reddens here rather than turning the
/// comparison vacuous. The converse holds too: a key this side cannot observe
/// belongs in [`CROSS_SKIPPED`], not here, because a comparison whose answer
/// is read back out of the fixture agrees with it under every mutation.
const CROSS_COMPARED: [&str; 10] = [
    "objects",
    "object",
    "originals-intact",
    "delete-inventory",
    "incoming-count",
    "incoming",
    "attachment-count",
    "landed",
    "landed-detail",
    "old-removed",
];

/// The keys the fixture carries and this replay does not read, each with the
/// reason it cannot be read. The list is the row's divergences in one place;
/// a key the oracle adds that neither list names reddens the coverage
/// assertion below instead of being skipped silently.
const CROSS_SKIPPED: [(&str, &str); 13] = [
    (
        "in-transit",
        "docs/found/Q571i.md's third bullet: the pin's InTransitScriptStates census — Ferroan holds no per-object script state to snapshot (P4.22), so there is no list to count",
    ),
    (
        "pack-keys",
        "the region's pack-slice test compares it (crates/ferroan-region/src/simulation_client.rs): the pin's intermediate write order carries the nil parent_part and the default entries the pinned serializer drops",
    ),
    (
        "pack-attach-objects",
        "the region's pack-slice test compares it (crates/ferroan-region/src/simulation_client.rs)",
    ),
    (
        "pack",
        "the region's pack-slice test compares the entry markers it carries; the pin's intermediate map keeps the defaults the serializer drops and Ferroan drops them at construction",
    ),
    (
        "wire-keys",
        "the region's pack-slice test compares it (crates/ferroan-region/src/simulation_client.rs)",
    ),
    (
        "wire",
        "the region's pack-slice test compares it (crates/ferroan-region/src/simulation_client.rs)",
    ),
    (
        "wire-bytes",
        "the pin's serialized byte count of the rig's own group XML; the fixture carries no sog bytes, only lengths, and Ferroan's transport sog comes from the frame's own to_xml2",
    ),
    (
        "dest-engines",
        "the pin's IScriptModule census on the destination (P4.22): Ferroan's frame test surface holds no script engine to count",
    ),
    (
        "unpack",
        "the decode-timing divergence docs/found/Q571i.md records: the pin decodes the batch at the PUT and the undecodable case loses the update with it; the port refuses the bad element alone, and the case below replays that divergence against the fixture's pin-side record",
    ),
    (
        "unpacked",
        "the pin's census of its own list before CopyAttachments consumes it (387–388 nulls both); the port has no stage to read, and the landed detail's from-item fields witness the same ids",
    ),
    (
        "sends",
        "the pin's post-attach full update is scheduled (1175) but fires on the client update thread the rig stops, so the count is 0 in every case; the port's counterpart arms the part's update word for the viewer's pass, outside the landing",
    ),
    (
        "save-queue",
        "the fixture's present records the rig's own wear of the old group — addToInventory=true reaches ShowAttachInUserInventory (1421), and the destination rig drains the queue before that wear with its timer stopped — while the pin's delete-first leg (DeleteSceneObject 2934–2981) and the landing attach (3292, addToInventory=false) queue nothing, and neither does the port's receiver",
    ),
    (
        "got-attachments-data",
        "write-only in the pin — its one reader sits inside a commented-out block (ScenePresence.cs 4291); docs/found/Q571i.md's first bullet records the flag",
    ),
];

/// The keys that name the scenario rather than answer from it: the sender
/// rig's own census, the destination rig's wear and the old group's uuid.
/// This side drives its scene from them, so comparing them would set the
/// fixture against itself; the coverage assertion below reddens on a key the
/// fixture carries that neither list accounts for.
const CROSS_INPUTS: [&str; 3] = ["worn", "dest-worn", "old-group"];

/// Whether the fixture carries `key` and this replay has no answer for it.
fn cross_skipped(key: &str) -> bool {
    CROSS_INPUTS.contains(&key) || CROSS_SKIPPED.iter().any(|(name, _)| *name == key)
}

/// One fixture record's tokens, for the sub-field reads below.
fn cross_tokens(value: &str) -> Vec<String> {
    value.split_whitespace().map(str::to_owned).collect()
}

/// The token following a named sub-field, reddening when the record's shape
/// moves instead of silently reading the wrong field.
fn cross_field<'a>(tokens: &'a [String], name: &str) -> &'a str {
    let at = tokens
        .iter()
        .position(|token| token == name)
        .unwrap_or_else(|| panic!("the fixture's record carries no {name} field: {tokens:?}"));
    tokens
        .get(at + 1)
        .map(String::as_str)
        .unwrap_or_else(|| panic!("the {name} field of the fixture's record has no value"))
}

/// The three floats following a named vector sub-field.
fn cross_vec3(tokens: &[String], name: &str) -> [f32; 3] {
    let at = tokens
        .iter()
        .position(|token| token == name)
        .unwrap_or_else(|| panic!("the fixture's record carries no {name} field: {tokens:?}"));
    let three = tokens
        .get(at + 1..at + 4)
        .unwrap_or_else(|| panic!("the {name} field of the fixture's record is not three floats"));
    let mut floats = [0.0f32; 3];
    for (slot, token) in floats.iter_mut().zip(three) {
        *slot = token.parse().expect("a fixture float");
    }
    floats
}

/// The seven cases `tools/attachments-oracle` records over a real pinned
/// scene — the sender's clone census and the receiver's landings — replayed
/// through the frame's own doors.
///
/// The tests above read literals this file transcribed from the pin, so a
/// transcription and the implementation can agree with each other and both be
/// wrong. This one reads the pin's own recording: the groups, positions,
/// uuids, owner roles and item markers come from the fixture's `object`,
/// `landed`, `unpacked` and `dest-worn`/`old-group` lines rather than from
/// literals here, and every answer key is compared against the fixture's. The
/// one case that is not compared is the fixture's `receiver-undecodable`:
/// the pin threw the whole batch at its caller, and the port's refuse-alone
/// answer — docs/found/Q571i.md — is asserted against that record instead.
#[test]
fn the_crossing_outcomes_match_the_crossing_oracle() {
    let table = include_str!("../../../../../fixtures/attachments/crossing.txt");
    let mut cases: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in table.lines() {
        if let Some(id) = line.strip_prefix("case ") {
            cases.push((id.to_owned(), Vec::new()));
            continue;
        }
        let Some((head, rest)) = line.split_once(' ') else {
            continue;
        };
        if CROSS_HEADER_KEYS.contains(&head) {
            continue;
        }
        let (_, lines) = cases.last_mut().expect("a case line before the first case");
        lines.push((head.to_owned(), rest.to_owned()));
    }

    assert_eq!(
        cases.len(),
        CROSS_CASES.len(),
        "the fixture's case count moved"
    );
    for required in CROSS_CASES {
        assert!(
            cases.iter().any(|(id, _)| id == required),
            "the fixture lost {required}"
        );
    }

    // Coverage both ways: every key the fixture carries is compared or named
    // as skipped, and every key compared is one the fixture still carries.
    let mut carried: Vec<&str> = Vec::new();
    for (_, lines) in &cases {
        for (key, _) in lines {
            if !carried.contains(&key.as_str()) {
                carried.push(key.as_str());
            }
            assert!(
                CROSS_COMPARED.contains(&key.as_str()) || cross_skipped(key),
                "the fixture carries {key:?} and this replay neither compares nor skips it"
            );
        }
    }
    for key in CROSS_COMPARED {
        assert!(
            carried.contains(&key),
            "this replay compares {key:?} and the fixture no longer carries it"
        );
    }

    for (id, lines) in &cases {
        let get = |key: &str| {
            lines
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        // The family's records in order, each asserting its own index so a
        // row the oracle reorders reddens here.
        let family = |key: &str| -> Vec<Vec<String>> {
            let rows: Vec<Vec<String>> = lines
                .iter()
                .filter(|(k, _)| k == key)
                .map(|(_, value)| cross_tokens(value))
                .collect();
            for (position, tokens) in rows.iter().enumerate() {
                let expected = position.to_string();
                assert_eq!(
                    tokens.first().map(String::as_str),
                    Some(expected.as_str()),
                    "the fixture's {key} rows kept the oracle's order"
                );
            }
            rows
        };

        if id.starts_with("sender") {
            // The groups the source rig wore, named by the fixture's own
            // object rows: uuid, owner role, the position floats the harness
            // wrote into both fields (WriteAttachOffset writes the root part
            // only) and the item marker. The sender only ever copies the
            // wearer's own dress, so any other role is a fixture this replay
            // does not read.
            let object_rows = family("object");
            let worn: usize = get("worn")
                .expect("the sender case carries its rig census")
                .parse()
                .expect("a count");
            assert_eq!(object_rows.len(), worn, "the rig wore what the census says");
            let mut groups = Vec::new();
            let mut expected: Vec<(Uuid, String, [f32; 3], bool)> = Vec::new();
            for tokens in &object_rows {
                let uuid =
                    Uuid::parse_str(cross_field(tokens, "uuid")).expect("the fixture's uuid");
                let owner_role = cross_field(tokens, "owner").to_owned();
                // The clone's own attachment mark and the script-state
                // census have no port counterpart (Q571a records the wearer
                // side; P4.22 and docs/found/Q571i.md's third bullet record
                // the state), so they are read for strictness and compared
                // nowhere.
                cross_field(tokens, "is-attachment");
                let position = cross_vec3(tokens, "group-position");
                let from_item = cross_field(tokens, "from-item").to_owned();
                cross_field(tokens, "state");
                cross_field(tokens, "state-length");
                let owner = match owner_role.as_str() {
                    "wearer" => wearer(),
                    other => panic!("the sender's clone census names {other}"),
                };
                let mut group = cross_group(uuid.as_u128(), owner, CHEST);
                group.parts[0].group_position = position;
                group.parts[0].attached_pos = position;
                group.from_item_id = if from_item == "set" {
                    worn_item()
                } else {
                    Uuid::nil()
                };
                groups.push(group);
                expected.push((uuid, owner_role, position, from_item == "set"));
            }
            let mut scene = object_scene(groups, cross_interest());
            seat_viewer(&mut scene, wearer());
            let mut roots = Vec::new();
            for (uuid, _, _, _) in &expected {
                let root = root_of_uuid(&scene, *uuid);
                assert!(
                    scene.add_attachment(wearer(), root, CHEST).is_some(),
                    "the group seats at Chest"
                );
                roots.push(root);
            }

            let attachments = scene.crossing_attachments(wearer());
            // objects: the clone count — null when nothing was worn.
            let objects = get("objects").expect("the sender case carries its clone census");
            if objects == "null" {
                assert!(attachments.is_empty(), "nothing worn, no clones");
            } else {
                assert_eq!(
                    attachments.len(),
                    objects.parse::<usize>().expect("a count"),
                    "one clone per worn group"
                );
            }
            // object: the per-clone census, entry by entry.
            for ((uuid, owner_role, position, from_set), entry) in expected.iter().zip(&attachments)
            {
                let mut group = crate::from_xml2(&entry.sog).expect("the sog decodes");
                assert_eq!(group.parts[0].uuid, *uuid, "the clone keeps its uuid");
                assert_eq!(
                    group.parts[0].owner_id == wearer(),
                    *owner_role == "wearer",
                    "the clone keeps its owner"
                );
                assert_eq!(
                    group.parts[0].group_position, *position,
                    "331–333: the offset is what the clone's position holds"
                );
                // The item id rides the extra, not the sog (902's own leg on
                // the sending side), and presence is what the fixture
                // witnesses.
                assert_eq!(
                    group.from_item_id,
                    Uuid::nil(),
                    "the sog alone carries none"
                );
                group.extra_from_xml_string(&entry.extra);
                assert_eq!(
                    !group.from_item_id.is_nil(),
                    *from_set,
                    "the extra carries the item the census marks"
                );
                // P4.22 and docs/found/Q571i.md's third bullet: the port
                // holds no script state, so the state goes out empty
                // whatever the pin's census carries.
                assert!(entry.state.is_empty(), "P4.22: the state goes out empty");
            }
            // originals-intact: the clone left the wearer's dress behind.
            if get("originals-intact") == Some("True") {
                assert_eq!(
                    scene.attachments_count(wearer()),
                    expected.len(),
                    "the wear survived the clone"
                );
                for root in &roots {
                    assert!(scene.objects.is_attachment(*root), "and is still worn");
                }
            }
            continue;
        }

        // The arriving side's batch, named by the fixture's own records: the
        // unpacked rows give each element's uuid and item marker, and the
        // landed rows give each element's owner role.
        let divergent = id == "receiver-undecodable";
        let mut batch: Vec<(Uuid, String, bool)> = Vec::new();
        if divergent {
            // The pin's Unpack threw before it filled the list, so this case
            // carries no unpacked rows; the landed rows name the batch it
            // meant to deliver — the sender's two-worn wire with its first
            // sog corrupted — and both elements are the wearer's. The item
            // markers ride from the sender case's pack rows (both mark set);
            // nothing in this case's comparison reads them.
            for tokens in &family("landed") {
                let uuid =
                    Uuid::parse_str(cross_field(tokens, "uuid")).expect("the fixture's uuid");
                batch.push((uuid, cross_field(tokens, "owner").to_owned(), true));
            }
        } else {
            for tokens in &family("unpacked") {
                let uuid =
                    Uuid::parse_str(cross_field(tokens, "uuid")).expect("the fixture's uuid");
                let from_set = cross_field(tokens, "from-item") == "set";
                let role = family("landed")
                    .iter()
                    .find_map(|landed| {
                        (Uuid::parse_str(cross_field(landed, "uuid")).ok()? == uuid)
                            .then(|| cross_field(landed, "owner").to_owned())
                    })
                    .expect("every unpacked element has a landed row");
                batch.push((uuid, role, from_set));
            }
        }

        let dest_worn = get("dest-worn") == Some("1");
        let old_uuid = if dest_worn {
            Some(
                Uuid::parse_str(get("old-group").expect("the wear case names its old group"))
                    .expect("the fixture's uuid"),
            )
        } else {
            None
        };
        let setup = match old_uuid {
            Some(uuid) => vec![cross_group(uuid.as_u128(), wearer(), CHEST)],
            None => Vec::new(),
        };

        let mut entries: Vec<CrossAttachment> = Vec::new();
        for (uuid, role, from_set) in &batch {
            // The fixture names the owner by role; the replay resolves the
            // label to a fixed stranger uuid, as the filter is an equality
            // against the wearer and not against any particular id.
            let owner = match role.as_str() {
                "wearer" => wearer(),
                "other" => other_agent(7),
                other => panic!("the fixture names the owner {other}"),
            };
            let mut group = cross_group(uuid.as_u128(), owner, CHEST);
            if !from_set {
                group.from_item_id = Uuid::nil();
            }
            entries.push(entry_of(&group));
        }
        if divergent {
            // The corruption the fixture's harness row records, read out of
            // the oracle's own source: the first entry's sog in the parsed
            // wire becomes this, and the pin's Unpack meets it.
            assert!(!entries.is_empty(), "the case carries a batch");
            entries[0].sog = "<SceneObjectGroup><broken".to_owned();
        }

        let mut scene = object_scene(setup, cross_interest());
        scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(wearer(), 0)));
        let (save_tx, _save) = appearance_channel();
        scene.save_tx = Some(save_tx);
        let (delete_tx, mut delete_rx) = item_delete_channel();
        scene.delete_tx = Some(delete_tx);
        seat_viewer(&mut scene, wearer());
        assert!(
            install_attach_module(&mut scene, attach_config(true, true)),
            "the module is active past the gate"
        );
        if let Some(uuid) = old_uuid {
            let root = root_of_uuid(&scene, uuid);
            assert!(
                scene.add_attachment(wearer(), root, CHEST).is_some(),
                "the destination rig's own wear"
            );
        }
        complete_hop(&mut scene, wearer(), [64.0, 64.0, 25.0], entries);

        // delete-inventory: the pin's census is 0 in every case — the
        // receiver's attach passes addToInventory=false (3292) and the
        // delete-first leg never touches inventory. The port's receiver
        // issues no inventory delete either; its storage delete (1130's
        // twin) rides the persist channel, not this one.
        let mut deletes = 0;
        while delete_rx.try_recv().is_ok() {
            deletes += 1;
        }
        assert_eq!(
            deletes,
            get("delete-inventory")
                .expect("the receiver case carries its census")
                .parse::<usize>()
                .expect("a count"),
            "no inventory delete rides the crossing"
        );

        if divergent {
            // The fixture's pin-side record: nothing landed (incoming-count
            // 0, attachment-count 0, both rows present False), because the
            // pin threw the whole batch at its caller. The port's answer to
            // the same batch — docs/found/Q571i.md — refuses the corrupted
            // element alone and lands the one beside it.
            let first = batch.first().expect("a batch").0;
            let second = batch.get(1).expect("the case carries two elements").0;
            assert!(
                scene.objects.root_of_uuid(first).is_none(),
                "the corrupted element is refused alone"
            );
            assert!(
                scene.objects.root_of_uuid(second).is_some(),
                "the element beside it lands"
            );
            assert_eq!(scene.attachments_count(wearer()), 1, "and is worn");
            continue;
        }

        // incoming-count and incoming: the admitted elements in batch order.
        // The pin's collector reads the groups IncomingAttechments
        // (3226–3228) admitted; the port's witness is the element that
        // survived its gates and stands in the scene.
        let mut admitted: Vec<Uuid> = Vec::new();
        for (uuid, _, _) in &batch {
            if scene.objects.root_of_uuid(*uuid).is_some() {
                admitted.push(*uuid);
            }
        }
        assert_eq!(
            admitted.len(),
            get("incoming-count")
                .expect("the receiver case carries its census")
                .parse::<usize>()
                .expect("a count"),
            "one admission per element that passed"
        );
        for tokens in &family("incoming") {
            let at: usize = tokens.first().expect("an index").parse().expect("an index");
            let uuid = Uuid::parse_str(tokens.get(1).expect("a uuid")).expect("the fixture's uuid");
            assert_eq!(
                admitted.get(at),
                Some(&uuid),
                "the admitted list keeps the batch's order"
            );
        }

        // attachment-count: the worn count after the landing.
        assert_eq!(
            scene.attachments_count(wearer()),
            get("attachment-count")
                .expect("the receiver case carries its census")
                .parse::<usize>()
                .expect("a count"),
            "the worn count after the landing"
        );

        // landed: each element's uuid, owner role and presence.
        for tokens in &family("landed") {
            let uuid = Uuid::parse_str(cross_field(tokens, "uuid")).expect("the fixture's uuid");
            let role = cross_field(tokens, "owner");
            let present = cross_field(tokens, "present") == "True";
            let exists = scene.objects.root_of_uuid(uuid).is_some();
            assert_eq!(exists, present, "{uuid}: the fixture's presence");
            if present {
                let root = root_of_uuid(&scene, uuid);
                assert_eq!(
                    root_part(&scene, root).owner_id == wearer(),
                    role == "wearer",
                    "{uuid}: the fixture's owner role"
                );
            }
        }

        // landed-detail: the worn detail of each landed element.
        for tokens in &family("landed-detail") {
            let index: usize = tokens.first().expect("an index").parse().expect("an index");
            let uuid = Uuid::parse_str(cross_field(&family("landed")[index], "uuid"))
                .expect("the fixture's uuid");
            let root = root_of_uuid(&scene, uuid);
            let part = root_part(&scene, root);
            assert_eq!(
                scene.objects.is_attachment(root),
                cross_field(tokens, "is-attachment") == "True",
                "{uuid}: the group-side mark"
            );
            assert_eq!(
                scene.objects.attachment_point(root),
                cross_field(tokens, "point").parse::<u8>().expect("a point"),
                "{uuid}: the point byte"
            );
            assert_eq!(
                part.attached_pos,
                cross_vec3(tokens, "attached-pos"),
                "{uuid}: the offset survived the ride"
            );
            // The fixture's group-position is the pin's getter, not a field:
            // SceneObjectPart.GroupPosition (873–925, the attachment branch
            // 886–892) reports an attachment's position as its wearer's
            // AbsolutePosition, so the recorded 128 128 25.96 is the rig
            // avatar's own spot — detach.txt:37's `before position
            // 128 128 25.960001` records the same — while both sides write
            // the attach offset into the field itself (the pin's 1147–1148,
            // the port's `attach_root_writes`, stored_scene.rs 1377–1382).
            // Read for strictness; compare nothing, because the two values
            // answer different questions.
            cross_vec3(tokens, "group-position");
            let parent_role = cross_field(tokens, "parent");
            match parent_role {
                "own" => assert_eq!(
                    part.parent_id,
                    scene.viewers[&wearer()].local_id,
                    "1144 gives the root the wearer's local id"
                ),
                "zero" => assert_eq!(part.parent_id, 0, "an unworn group's parent"),
                other => panic!("the fixture names the parent {other}"),
            }
            assert_eq!(
                part.flags & crate::prim_flags::TEMPORARY_ON_REZ != 0,
                cross_field(tokens, "temp") == "True",
                "{uuid}: the temporary flag"
            );
            let (from_item, _) = scene.objects.group_meta(root);
            assert_eq!(
                !from_item.is_nil(),
                cross_field(tokens, "from-item") == "set",
                "{uuid}: the item marker"
            );
            if cross_field(tokens, "from-item-matches-unpacked") == "True" {
                let expected_item = if batch[index].2 {
                    worn_item()
                } else {
                    Uuid::nil()
                };
                assert_eq!(
                    from_item, expected_item,
                    "{uuid}: the landed group carries the one the batch's extra restored"
                );
            }
        }

        // old-removed: the delete-first leg's witness — the old dress left
        // and the batch never doubled it, which the attachment-count above
        // already holds to its fixture value.
        if let Some(removed) = get("old-removed") {
            let uuid = old_uuid.expect("the wear case names its old group");
            assert_eq!(
                scene.objects.root_of_uuid(uuid).is_none(),
                removed == "True",
                "357's delete took the old dress"
            );
        }
    }
}

// --- the two-way case (Q571i) -------------------------------------------------

/// The row's evidence, in one test: what one region's frame wears answers
/// its `Departure` arm, rides the hop's packets, lands through another
/// region's `Complete` arm — worn, offset and point intact — and answers that
/// region's own `Departure` again with the same group. The two scenes are
/// separate `Scene` instances for one avatar, as two regions are.
#[test]
fn a_worn_attachment_survives_a_ferroan_to_ferroan_hop() {
    let mut source = worn_scene().0;
    let departure = departure_of(&mut source, wearer()).expect("the source answers");
    assert_eq!(departure.attachments.len(), 1, "the dress rides out");

    let (mut destination, _save) = receiver_scene();
    complete_hop(
        &mut destination,
        wearer(),
        [200.0, 128.0, 25.0],
        departure.attachments,
    );
    assert_eq!(
        destination.attachments_count(wearer()),
        1,
        "the dress lands worn"
    );
    let root = root_of_uuid(&destination, Uuid::from_u128(WORN));
    assert_eq!(
        root_part(&destination, root).attached_pos,
        OFFSET,
        "the offset survived both directions"
    );
    assert_eq!(
        destination.objects.attachment_point(root),
        CHEST,
        "the point byte survived both directions"
    );

    let again = departure_of(&mut destination, wearer()).expect("the destination answers");
    assert_eq!(again.attachments.len(), 1, "and rides out again");
    let group = crate::from_xml2(&again.attachments[0].sog).expect("it decodes");
    assert_eq!(group.parts[0].uuid, Uuid::from_u128(WORN));
    assert_eq!(
        group.parts[0].group_position, OFFSET,
        "the clone's position still holds the offset"
    );
}
