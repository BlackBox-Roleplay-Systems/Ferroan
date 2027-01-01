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

use super::attach::{attach_group, attach_post, root_of_uuid, wearer};
use super::*;

use crate::attachments::StoredAttachment;
use crate::now_wearing::Wearing;
use crate::outfit::{AttachmentRecord, Outfit};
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
/// arrival (`circuit_dispatch.rs` 1825 over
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

/// What the region posted between the attach and the arrival, which
/// [`Request::StoredAttachments`] carries and `Request::Arrive` drains into the
/// presence it builds.
enum Drain {
    /// A read that answered. An empty row set is the different answer the post's
    /// own doc names — read, and nothing worn — and not the failed read below.
    Read(Vec<StoredAttachment>),
    /// Q571g's leg: the `getavatar` failed, the post carried `None`, and the
    /// arrival marked the presence unread with an empty model.
    Failed,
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
/// post to wired. The look the arrival seated is then overwritten with the
/// admission every case below compares against.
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
    scene.pending_attachments.insert(
        owner,
        match drain {
            Drain::Read(rows) => Some(rows),
            Drain::Failed => None,
        },
    );
    open_viewer(&mut scene, owner, true);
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
    scene.viewers.get_mut(&owner).expect("the seat").link.look = Arc::new(AvatarLook {
        outfit: Outfit {
            wearables: vec![WearableLayers::default(); 6],
            attachments: vec![arrived_record()],
        },
        first_name: "Owner".to_owned(),
        last_name: "Resident".to_owned(),
        title: String::new(),
        visual_params: Vec::new(),
        texture: Vec::new(),
        height: 1.8,
        hover: 0.0,
    });
    let root = root_of_uuid(&scene, Uuid::from_u128(HAT_ROOT));
    HatRig {
        scene,
        owner,
        root,
        _save: save_rx,
        _delete: delete_rx,
    }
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
/// wrote into the presence's model — its point, its item and its asset alike —
/// and not the admission the look still holds.
#[test]
fn a_hat_the_viewer_attached_is_in_the_stored_outfit() {
    let mut rig = hat_scene(Drain::Read(Vec::new()));
    assert!(
        model_records(&rig).is_empty(),
        "the read answered and carried nothing worn, so the model starts empty: \
         {:?}",
        model_records(&rig)
    );

    wear_hat(&mut rig);

    assert_eq!(
        model_records(&rig),
        vec![hat_record()],
        "the wear wrote the model through `AttachmentsModule.cs` 1414"
    );
    let stored = stored_outfit(&mut rig.scene, rig.owner, "huds");
    assert_eq!(
        stored.outfit.attachments,
        vec![hat_record()],
        "and the save copies that same object (`BotManager.cs` 1610's \
         `new AvatarAppearance(ownerSP.Appearance, true)`) and not the snapshot"
    );
    let look = rig.scene.root_look(rig.owner).expect("the seated look");
    assert_eq!(
        look.outfit.attachments,
        vec![arrived_record()],
        "the snapshot still holds the admission at a point, an item and an asset \
         of its own, so none of the three the save stored can have come from it"
    );
}

/// Q899 FIX 3, the removing half, and the review's own case: a hat removed after
/// login reappearing in the saved outfit. The hat arrived with the login's rows
/// and the viewer took it off in the same session, so the model is empty and not
/// merely moved — the take-off lifts by item — and the stored outfit holds
/// nothing while the snapshot still carries the admission.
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
        vec![arrived_record()],
        "the snapshot still holds the admission, so the empty answer cannot have \
         come from it"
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

/// Q899 FIX 3 on the second gate: the login's `getavatar` failed, so the arrival
/// marked the presence unread and its model holds only what the session did,
/// while the look holds the admitted appearance the region fell through to. The
/// overlay stands down on that leg and the snapshot answers, because the model
/// there is not the appearance the pin would have copied but the delta
/// [`crate::frame::attachment_changes::AttachmentChanges`] records beside it —
/// and the pin reaches no such leg at all, a failed read throwing and the
/// `catch` at `LLLoginService.cs` 691–696 logging the agent out.
#[test]
fn a_hat_worn_after_a_failed_login_read_leaves_the_admission_in_the_stored_outfit() {
    let mut rig = hat_scene(Drain::Failed);
    assert!(
        rig.scene.presences[&rig.owner].attachments_unread,
        "the arrival marked the presence unread, which is the gate's own mark"
    );

    wear_hat(&mut rig);

    assert_eq!(
        model_records(&rig),
        vec![hat_record()],
        "the wear wrote the model, and the pin would have written the presence's \
         own appearance with it"
    );
    let stored = stored_outfit(&mut rig.scene, rig.owner, "unread");
    assert_eq!(
        stored.outfit.attachments,
        vec![arrived_record()],
        "the model on this leg is the delta's own and not the appearance the pin \
         copies, so the gate stands it down and the admission answers"
    );
}
