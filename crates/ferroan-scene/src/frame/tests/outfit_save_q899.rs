// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q899 FIX 2 and FIX 3: the two doors that copy the owner's appearance read
//! the presence and not the look the arrival seated.
//!
//! `BotManager.cs` has one appearance per presence and no second copy of it.
//! 507–514 clones `ownerSP.Appearance` for a bot create, 1610 copies it into
//! the outfit store for `SaveOutfitToDatabase`, and both read the object the
//! viewer's own packets have been writing all session: `AgentIsNowWearing`
//! merges into it at `AvatarFactoryModule.cs` 1331 and assigns the merged
//! result back at 1344, two statements before the module's own queue call, and
//! `AttachmentsModule` writes the same object's attachment dictionary at 1414
//! for a wear and 859 for a take-off to the ground.
//!
//! Ferroan keeps that one object in three places — the look the arrival seated,
//! the wearable rows [`crate::outfit_window::OutfitWindow`] folds the viewer's
//! packets into, and the presence's own attachment model — and the two doors
//! used to read only the first, so a shirt the viewer replaced, a slot the
//! viewer cleared and a hat the viewer took off all came back in the saved
//! outfit and in every bot cloned from the owner. [`Scene::owned_appearance`] is
//! the read both now take.
//!
//! The rig is a hand-built [`Scene`] and not a [`TerrainFrame`]: both doors and
//! the fold are `Scene` methods, so the writes the pin makes in one session
//! happen here in one thread with no queue between them, and the store is read
//! back off the scene rather than through a request. Every case also asserts the
//! look's own snapshot still holds what the arrival seated, which is what makes
//! the comparison mean anything — a door that read the look would agree with the
//! snapshot and disagree with the fold.
//!
//! The review's own FIX 1 and FIX 3 are the attachment half's second round, and
//! both come from one place: the pin holds **one** `Appearance` on the presence
//! and every one of the pin's doors copies that object, while Ferroan split it
//! three ways. `Scene.cs` 3436 seats the circuit's appearance into the presence
//! it creates and `ScenePresence.cs` 1239 assigns it, so the arrival's list is
//! the model's seed and not the look's; `AttachmentsModule.cs` 1414 and 859
//! write and lift on that object whatever state the read is in, so the model
//! carries the session's wear and take-off on the failed-read leg too; and
//! `BotManager.cs` 1610 and 507–514 copy the object with no flag in front of
//! them, so whether the rows were read decides only what gets written **back** to
//! the avatar service. The eleven cases at the foot of this file are the review
//! round's four causes — no service, failed read, a late read after a wear and a
//! late read after a removal — through both doors; the read that answered and
//! carried no rows, which the self-review found the look and the model disagreed
//! on and the review's FIX settles; the wear that session made before such a
//! read arrived; and the arrival with no viewer link, the leg the drain documents
//! and the one no case walked.

use super::attach::{attach_group, attach_post, root_of_uuid, wearer};
use super::*;

use crate::attachments::StoredAttachment;
use crate::now_wearing::Wearing;
use crate::outfit::{AttachmentRecord, Outfit, worn_attachments};
use ferroan_services::avatar::{AppearanceItem, WearableLayers};

/// The owner this module's three cases seat. Drawn for the module, as Q638's
/// and Q515's rigs draw their own.
const Q899_OWNER: u128 = 0x899_0001;

/// `AvatarWearable`'s SHIRT slot (`AvatarWearable.cs` 160–161's type list), the
/// one layer the review's shirt replacement names.
const SHIRT: usize = 4;

/// One drawn inventory item, its asset a byte past its id so a read that swapped
/// the two columns would not pass.
fn drawn(byte: u8) -> AppearanceItem {
    AppearanceItem {
        item: Uuid::from_bytes([byte; 16]),
        asset: Uuid::from_bytes([byte.wrapping_add(0x40); 16]),
    }
}

fn layer(worn: &[AppearanceItem]) -> WearableLayers {
    let mut built = WearableLayers::default();
    for item in worn {
        built.add(*item);
    }
    built
}

/// The rows an arrival seated: six slots, SHIRT carrying `shirt`, and the five
/// the pin's `SetDefaultWearables` (`AvatarAppearance.cs` 327–330) fills the
/// rest with. The other five are here so a fold that replaced the whole list
/// rather than the one slot it was handed would read as a failure.
fn arrived_rows(shirt: u8) -> Vec<WearableLayers> {
    let mut rows = vec![WearableLayers::default(); 6];
    rows[0] = layer(&[drawn(0x10)]);
    rows[1] = layer(&[drawn(0x11)]);
    rows[2] = layer(&[drawn(0x12)]);
    rows[3] = layer(&[drawn(0x13)]);
    rows[SHIRT] = layer(&[drawn(shirt)]);
    rows[5] = layer(&[drawn(0x15)]);
    rows
}

/// A root owner seated the way [`crate::frame::tests`] seats one, carrying
/// `rows` in the window **and** the same rows in the look it arrived in — the
/// state every viewer these cases drives starts from, and the state the two
/// doors used to read only the second half of.
///
/// The window entry is the seed the region posts between the attach and the
/// arrival (`circuit_dispatch.rs` 1921 over
/// [`TerrainFrame::stored_wearables`]), which is where Q917's fold starts from;
/// seeding it here is what makes the fold below land on the arrival's rows and
/// not on nothing.
fn owner_with_arrival(rows: Vec<WearableLayers>) -> (Scene, Uuid) {
    let mut scene = bare_scene();
    let owner = Uuid::from_u128(Q899_OWNER);
    open_viewer(&mut scene, owner, true);
    seat_viewer_root(&mut scene, owner, [128.0, 128.0, 25.0]);
    scene.viewers.get_mut(&owner).expect("the seat").link.look = Arc::new(AvatarLook {
        outfit: Outfit {
            wearables: rows.clone(),
            attachments: Vec::new(),
        },
        first_name: "Owner".to_owned(),
        last_name: "Resident".to_owned(),
        title: String::new(),
        visual_params: Vec::new(),
        texture: Vec::new(),
        height: 1.8,
        hover: 0.0,
    });
    scene.now_wearing.seed(owner, rows, false);
    (scene, owner)
}

/// One `AgentIsNowWearing`, folded the way the frame folds it: the live rows and
/// nothing else move, and the deferred row write Q917 arms is not this module's
/// question.
fn wear(scene: &mut Scene, owner: Uuid, now: &[Wearing]) {
    scene.now_wearing(owner, now.to_vec(), Instant::now());
}

/// `osAgentSaveAppearance` over the owner, then the appearance the store holds
/// under `name`. The answer is asserted to be the pin's key and not one of the
/// body's three refusals, so a case that stored nothing cannot pass.
fn stored_outfit(scene: &mut Scene, owner: Uuid, name: &str) -> crate::npc::NpcAppearance {
    let answer = scene.save_outfit(owner, name.as_bytes(), "osAgentSaveAppearance");
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Key(_))),
        "the owner save answered {answer:?}, not the pin's key"
    );
    scene
        .bots
        .outfits()
        .appearance(owner, name)
        .cloned()
        .expect("the save stored the outfit it answered a key for")
}

/// The ids one slot holds, so an assertion names the slot's contents and not a
/// layer's `Debug`.
fn slot(rows: &[WearableLayers], slot: usize) -> Vec<Uuid> {
    rows.get(slot)
        .map(|layer| layer.items().iter().map(|worn| worn.item).collect())
        .unwrap_or_default()
}

/// Q899 FIX 2, the shirt replacement the review asks for: the viewer changes
/// clothes in the session it saves in, and the stored outfit carries the shirt
/// it is wearing and not the one it arrived in.
#[test]
fn a_shirt_the_viewer_replaced_is_the_one_the_outfit_save_stores() {
    let rows = arrived_rows(0x14);
    let (mut scene, owner) = owner_with_arrival(rows.clone());
    let replaced = drawn(0x21);

    wear(
        &mut scene,
        owner,
        &[Wearing {
            item: replaced.item,
            slot: u8::try_from(SHIRT).expect("the shirt slot fits a packet byte"),
        }],
    );

    let stored = stored_outfit(&mut scene, owner, "summer");
    assert_eq!(
        slot(&stored.outfit.wearables, SHIRT),
        vec![replaced.item],
        "the save reads the rows the viewer's `AgentIsNowWearing` folded into \
         (`AvatarFactoryModule.cs` 1331, assigned back at 1344) and not the \
         look the arrival seated"
    );
    for other in [0usize, 1, 2, 3, 5] {
        assert_eq!(
            slot(&stored.outfit.wearables, other),
            slot(&rows, other),
            "slot {other} the viewer never listed keeps the row it arrived with, \
             as `MergeNowWearing` 1391–1396 leaves it"
        );
    }
    let look = scene.root_look(owner).expect("the seated look");
    assert_eq!(
        slot(&look.outfit.wearables, SHIRT),
        vec![drawn(0x14).item],
        "the look still holds the arrival's shirt, so the stored one cannot have \
         come from it"
    );
}

/// Q899 FIX 2, the second case the review asks for: a clear in the same session
/// as the save. `AgentIsNowWearing` carries `UUID.Zero` for a slot the viewer
/// took something off (`AvatarWearable.Add` 153 ignores it, and the pin's own
/// comment at `AvatarFactoryModule.cs` 1401 says so), so the stored slot is
/// empty and not the row's.
#[test]
fn a_slot_the_viewer_cleared_stays_cleared_in_the_stored_outfit() {
    let rows = arrived_rows(0x14);
    let (mut scene, owner) = owner_with_arrival(rows.clone());

    wear(
        &mut scene,
        owner,
        &[Wearing {
            item: Uuid::nil(),
            slot: u8::try_from(SHIRT).expect("the shirt slot fits a packet byte"),
        }],
    );

    let stored = stored_outfit(&mut scene, owner, "nothing-on-top");
    assert!(
        stored.outfit.wearables[SHIRT].items().is_empty(),
        "the slot the viewer listed with no item is the pin's clear \
         (`AvatarWearable.Add` 153), and the save stored {} items in it",
        stored.outfit.wearables[SHIRT].items().len()
    );
    assert_eq!(
        slot(&stored.outfit.wearables, 0),
        slot(&rows, 0),
        "the clear reached the one slot it named and not the row"
    );
    let look = scene.root_look(owner).expect("the seated look");
    assert_eq!(
        slot(&look.outfit.wearables, SHIRT),
        vec![drawn(0x14).item],
        "the look still holds the shirt the viewer took off"
    );
}

/// Q899 FIX 2 on the clone door: `BotManager.cs` 507–514 reads the owner's own
/// appearance when the door names no outfit, and the bot it seats wears the
/// shirt the viewer replaced and not the one the owner arrived in.
#[test]
fn a_bot_cloned_from_the_owner_wears_the_shirt_the_viewer_replaced() {
    let rows = arrived_rows(0x14);
    let (mut scene, owner) = owner_with_arrival(rows.clone());
    let replaced = drawn(0x21);

    wear(
        &mut scene,
        owner,
        &[Wearing {
            item: replaced.item,
            slot: u8::try_from(SHIRT).expect("the shirt slot fits a packet byte"),
        }],
    );

    let bot = create_bot(
        &mut scene,
        crate::bot::BotCreate {
            first_name: "Probe".to_owned(),
            last_name: "Bot".to_owned(),
            position: [128.0, 128.0, 25.0],
            outfit_name: String::new(),
            script_item: Uuid::nil(),
            owner,
            owned: true,
            sense_as_agent: true,
            bot_door: true,
        },
    )
    .expect("the bot the owner's own appearance builds");
    let seat = scene
        .presences
        .get(&bot)
        .expect("the create seated it")
        .npc
        .as_ref()
        .expect("the NPC seat")
        .look
        .clone();
    assert_eq!(
        slot(&seat.outfit.wearables, SHIRT),
        vec![replaced.item],
        "the seat's look carries the clone the owner's live rows produced \
         (`NPCModule.cs` 211's `new AvatarAppearance(appearance, true)`)"
    );
    assert_eq!(
        seat.outfit.wearables.len(),
        rows.len(),
        "and it is as wide as the row the window was seeded with"
    );
}

// --- Q899 FIX 3: the attachment half -------------------------------------------

/// The point the hat is worn at. It differs from the admission record's `6`
/// below so a save that read the snapshot would fail on the point and not only
/// on the item, and it is the point `attach.rs`'s own case resolves through the
/// chain rather than assumes.
const HAT_POINT: u8 = 5;

/// The hat group's root uuid, drawn for this module as `attach.rs` draws its
/// own.
const HAT_ROOT: u128 = 0x899_0002_2222_4333_8444_5555_5555_5555;

/// The inventory item the hat group carries. `842`'s `FromItemID` is the id the
/// wear writes into the model as the record's item and the id the take-off lifts
/// it by (`DetachAttachment` 724–745 finds the record by item and not by point),
/// so one id is the whole of both directions.
fn hat_item() -> Uuid {
    Uuid::from_u128(0x899_0003_0000_4000_8000_0000_0000_0001)
}

/// The record the look's snapshot carries: the admission's, at a point, an item
/// and an asset the model never holds.
///
/// Every record Ferroan's model holds has a nil asset — the row read carries
/// none (`StoredAttachment` has no asset field, the service writing zero for it
/// at `IAvatarService` 411) and the wear write carries none either, the scene
/// holding no inventory rows for `1409`'s `GetItem` to read
/// (`docs/found/Q571c.md` records both gaps) — so the two copies differ on all
/// three fields at once and a save that read the snapshot fails on each of them
/// rather than on one.
fn arrived_record() -> AttachmentRecord {
    AttachmentRecord {
        point: 6,
        item: Uuid::from_u128(0x899_0004),
        asset: Uuid::from_u128(0x999_0004),
    }
}

/// The stored `_ap_` row the hat arrived with, as the login's read answered it.
fn hat_row() -> StoredAttachment {
    StoredAttachment {
        point: i32::from(HAT_POINT),
        item: Some(hat_item()),
    }
}

/// The record that row lands as in the model — and, the same point and item,
/// the record a session's wear writes and a take-off lifts. `load` appends at
/// the stripped point and passes nil for the asset the row read withholds.
fn hat_record() -> AttachmentRecord {
    AttachmentRecord {
        point: i32::from(HAT_POINT),
        item: hat_item(),
        asset: Uuid::nil(),
    }
}

/// What the login's `getavatar` answered, which is the whole of the difference
/// the attachment half's four causes make. The rig plays both halves the region
/// plays: [`Drain::post`] is what `Request::StoredAttachments` carries and
/// `Request::Arrive` drains, and [`Drain::look`] is the outfit the arriving
/// viewer's link carries — the two the region computes side by side at
/// `circuit_dispatch.rs` 1741–1850 from the one `StoredAppearance`.
enum Drain {
    /// A read that answered with rows. An empty row set is the different answer
    /// the post's own doc names — read, and nothing worn — and not the failed
    /// read below.
    Read(Vec<StoredAttachment>),
    /// Q571g's leg: the `getavatar` failed, the post carried `None`, and the
    /// arrival marked the presence unread.
    Failed,
    /// The grid configures no avatar-service URI, so `avatar.rs` 108 returns
    /// before it fetches and no read ever happened. Q899's review FIX 1 names
    /// this leg and not [`Drain::Failed`], and the two meet at the frame: the
    /// post is the same `None` for both, and that meeting is the fix. What tells
    /// the two cases apart is the cause and not anything the presence can read,
    /// so the rig names it here and `avatar::load`'s own test is the witness that
    /// the empty-URI leg answers `None` and not the empty list it used to.
    NoService,
}

impl Drain {
    /// What the region posted between the attach and the arrival.
    ///
    /// `NoService` and `Failed` post the same `None`, and that meeting is the
    /// fix: a leg that never asked is not a leg that was told nothing, so the
    /// empty-URI leg answers no rows too (`avatar.rs` 108–115) and both leave the
    /// admitted records standing. Before it the no-service leg answered
    /// `Some(vec![])`, the frame took that for an answer and marked the empty
    /// model read, and both doors then substituted the empty model for the
    /// admission the look carried.
    fn post(&self) -> Option<Vec<StoredAttachment>> {
        match self {
            Drain::Read(rows) => Some(rows.clone()),
            Drain::Failed | Drain::NoService => None,
        }
    }

    /// The attachment records the arriving look carries, which is
    /// [`worn_attachments`] over the rows a read that answered **with rows**
    /// projected, and the admitted appearance's records on every leg the review's
    /// FIX leaves standing them.
    ///
    /// The rig lets that answer and [`Drain::post`] disagree on the empty `Read`,
    /// and the disagreement is the witness and not a slip. One region call writes
    /// both — `circuit_dispatch.rs` 1850 takes the look's records from
    /// `login_attachments` and 1903 posts the same `Option` — so in production the
    /// two agree on every leg, and after the region's half of the FIX they agree
    /// on this one at the empty vector. The rig writes the look **before** the
    /// seat, because the seat reads it, and posts the read independently, which is
    /// the shape the review's own first-arrival reproduction used: it "gave the
    /// circuit one item at point 6 and posted a successful empty read". Keeping
    /// them apart is what lets a case say which half a broken expectation came
    /// from — the frame's drain reading the look's records it should have
    /// replaced, or the region's fall-through answering them at all — and the
    /// region's half has its own witness in
    /// `crates/ferroan-region/src/main.rs`'s
    /// `a_record_with_no_attachment_key_answers_none_of_the_admission`.
    fn look(&self) -> Vec<AttachmentRecord> {
        match self {
            Drain::Read(rows) if !rows.is_empty() => worn_attachments(rows),
            Drain::Read(_) | Drain::Failed | Drain::NoService => vec![arrived_record()],
        }
    }
}

/// FIX 3's rig, held so a case reads the store off the scene and not through a
/// request. The two receivers are held for their drop, which is what keeps the
/// scene's senders from meeting a closed channel.
struct HatRig {
    scene: Scene,
    owner: Uuid,
    root: u32,
    _save: tokio::sync::mpsc::Receiver<AppearanceSave>,
    _delete: tokio::sync::mpsc::Receiver<ItemDelete>,
}

/// FIX 3's scene: the hat group admitted over land its owner holds, the owner
/// seated as a root viewer the way [`crate::frame::tests`] seats one and the
/// attachments module installed, and the two worker channels the session's writes
/// post to wired. The look the arrival seats is written **before** the seat,
/// because Q899's review FIX 1 is what the seat reads: `Scene.cs` 3436 hands
/// `CreateAndAddChildScenePresence` the circuit's appearance, so the arrival
/// seeds the presence's model from this look and not from nothing.
///
/// The owner is the attach fixture's own [`wearer`] and not [`Q899_OWNER`],
/// because `attach_group` gives the root its owner id — the id `CanTakeObject`
/// 1977–1978 admits and `842` reads — and the parcel cover has to name the same
/// agent for the take-off's `854` rez gate to answer.
fn hat_scene(drain: Drain) -> HatRig {
    let owner = wearer();
    let mut scene = object_scene(
        vec![attach_group(HAT_ROOT, hat_item())],
        // The viewer cache off, as the attach and detach scenes' is (Q571b).
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(owner, 0)));
    let (save_tx, save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    let (delete_tx, delete_rx) = item_delete_channel();
    scene.delete_tx = Some(delete_tx);
    let seated = drain.look();
    scene.pending_attachments.insert(owner, drain.post());
    open_viewer(&mut scene, owner, true);
    scene.viewers.get_mut(&owner).expect("the seat").link.look = Arc::new(AvatarLook {
        outfit: Outfit {
            wearables: vec![WearableLayers::default(); 6],
            attachments: seated,
        },
        first_name: "Owner".to_owned(),
        last_name: "Resident".to_owned(),
        title: String::new(),
        visual_params: Vec::new(),
        texture: Vec::new(),
        height: 1.8,
        hover: 0.0,
    });
    seat_viewer_root(&mut scene, owner, [64.0, 64.0, 25.0]);
    let (reply, done) = pending();
    assert!(answer(
        Request::AttachmentsConfig {
            config: crate::attachments::AttachmentsModuleConfig {
                enabled: true,
                wear_replaces_all: true,
            },
            inventory_access: true,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        done.blocking_wait().unwrap(),
        "the module is active past the gate"
    );
    let root = root_of_uuid(&scene, Uuid::from_u128(HAT_ROOT));
    HatRig {
        scene,
        owner,
        root,
        _save: save_rx,
        _delete: delete_rx,
    }
}

/// A row a read that arrives late answers with: a point none of this module's
/// other rows names, so the row is the only thing at that point afterwards.
fn shirt_row() -> StoredAttachment {
    StoredAttachment {
        point: 4,
        item: Some(Uuid::from_u128(0x899_0005)),
    }
}

/// The record [`shirt_row`] lands as, and the record a late read's replay leaves
/// beside the session's own.
fn shirt_record() -> AttachmentRecord {
    AttachmentRecord {
        point: 4,
        item: Uuid::from_u128(0x899_0005),
        asset: Uuid::nil(),
    }
}

/// A read that arrives after the session has already changed the outfit: the
/// region posts the rows it read and the presence re-arrives, which is the
/// reconnect and stale-login shape at `circuit_dispatch.rs` 1743's own leg. The
/// re-arrival is the second `Request::Arrive` and **not** another
/// [`seat_viewer_root`], which opens with a `Request::Pose`.
///
/// Pose is a login hold and not a re-arrival, and its keep-branch (17681–17683)
/// leaves an existing presence alone only while that presence is a child the
/// same generation seated. A root this rig's first arrival promoted is not one,
/// so a second Pose takes the else branch and `presences.insert` replaces the
/// presence whole — model, unread flag and the recorded stretch all gone with
/// it — and the read then answers onto an empty list with nothing to replay over
/// it. The four cases below read `[shirt]` where they should read `[shirt,
/// hat]` through that helper, which is a rig that re-seated rather than a seed
/// that did not fire. The pin has no such leg either way: its late read writes
/// rows into the `ScenePresence` it is already on (`AttachmentsModule.cs`
/// 1414) and does not build another.
fn late_read(rig: &mut HatRig, rows: Vec<StoredAttachment>) {
    rig.scene.pending_attachments.insert(rig.owner, Some(rows));
    let (reply, arrive) = pending();
    assert!(answer(
        Request::Arrive {
            agent: rig.owner,
            pose: pose_at([64.0, 64.0, 25.0]),
            look_at: [0.0; 3],
            active_group: None,
            reply,
        },
        &mut rig.scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    arrive.blocking_wait().unwrap();
}

/// A second arrival for an owner whose viewer link is gone: the presence stays
/// rooted and the link does not. This is `Request::Arrive`'s `None` arm's own
/// leg — "an agent with no viewer link seeds the empty list the pin's
/// parameterless constructor holds" — and the one the height read below the drain
/// takes the zero for. The pin's counterpart is `LLLoginService.cs` 1071–1072's
/// `else aCircuit.Appearance = new AvatarAppearance();`, the circuit's appearance
/// replaced by the empty one the parameterless constructor builds
/// (`AvatarAppearance.cs` 190) and not left in place beside it.
///
/// The link is removed and not replaced by an empty look, because the leg under
/// test is the one `scene.viewers` holds no entry for: an empty look is still a
/// look, and the presence would then answer through the viewer gate rather than
/// through the model. [`late_read`] is the same shape with rows posted.
fn arrive_without_a_viewer(rig: &mut HatRig) {
    rig.scene.viewers.remove(&rig.owner);
    rig.scene.pending_attachments.insert(rig.owner, None);
    let (reply, arrive) = pending();
    assert!(answer(
        Request::Arrive {
            agent: rig.owner,
            pose: pose_at([64.0, 64.0, 25.0]),
            look_at: [0.0; 3],
            active_group: None,
            reply,
        },
        &mut rig.scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    arrive.blocking_wait().unwrap();
}

/// The look a bot cloned from the owner was seated with — `BotManager.cs`
/// 507–514's `new AvatarAppearance(ownerSP.Appearance, true)`, the clone door
/// the outfit save's door at 1610 copies through.
fn cloned_look(rig: &mut HatRig) -> Outfit {
    let bot = create_bot(
        &mut rig.scene,
        crate::bot::BotCreate {
            first_name: "Probe".to_owned(),
            last_name: "Bot".to_owned(),
            position: [64.0, 64.0, 25.0],
            outfit_name: String::new(),
            script_item: Uuid::nil(),
            owner: rig.owner,
            owned: true,
            sense_as_agent: true,
            bot_door: true,
        },
    )
    .expect("the bot the owner's own appearance builds");
    rig.scene.presences[&bot]
        .npc
        .as_ref()
        .expect("the NPC seat")
        .look
        .outfit
        .clone()
}

/// The hat on, through the packet the circuit posts (112).
fn wear_hat(rig: &mut HatRig) {
    attach_post(&mut rig.scene, rig.owner, rig.root, HAT_POINT);
}

/// The hat off, through the packet the circuit posts (114).
fn take_off_hat(rig: &mut HatRig) {
    apply(
        Inbound::ObjectDrop {
            agent: rig.owner,
            local_id: rig.root,
        },
        &mut rig.scene,
    );
}

/// The model's records, read off the presence the two doors copy.
fn model_records(rig: &HatRig) -> Vec<AttachmentRecord> {
    rig.scene.presences[&rig.owner]
        .appearance_attachments
        .get_attachments()
}

/// Q899 FIX 3, the adding half the review asks for: the viewer attaches a hat in
/// the session it saves in, and the stored outfit carries the record the wear
/// wrote into the presence's model — its point, its item and its asset alike.
///
/// The base is the admission because **no read answered**, which is the leg the
/// review's FIX leaves it on. The self-review's finding 1 put this case's base
/// here through the empty read, on the strength of `login_attachments` answering
/// the admission for a `Some` that carried no rows; the FIX stops that, so the
/// case names the leg that still lays the base rather than the one that no longer
/// does. `a_read_that_carried_no_rows_honours_the_empty_answer_on_both_halves`
/// is the empty read's own case and
/// `a_wear_before_an_empty_read_survives_it_and_the_arrival_does_not` is the two
/// together.
///
/// The order is `AppearanceAttachments::get_attachments`' own — the pin's
/// enumeration walks the entry array and so the order the keys were inserted
/// (`frame/scene_detach.rs` 153–160) — the seeded point 6 first and the worn
/// point 5 after it, and not a sort by point. `wear_replaces_all` lifts every
/// group at the same point and not at every point (`scene_attachments.rs`
/// 1031), which is why the base survives the wear it precedes.
#[test]
fn a_hat_the_viewer_attached_is_in_the_stored_outfit() {
    let mut rig = hat_scene(Drain::NoService);
    assert_eq!(
        model_records(&rig),
        vec![arrived_record()],
        "no read answered, so the admission lays the base the look already wears: \
         {:?}",
        model_records(&rig)
    );

    wear_hat(&mut rig);

    assert_eq!(
        model_records(&rig),
        vec![arrived_record(), hat_record()],
        "the wear wrote the model through `AttachmentsModule.cs` 1414 and lifted \
         only its own point, so the base survives under it in the array's order"
    );
    let stored = stored_outfit(&mut rig.scene, rig.owner, "huds");
    assert_eq!(
        stored.outfit.attachments,
        vec![arrived_record(), hat_record()],
        "and the save copies that same object (`BotManager.cs` 1610's \
         `new AvatarAppearance(ownerSP.Appearance, true)`) and not the snapshot"
    );
    let look = rig.scene.root_look(rig.owner).expect("the seated look");
    assert_eq!(
        look.outfit.attachments,
        vec![arrived_record()],
        "the snapshot never learns of a wear, so the hat the save carries cannot \
         have come from it; the record the two share is the base both laid"
    );
}

/// Q899 FIX 3, the removing half, and the review's own case: a hat removed after
/// login reappearing in the saved outfit. The hat arrived with the login's rows
/// and the viewer took it off in the same session, so the model is empty and not
/// merely moved — the take-off lifts by item — and the stored outfit holds
/// nothing while the snapshot still carries the record those rows projected.
#[test]
fn a_hat_the_viewer_took_off_is_gone_from_the_stored_outfit() {
    let mut rig = hat_scene(Drain::Read(vec![hat_row()]));
    assert_eq!(
        model_records(&rig),
        vec![hat_record()],
        "the arrival drained the row into the model"
    );
    // `839`'s membership test reads the presence's own list and not the model,
    // so the group the login rezzed is seated in it as `detach.rs`'s scene seats
    // its own.
    assert!(
        rig.scene
            .add_attachment(rig.owner, rig.root, HAT_POINT)
            .is_some(),
        "the hat is worn, which is the list `839` tests"
    );

    take_off_hat(&mut rig);

    assert!(
        model_records(&rig).is_empty(),
        "the take-off lifted the record `859`'s `DetachAttachment` removes: \
         {:?}",
        model_records(&rig)
    );
    let stored = stored_outfit(&mut rig.scene, rig.owner, "hat-off");
    assert!(
        stored.outfit.attachments.is_empty(),
        "the save stored {} records and the hat came back with them",
        stored.outfit.attachments.len()
    );
    let look = rig.scene.root_look(rig.owner).expect("the seated look");
    assert_eq!(
        look.outfit.attachments,
        vec![hat_record()],
        "the snapshot still holds the record the rows projected, which is what \
         `login_attachments` answers when they are not empty, so a door that read \
         the look would store the hat the take-off lifted"
    );
}

/// Q899 FIX 3 on the clone door and on the gate in front of it: the owner's
/// model holds a record the session wrote, the bot cloned from the owner carries
/// it in its seat look, and saving the **bot's** outfit answers that record
/// rather than the bot's own empty model. The bot has no viewer link, so
/// `owned_appearance`'s viewer gate is the whole of what stands between the two,
/// and nothing rezzes an NPC's records until Q899b.
#[test]
fn an_npc_seat_saves_the_records_its_own_look_carries() {
    let mut rig = hat_scene(Drain::Read(vec![hat_row()]));
    let hat = hat_record();

    let bot = create_bot(
        &mut rig.scene,
        crate::bot::BotCreate {
            first_name: "Probe".to_owned(),
            last_name: "Bot".to_owned(),
            position: [64.0, 64.0, 25.0],
            outfit_name: String::new(),
            script_item: Uuid::nil(),
            owner: rig.owner,
            owned: true,
            sense_as_agent: true,
            bot_door: true,
        },
    )
    .expect("the bot the owner's own appearance builds");
    let seat = rig
        .scene
        .presences
        .get(&bot)
        .expect("the create seated it")
        .npc
        .as_ref()
        .expect("the NPC seat")
        .look
        .clone();
    assert_eq!(
        seat.outfit.attachments,
        vec![hat],
        "the clone door read the owner's model and not the admission, so the seat \
         carries the record the session wrote (`NPCModule.cs` 211's \
         `new AvatarAppearance(appearance, true)`)"
    );

    let stored = stored_outfit(&mut rig.scene, bot, "npc-hud");
    assert_eq!(
        stored.outfit.attachments,
        vec![hat],
        "the bot's own model is empty and it has no viewer link, so the gate \
         answers the seat look rather than erasing the records it carries"
    );
}

// --- Q899 review FIX 1 and FIX 3: the one live attachment list ----------------
//
// The four causes below are the review round's own, and the eight cases are
// those four through both doors; the ninth is the read that answered and carried
// no rows, which the self-review found the look and the model disagreed on and
// the review's FIX settles, the tenth is the wear that session made before such a
// read arrived, and the eleventh is the arrival with no viewer link, whose seed
// leg the drain's `None` arm documents and no case walked.
// Every expectation comes from the pin reading one `AvatarAppearance` off the
// presence: `Scene.cs` 3436 and `ScenePresence.cs` 1239 seat the circuit's
// appearance as the model's seed, `AttachmentsModule.cs` 1414 and 859 write and
// lift on it whatever state the read is in, and `BotManager.cs` 1610 and
// 507–514 copy it with no flag in front of them.

/// The review's FIX 1 through the save door, in the review's own words: an owner
/// seated with an admitted point-6 attachment who saves before any change got an
/// empty list back. The grid configures no avatar-service URI, so the login
/// fetches nothing at all and the admission the region projected is the whole of
/// what the owner is wearing.
#[test]
fn a_grid_with_no_avatar_service_keeps_the_admission_in_the_stored_outfit() {
    let mut rig = hat_scene(Drain::NoService);

    let stored = stored_outfit(&mut rig.scene, rig.owner, "no-service");
    assert_eq!(
        stored.outfit.attachments,
        vec![arrived_record()],
        "the save copies the presence's one appearance (`BotManager.cs` 1610's \
         `new AvatarAppearance(ownerSP.Appearance, true)`) and the arrival seeded \
         that object with the admission, so the list is not empty"
    );
    assert!(
        rig.scene.presences[&rig.owner].attachments_unread,
        "no read happened, so the post carried `None` and not the empty `Some` an \
         answered read leaves: `avatar.rs` 108 returns before it fetches when the \
         grid configures no URI, and a leg that never asked is not a leg that was \
         told nothing"
    );
    assert_eq!(
        model_records(&rig),
        vec![arrived_record()],
        "the model holds the admission the look carried and not the empty set the \
         no-service leg used to mark read"
    );
    let look = rig.scene.root_look(rig.owner).expect("the seated look");
    assert_eq!(
        look.outfit.attachments,
        vec![arrived_record()],
        "the look still holds what the region seated, so the two copies of the one \
         appearance agree"
    );
}

/// FIX 1 through the clone door: the same no-service leg, and `BotManager.cs`
/// 507–514 copies the presence's appearance for a bot create rather than the
/// outfit store's row.
#[test]
fn a_grid_with_no_avatar_service_keeps_the_admission_in_the_cloned_bot() {
    let mut rig = hat_scene(Drain::NoService);

    let seat = cloned_look(&mut rig);
    assert_eq!(
        seat.attachments,
        vec![arrived_record()],
        "the clone door reads the owner's live appearance and not an empty model, \
         so the bot it seats wears what the owner arrived wearing"
    );
    assert!(
        rig.scene.presences[&rig.owner].attachments_unread,
        "and the leg is the no-service one, whose seed is the whole of the answer"
    );
}

/// Self-review finding 1 and the review's FIX on it: the read answered and
/// carried no rows, with no session change on top of it. This is the `NoService`
/// case's twin and not the same leg — the post carries `Some(vec![])` and not
/// `None` — and the empty vector is now the whole of the answer rather than a
/// silence the admission stands in for, so the save, the model and the clone all
/// carry none. The flag is what still tells the two legs apart and both legs
/// write it: an answer is an answer for the write-back whatever it holds.
///
/// The seated look still carries [`arrived_record`], because [`Drain::look`] lets
/// the look and the post disagree on this leg and the look is the region's half
/// of the answer. The model carrying none beside it is the frame's half, and a
/// model holding the record would be the seed the drain used to lay.
#[test]
fn a_read_that_carried_no_rows_honours_the_empty_answer_on_both_halves() {
    let mut rig = hat_scene(Drain::Read(Vec::new()));

    let stored = stored_outfit(&mut rig.scene, rig.owner, "no-rows");
    assert_eq!(
        stored.outfit.attachments,
        Vec::new(),
        "the save copies the presence's one object (`BotManager.cs` 1610's \
         `new AvatarAppearance(ownerSP.Appearance, true)`), which the arrival \
         cleared to the answer the service gave, so the resident's last \
         attachment does not come back through the next save"
    );
    assert!(
        !rig.scene.presences[&rig.owner].attachments_unread,
        "and the leg is still an answer for the write-back, `Some(vec![])` being \
         what `answered_with_no_rows` posts, so the save carries this list and not \
         `None`"
    );
    assert_eq!(
        model_records(&rig),
        Vec::new(),
        "the model holds the empty answer and not the admission the look carried: \
         {:?}",
        model_records(&rig)
    );
    assert_eq!(
        cloned_look(&mut rig).attachments,
        Vec::new(),
        "and the clone door reads the same object (`BotManager.cs` 507–514), so \
         the bot it seats wears nothing the service did not report"
    );
    let look = rig.scene.root_look(rig.owner).expect("the seated look");
    assert_eq!(
        look.outfit.attachments,
        vec![arrived_record()],
        "the look the rig seated before the seat, which the model did not take: \
         the two posts disagree on this leg by design (`Drain::look`'s doc), and \
         `crates/ferroan-region/src/main.rs`'s \
         `a_record_with_no_attachment_key_answers_none_of_the_admission` is the \
         witness that the look's own half answers none too"
    );
}

/// The review's FIX and Q887's reconcile in one case: a hat worn in a session no
/// read ever answered, and then a read that arrives and carries no rows. The base
/// the read returns is empty, so the stretch is replayed over nothing and the hat
/// is the whole of what the resident wears afterwards — and the admission is not,
/// because the seed the drain used to lay put it back over the base the session
/// had already replaced.
///
/// This is `a_late_read_after_a_wear_keeps_the_wear_on_top_of_the_rows` with the
/// rows emptied, and the two differ in what the base is: that case's is the shirt
/// its read brought and the hat is the change on top of it, and this one's is
/// nothing at all, which is the only reading of "reconcile session changes over
/// the returned base" in which the returned base carries nothing to reconcile
/// against. The flag is written the same way by both.
#[test]
fn a_wear_before_an_empty_read_survives_it_and_the_arrival_does_not() {
    let mut rig = hat_scene(Drain::NoService);

    wear_hat(&mut rig);
    late_read(&mut rig, vec![]);

    assert_eq!(
        model_records(&rig),
        vec![hat_record()],
        "the empty answer clears the model and the stretch replays the session's \
         own wear over it, so the arrival the seed used to lay is gone and the hat \
         is not: {:?}",
        model_records(&rig)
    );
    assert!(
        !rig.scene.presences[&rig.owner].attachments_unread,
        "the late read is an answer whatever it carried, so the stretch it replayed \
         ends here"
    );
    let stored = stored_outfit(&mut rig.scene, rig.owner, "empty-late-read");
    assert_eq!(
        stored.outfit.attachments,
        vec![hat_record()],
        "and the save, fired after the read, stores the list the wearer left and \
         not the admission beside it"
    );
}

/// The review's FIX 3 through the save door: a hat worn after a failed read,
/// confirmed in the model, and saved in the same session. The unread flag used
/// to stand the model down and let the admission answer, which dropped the hat;
/// the pin applies the wear to the presence's own appearance at
/// `AttachmentsModule.cs` 1414 whatever state the read is in, and copies that
/// object at 1610.
#[test]
fn a_hat_worn_after_a_failed_login_read_is_in_the_stored_outfit() {
    let mut rig = hat_scene(Drain::Failed);

    wear_hat(&mut rig);

    let stored = stored_outfit(&mut rig.scene, rig.owner, "unread");
    assert_eq!(
        stored.outfit.attachments,
        vec![arrived_record(), hat_record()],
        "the save copies the one appearance, which holds the admission the arrival \
         seeded and the record the wear wrote into it"
    );
    assert!(
        rig.scene.presences[&rig.owner].attachments_unread,
        "the leg is a failed read: the flag is still set, and it decides only what \
         gets written back to the service and not what the copy answers"
    );
    assert_eq!(
        model_records(&rig),
        vec![arrived_record(), hat_record()],
        "the model is the appearance the pin copies and not the delta beside it"
    );
}

/// FIX 3 through the clone door: the same session, and the bot the owner cloned
/// wears the admission and the hat both.
#[test]
fn a_hat_worn_after_a_failed_login_read_is_in_the_cloned_bot() {
    let mut rig = hat_scene(Drain::Failed);

    wear_hat(&mut rig);

    let seat = cloned_look(&mut rig);
    assert_eq!(
        seat.attachments,
        vec![arrived_record(), hat_record()],
        "the clone door reads the same object the save door does, seed and wear \
         alike, and the unread flag stands in front of neither"
    );
}

/// The manager's (c) on the adding side: every wear writes the list at once
/// whatever state the read is in, and a read that arrives later replaces the
/// admitted base with its own rows and keeps the session's changes on top. The
/// late read here answers a point the session never touched, so the shirt is the
/// base and the hat is the change the replay puts back over it.
#[test]
fn a_late_read_after_a_wear_keeps_the_wear_on_top_of_the_rows() {
    let mut rig = hat_scene(Drain::NoService);

    wear_hat(&mut rig);
    late_read(&mut rig, vec![shirt_row()]);

    assert_eq!(
        model_records(&rig),
        vec![shirt_record(), hat_record()],
        "the read replaced the admitted base — the seed is gone and the shirt took \
         its place — and the stretch the unread leg recorded replayed the hat over \
         it (`AttachmentChanges::reconcile`, then `clear`)"
    );
    assert!(
        !rig.scene.presences[&rig.owner].attachments_unread,
        "the late read is an answer, so the stretch it replayed ends here"
    );
    let stored = stored_outfit(&mut rig.scene, rig.owner, "late-wear");
    assert_eq!(
        stored.outfit.attachments,
        vec![shirt_record(), hat_record()],
        "and the save, fired after the read, stores the list the wearer left"
    );
}

/// (c) on the adding side through the clone door.
#[test]
fn a_late_read_after_a_wear_keeps_the_wear_in_the_cloned_bot() {
    let mut rig = hat_scene(Drain::NoService);

    wear_hat(&mut rig);
    late_read(&mut rig, vec![shirt_row()]);

    let seat = cloned_look(&mut rig);
    assert_eq!(
        seat.attachments,
        vec![shirt_record(), hat_record()],
        "the clone reads the list the late read left, the rows as its base and the \
         session's wear on top"
    );
}

/// The manager's (c) on the removing side, and the case that makes the removal
/// observable: the late read answers the hat's **own** row, so a replay that did
/// not carry the take-off would bring the hat back and the save would store it.
/// `AttachmentsModule.cs` 859's `DetachAttachment` lifts on the unread leg too,
/// the take-off is recorded, and the read replaces the base without lifting it.
#[test]
fn a_late_read_after_a_removal_keeps_the_removal_on_top_of_the_rows() {
    let mut rig = hat_scene(Drain::NoService);

    wear_hat(&mut rig);
    take_off_hat(&mut rig);
    late_read(&mut rig, vec![hat_row()]);

    assert_eq!(
        model_records(&rig),
        Vec::<AttachmentRecord>::new(),
        "the read brought the hat's row back and the stretch's take-off lifted it \
         again, and the admitted record went with the base the read replaced"
    );
    let stored = stored_outfit(&mut rig.scene, rig.owner, "late-removal");
    assert!(
        stored.outfit.attachments.is_empty(),
        "the save stored {} records and the hat came back with them",
        stored.outfit.attachments.len()
    );
}

/// (c) on the removing side through the clone door.
#[test]
fn a_late_read_after_a_removal_keeps_the_removal_in_the_cloned_bot() {
    let mut rig = hat_scene(Drain::NoService);

    wear_hat(&mut rig);
    take_off_hat(&mut rig);
    late_read(&mut rig, vec![hat_row()]);

    let seat = cloned_look(&mut rig);
    assert!(
        seat.attachments.is_empty(),
        "the clone wears what the owner wears, and the owner wears nothing: {} \
         records came back with the hat's row",
        seat.attachments.len()
    );
}

/// The eleventh case, and the leg no rig above walked: every one of them seats its
/// owner as a viewer, so every arrival here so far had a look to seed from. The
/// link is gone, the presence stays rooted, the post answers `None` again, and
/// the model comes back empty rather than keeping what it holds — the pin's
/// `LLLoginService.cs` 1071–1072 `else aCircuit.Appearance = new
/// AvatarAppearance();`, the parameterless constructor's empty dictionary (190)
/// standing in for the circuit's appearance and not beside it.
///
/// The second self-review round's finding 3 is this leg, and its own words ask
/// for the mutation: with the arm back behind an `if let` and no `else` — the
/// shape `18373e76d6` removed and the hoist's `unwrap_or_default` replaced — the
/// case reads `[admission, hat]` where it should read nothing.
#[test]
fn an_arrival_with_no_viewer_link_replaces_the_model_with_nothing() {
    let mut rig = hat_scene(Drain::Failed);

    wear_hat(&mut rig);
    assert_eq!(
        model_records(&rig),
        vec![arrived_record(), hat_record()],
        "the failed read left the admission the look carried and the wear wrote \
         the hat on top of it: the two records the leg below has to replace"
    );

    arrive_without_a_viewer(&mut rig);

    assert_eq!(
        model_records(&rig),
        Vec::<AttachmentRecord>::new(),
        "an agent with no viewer link has no records to seed, so the leg replaces \
         the model with the empty list the pin's parameterless constructor holds \
         rather than leaving the session's wear in place"
    );
    assert!(
        rig.scene.presences[&rig.owner].attachments_unread,
        "the post was still `None`, so the flag stands as it did: the leg decides \
         the write-back and the recording of the wearer's own changes, and the \
         model is read whatever it holds"
    );
}
