// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q899 FIX 2: the two doors that copy the owner's appearance read the presence
//! and not the look the arrival seated.
//!
//! `BotManager.cs` has one appearance per presence and no second copy of it.
//! 507–514 clones `ownerSP.Appearance` for a bot create, 1610 copies it into
//! the outfit store for `SaveOutfitToDatabase`, and both read the object the
//! viewer's own packets have been writing all session: `AgentIsNowWearing`
//! merges into it at `AvatarFactoryModule.cs` 1331 and assigns the merged
//! result back at 1344, two statements before the module's own queue call.
//!
//! Ferroan keeps that one object in three places — the look the arrival seated,
//! the wearable rows [`crate::outfit_window::OutfitWindow`] folds the viewer's
//! packets into, and the presence's own attachment model — and the two doors
//! used to read only the first, so a shirt the viewer replaced and a slot the
//! viewer cleared both came back in the saved outfit and in every bot cloned
//! from the owner. [`Scene::owned_appearance`] is the read both now take.
//!
//! The rig is a hand-built [`Scene`] and not a [`TerrainFrame`]: both doors and
//! the fold are `Scene` methods, so the three writes the pin makes in one
//! session happen here in one thread with no queue between them, and the store
//! is read back off the scene rather than through a request. Every test also
//! asserts the look's own snapshot still holds the arrival's outfit, which is
//! what makes the comparison mean anything — a door that read the look would
//! agree with the snapshot and disagree with the fold.

use super::*;

use crate::now_wearing::Wearing;
use crate::outfit::Outfit;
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
