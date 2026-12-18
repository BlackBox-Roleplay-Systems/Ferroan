// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q370's part-facts seam, tested where the facts are made.
//!
//! `TerrainFrame::part_facts` is the one place the fields an email lane body
//! reads are produced: the frame's `Request::PartFacts` arm answers it and all
//! three bodies read the answer, so a field taken from the wrong part, a
//! position text that did not truncate the way `EmailModule.cs` 352's `(int)`
//! does, a creator the identification head did not yield, and a part the region
//! does not hold answering anything but [`PartFacts::absent`] would each pass
//! every other test this row has and still reach a script. The bodies' own
//! tests and the recording replay both hand the body a `PartFacts` they wrote
//! themselves, so neither can see this function, and the local-prim cap test
//! reaches `StoredScene::local_prims` and not the frame's read of it.
//!
//! What each field must be is the pin's derivation, cited per field in
//! `part_facts`'s own doc — `EmailModule.cs` 316-360, 424-425 and 556 and
//! `LSLSystemAPI.cs` 21587, 21592-21594 at Pin10 `7dbaf74dd6` — applied to the
//! scene below. The part's name, its owner, its group, the creator
//! identification its row and its item's row carry are this test's own; what it
//! holds is that every field answers its own derivation and not another part's
//! or another field's, which is the failure a port of nine reads makes.

use super::*;
use ferroan_scripting::PartFactsAsk;

/// The root every section holds, the child one does, and the three ids the
/// rules read: all distinct, so a field read off the wrong one reads
/// differently here.
const PF_ROOT: u128 = 0x370_0011;
const PF_CHILD: u128 = 0x370_0012;
const PF_OWNER: u128 = 0x370_0021;
const PF_GROUP: u128 = 0x370_0022;
const PF_CREATOR: u128 = 0x370_0023;
const PF_ITEM: u128 = 0x370_0031;
const PF_ITEM_CREATOR: u128 = 0x370_0032;
/// A part no group holds, which is the pin's `findPrim` null.
const PF_GONE: u128 = 0x370_0041;

const PF_NAME: &str = "EmailPrim";
const PF_REGION: &str = "Q370 Region";

/// Where the group sits. The fractions are the point: `(int)` truncates toward
/// zero, so 30.5 answers 30 and a negative 5.25 answers -5 and not -6.
const PF_AT: [f32; 3] = [10.75, 20.25, 30.5];

/// One stored part: the owner and the group every part of the fixture carries,
/// the creator identification the rules read, and at most one script item.
fn email_part(uuid: u128, name: &str, link_num: i32, item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.name = name.to_owned();
    part.link_num = link_num;
    part.group_position = PF_AT;
    part.owner_id = Uuid::from_u128(PF_OWNER);
    part.group_id = Uuid::from_u128(PF_GROUP);
    part.creator_id = Uuid::from_u128(PF_CREATOR).to_string();
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = crate::region_start::INV_TYPE_LSL;
        row.running = true;
        row.creator_id = Uuid::from_u128(PF_ITEM_CREATOR).to_string();
        part.items.push(row);
    }
    part
}

/// The production ask, over the frame's own request channel: the route a lane
/// body actually takes, so this reaches the request variant, the frame's arm,
/// `Scene::part_facts` and the reply rather than the last of them alone. A live
/// frame always answers `Some`; `None` is the frame gone.
fn facts_of(frame: &TerrainFrame, prim: u128, item: u128) -> ferroan_scripting::PartFacts {
    let ask = FramePartFacts {
        tx: frame.tx.clone(),
    };
    PartFactsAsk::part_facts(&ask, Uuid::from_u128(prim), Uuid::from_u128(item))
        .expect("a live frame answers the request")
}

/// A frame holding one group with the given parts, the first of them the root,
/// opened with no map and therefore at the world location a default region
/// carries (`simulator_data.rs` 304).
fn email_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        PF_REGION.to_owned(),
        default_jolt_config().unwrap(),
    )
    .unwrap();
    // The region's name and world location are installed through the frame's own
    // request channel, the way a region installs them after its settings load and
    // before its scripts start (`set_region_info_model` and `set_simulator_geo`,
    // frame.rs 5194-5220). Without them the region text would be the defaults the
    // frame happens to carry — an empty name and `(0, 0)` — and the assertion
    // would still pass with `sim_name` dropped from the format or the location
    // hard-coded, which is the text `EmailModule.cs` 338-339 exists to reproduce.
    // The `region_name` argument above is not this field: it goes to `m_scene.Name`
    // for the wind module's logs (frame/scene_open.rs 82-84).
    let model = crate::region_info::RegionInfoModel {
        sim_name: PF_REGION.to_owned(),
        ..Default::default()
    };
    frame
        .set_region_info_model(model)
        .unwrap()
        .blocking_wait()
        .unwrap();
    let geo = crate::simulator_data::SimulatorGeo {
        world_loc: (256_000, 128_000),
        ..Default::default()
    };
    frame
        .set_simulator_geo(geo)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
}

/// The solo prim: every field answers its own derivation, and the position text
/// truncates the way the pin's `(int)` cast does rather than rounding or
/// flooring.
#[test]
fn the_frame_answers_every_fact_for_a_part_it_holds() {
    let frame = email_frame(vec![email_part(PF_ROOT, PF_NAME, 1, Some(PF_ITEM))]);
    let facts = facts_of(&frame, PF_ROOT, PF_ITEM);

    assert!(
        facts.present,
        "the region holds the part, so `findPrim` answered"
    );
    assert_eq!(facts.name, PF_NAME);
    // `"(" + (int)pos.X + ", " + (int)pos.Y + ", " + (int)pos.Z + ")"`, the cast
    // truncating toward zero (`EmailModule.cs` 352).
    assert_eq!(facts.position, "(10, 20, 30)");
    // `RegionInfo.RegionName + " (" + WorldLocX + ", " + WorldLocY + ")"`
    // (338-339): the name and the location the frame was given above, neither of
    // which a default frame carries, so dropping the name from the format or
    // hard-coding the location fails here.
    assert_eq!(facts.region, "Q370 Region (256000, 128000)");
    // `IsLocal`'s set, which for a region holding one part is that part
    // (316-327).
    assert_eq!(facts.local, vec![Uuid::from_u128(PF_ROOT)]);
    // `parent.OwnerID` and `parent.GroupID` (21587), distinct here so a field
    // read off the other fails.
    assert_eq!(facts.group_owner, Uuid::from_u128(PF_OWNER));
    assert_eq!(facts.group_id, Uuid::from_u128(PF_GROUP));
    // `parent.RootPart.CreatorID` (21593), the identification head of the root's
    // own row.
    assert_eq!(facts.root_creator, Uuid::from_u128(PF_CREATOR));
    // `m_host.Inventory?.GetInventoryItem(m_itemID)` and its `CreatorID`
    // (21592-21593), the item's own creator and not the part's.
    assert!(facts.item_present);
    assert_eq!(facts.item_creator, Uuid::from_u128(PF_ITEM_CREATOR));
}

/// A child part reads the group's three identity fields off the **root** and its
/// own name and position off itself, which is the split the pin's
/// `parent.RootPart` and `m_host` make and the one a port collapses by reading
/// all of them off the part the script is in.
#[test]
fn a_linkset_child_reads_its_root_and_its_own_position() {
    let mut root = email_part(PF_ROOT, "EmailRoot", 1, None);
    root.creator_id = Uuid::from_u128(PF_CREATOR).to_string();
    let mut child = email_part(PF_CHILD, "EmailChild", 2, Some(PF_ITEM));
    // The child's own row carries another creator and the part's own row another
    // again, so `root_creator` and `item_creator` cannot both be right by
    // accident.
    child.owner_id = Uuid::from_u128(PF_CHILD);
    child.creator_id = Uuid::from_u128(PF_CHILD).to_string();
    child.offset = [1.5, -25.5, 0.75];
    let frame = email_frame(vec![root, child]);

    let facts = facts_of(&frame, PF_CHILD, PF_ITEM);
    assert!(facts.present);
    assert_eq!(facts.name, "EmailChild", "the part the script is in");
    // The root's three, not the child's: the child's own owner and creator are
    // different ids above and must not appear here.
    assert_eq!(facts.group_owner, Uuid::from_u128(PF_OWNER));
    assert_eq!(facts.group_id, Uuid::from_u128(PF_GROUP));
    assert_eq!(facts.root_creator, Uuid::from_u128(PF_CREATOR));
    assert_eq!(facts.item_creator, Uuid::from_u128(PF_ITEM_CREATOR));
    // The group's position turned by the root's rotation and added to the
    // child's offset, then truncated toward zero: 20.25 - 25.5 is -5.25 and the
    // pin's `(int)` answers -5, where a floor would answer -6.
    assert_eq!(facts.position, "(12, -5, 31)");
    // Both parts are in the region's set. The order is not the group's: the
    // store walks a `HashMap<Uuid, u32>` (`stored_scene.rs` 1464, 2974) and the
    // pin's `IsLocal` is a membership test and not an ordering, so the set is
    // what is held and an exact order would make this test flake rather than
    // strict.
    let mut local = facts.local.clone();
    local.sort();
    let mut want = vec![Uuid::from_u128(PF_ROOT), Uuid::from_u128(PF_CHILD)];
    want.sort();
    assert_eq!(local, want);
}

/// An item the part does not hold: `item == null` is the pin's own return at
/// 21592 and not a nil creator, so the two are carried apart — `present` stays
/// true, `item_present` is false and `item_creator` is nil rather than the
/// part's creator.
#[test]
fn an_item_the_part_does_not_hold_answers_absent_and_nil() {
    let frame = email_frame(vec![email_part(PF_ROOT, PF_NAME, 1, Some(PF_ITEM))]);
    let facts = facts_of(&frame, PF_ROOT, PF_GONE);

    assert!(facts.present, "the part is there");
    assert_eq!(facts.name, PF_NAME);
    assert!(!facts.item_present, "the part holds no such item");
    assert_eq!(
        facts.item_creator,
        Uuid::nil(),
        "and nil is not the part's own creator, which is what a body comparing \
         the two against the root's must be able to tell"
    );
    assert_eq!(facts.root_creator, Uuid::from_u128(PF_CREATOR));
}

/// A part the region does not hold: `findPrim`'s null, which
/// `resolveNamePositionRegionName` answers false for and `SendEmail` returns at
/// 424-425 before it reaches `IsLocal` — so the three texts are empty, the
/// membership is unwalked and nothing reports on the cap.
#[test]
fn a_part_the_region_does_not_hold_answers_absent() {
    let frame = email_frame(vec![email_part(PF_ROOT, PF_NAME, 1, Some(PF_ITEM))]);
    let facts = facts_of(&frame, PF_GONE, PF_ITEM);

    assert_eq!(facts, ferroan_scripting::PartFacts::absent());
    assert!(!facts.present);
    assert!(facts.name.is_empty());
    assert!(facts.position.is_empty());
    assert!(facts.region.is_empty());
    assert!(facts.local.is_empty());
    assert_eq!(facts.group_owner, Uuid::nil());
    assert_eq!(facts.group_id, Uuid::nil());
    assert_eq!(facts.root_creator, Uuid::nil());
    assert!(!facts.item_present);
    assert_eq!(facts.item_creator, Uuid::nil());
}
