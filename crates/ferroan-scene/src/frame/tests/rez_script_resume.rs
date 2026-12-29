// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q897's (P5.103a) group-wide resume, at the frame's own door: a new script
//! put into an object's Contents resumes the scripts already in that linkset,
//! and a script owed an owner change hears it.
//!
//! The pin is `Scene.Inventory.cs` 2739 (`part.ParentGroup.ResumeScripts()`, the
//! last act `RezNewScript` runs before it returns the part at 2741) over
//! `SceneObjectGroup.Inventory.cs` 604-612 (the disabled-region guard at 606 and
//! the walk over every part at 609-611) over `SceneObjectPartInventory.cs`
//! 1999-2034 (the engines at 2001, the `m_scripts.Values` snapshot at 2011, the
//! resume's answer gating the post at 2024-2025, `changed(CHANGED_OWNER)` at
//! 2027-2029 and the clear at 2030), at the revision Pin10 names. The writer of
//! the word this reads is `ChangeInventoryOwner`'s `item.OwnerChanged = true`
//! (254), set for **every** item and not only the ones whose owner moved.
//!
//! [`Scene::apply_rez_new_script`] is the act under test and
//! `frame/scene_rez_new_script.rs`'s `resume_group_scripts` is the walk, so both
//! are reached here through the frame's real doors: a `TerrainFrame` with a live
//! script thread, the sibling started through `start_region_script` on a source
//! of this file's own, and the new script through
//! [`TerrainFrame::rez_new_script_apply`] — the round trip the region's
//! new-script worker makes. `held_region_start.rs` beside this file holds the
//! arrangement these two tests borrow: the frame, the thread, the pump and the
//! sink.
//!
//! What the discrimination is. The sibling enters with the pending word already
//! on it, which is the state an owner change leaves and no resume has spent, and
//! the only act after that is the new script's rez. So the `changed` the sibling
//! hears can come from nowhere else: the start's own `state_entry` says a
//! different thing, and Q757's owner-change post is not on this path because the
//! word was written before the frame opened and not by a packet. A frame that
//! started the new item alone — the shape the review found — says nothing here
//! and this file is red on it.
//!
//! The second half is the clear at 2030 and is read back from the store rather
//! than heard: after the walk the group holds no pending item, so a second rez
//! posts nothing. Both halves are the store's own answer and not a sink's, so
//! neither depends on the script thread's timing.
//!
//! The disabled-region guard at 606 is the third test, and it is the store's
//! answer again: with scripts off the walk returns above the parts, so the owed
//! word survives the rez untouched. That test starts no sibling and posts
//! nothing, and its witness is the flag and not an event.

use super::*;

use ferroan_scripting::RegionNote;

use crate::rez_script::RezScriptJob;

/// The bound the settle waits under, as `held_region_start`'s is: one drive of
/// one say, and a session that never speaks is a failure to report and not a
/// slow machine.
const SETTLE: Duration = Duration::from_secs(30);

/// The quiet window the negative half waits through. A post the walk made would
/// have arrived inside the first passes, so what the window collects is the
/// silence the cleared flag owes and not a script that has not run yet.
const QUIET: Duration = Duration::from_millis(500);

/// The sibling's script. `state_entry` says what the start owes and `changed`
/// says the mask it was given, the shape `changed_flags.rs` beside this file
/// uses. Naming the mask is what tells the resume's post apart from every other
/// `changed` the start and the store can raise: the walk posts
/// `Changed.OWNER`'s 128 (`SceneObjectPart.cs` 57) and nothing else on this path
/// does, so a line reading `sibling changed 128` is 2028's and no other.
const SIBLING_SOURCE: &[u8] =
    b"default { state_entry() { llSay(0, \"sibling entered\"); } changed(integer c) { llSay(0, \"sibling changed \" + (string)c); } }";

/// What the resume posts, spoken: `Changed.OWNER`'s 128 through the sibling's
/// `changed` handler.
const OWNER_CHANGED: &str = "sibling changed 128";

/// The four uuids this row needs, drawn from a run no fixture carries and none
/// of them the zero the pin's `UUID.Zero` is: the agent the new script's packet
/// names, the stranger the sibling's owner moved to, the prim both scripts live
/// in, and the sibling's own item.
const AGENT: u128 = 0x897b_0000_0000_0000_0000_0000_0000_0001;
const STRANGER: u128 = 0x897b_0000_0000_0000_0000_0000_0000_0002;
const PART: u128 = 0x897b_0000_0000_0000_0000_0000_0000_0003;
const SIBLING: u128 = 0x897b_0000_0000_0000_0000_0000_0000_0004;
/// The owner the prim and its item started at, which the walk's arrangement
/// moves to [`STRANGER`]: 246-251 writes the old owner into `LastOwnerID` and
/// the new one over it, and an item already owned by the stranger would leave
/// that write unwitnessed.
const ORIGINAL: u128 = 0x897b_0000_0000_0000_0000_0000_0000_0005;

/// The new script's name, which no case in this file reuses: `AddInventoryItem`
/// refuses a name the part already holds
/// (`SceneObjectPartInventory.cs` 1072-1108's own test), and the sibling's row
/// is named for what it is.
const NEW_SCRIPT_NAME: &str = "q897 resume sibling";

/// A frame with one prim holding the sibling LSL item, admitted with the
/// owner's word already on it.
///
/// The word is written by the pin's own writer and not by hand:
/// `crate::object_owner::change_inventory_owner` is `ChangeInventoryOwner`'s
/// port and sets `item.OwnerChanged = true` for every item as 254 does, so the
/// arrangement below is the state a real owner change leaves and no resume has
/// spent. The part's owner moves to the stranger and the item's owner with it,
/// which is what 246-251 does.
fn frame_with_owed_sibling() -> TerrainFrame {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(PART);
    part.name = "q897 resume prim".to_owned();
    part.owner_id = Uuid::from_u128(ORIGINAL);
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(SIBLING);
    row.name = "q897 sibling".to_owned();
    row.inv_type = INV_TYPE_LSL;
    row.owner_id = Uuid::from_u128(ORIGINAL);
    // The stored Running flag on, as `held_region_start`'s admitted item is: a
    // held one owes its `state_entry` and says nothing until the owner ticks
    // the box, and this row needs the sibling running to hear anything.
    row.running = true;
    part.items.push(row);
    // 254, for every item in the loop and not only the moved one's.
    crate::object_owner::change_inventory_owner(&mut part, Uuid::from_u128(STRANGER));
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .expect("a region with no heightmap still starts a frame")
}

/// The new script's job: the pin's `itemBase` for a zero item id, which
/// `Scene.RezScript` (2579) sends to `RezNewScript` and not to
/// `RezScriptFromAgentInventory`. The masks and flags are the recording's own
/// shape, `0x0010_0001` over `DEFAULT_SCRIPT_ASSET` the way
/// `rez_script.rs`'s row test builds one.
fn new_script_job(agent: Uuid, part: Uuid, name: &str) -> RezScriptJob {
    RezScriptJob {
        agent,
        item_id: Uuid::nil(),
        part,
        name: name.to_owned(),
        description: String::new(),
        inv_type: INV_TYPE_LSL,
        asset_type: 10,
        owner: agent,
        creator: agent,
        group: Uuid::nil(),
        base_permissions: 0x1fff_ffff,
        current_permissions: 0,
        everyone_permissions: 0,
        next_permissions: 0,
        flags: 0x0010_0001,
        creation_date: 1_700_000_000,
    }
}

/// The prim's local id, the key the store's door takes, as `held_region_start`'s
/// `local_of` reads it.
fn local_of(frame: &TerrainFrame, part_id: Uuid) -> u32 {
    frame
        .objects
        .groups
        .iter()
        .flat_map(|group| group.parts.iter())
        .find(|part| part.uuid == part_id)
        .map(|part| part.local_id)
        .expect("the frame stored the part")
}

/// The group's owed items, read through the store's own walk and not through an
/// event: `SceneObjectPartInventory.cs` 2011's `m_scripts.Values` filtered to
/// the rows whose pending owner change is still up. Empty is the state 2030
/// leaves every item it cleared.
fn owed(frame: &TerrainFrame, local_id: u32) -> Vec<Uuid> {
    frame.objects.owner_changed_scripts(local_id)
}

/// The sibling's stored Running flag, as `held_region_start`'s `running_of`
/// reads it, and the read this file's own arrangement is checked with: a row
/// the walk never reached still carries the word it was admitted with.
fn owed_word(frame: &TerrainFrame, local_id: u32, item_id: Uuid) -> bool {
    let view = frame
        .objects
        .view(local_id)
        .expect("the frame stores the part");
    view.part
        .items
        .iter()
        .find(|row| row.item_id == item_id)
        .map(|row| row.owner_changed)
        .expect("the stored part holds the sibling")
}

/// Drains the sink into what the scripts said on channel 0.
fn drain(rx: &Receiver<RegionNote>) -> Vec<String> {
    let mut said = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(says) => {
                for say in says {
                    assert_eq!(say.channel, 0, "the script spoke off channel 0");
                    said.push(String::from_utf8_lossy(&say.message).into_owned());
                }
            }
            RegionNote::Ran(_) => {}
            other => panic!("the session reported {other:?}"),
        }
    }
    said
}

/// Pumps the scheduler and drains the sink until `done` holds of what has been
/// handed over, or the bound passes — `held_region_start`'s pump, for the two
/// events this row tells apart.
fn settle(
    thread: &ScriptThread,
    rx: &Receiver<RegionNote>,
    done: impl Fn(&[String]) -> bool,
    why: &str,
) -> Vec<String> {
    let deadline = Instant::now() + SETTLE;
    let mut said = Vec::new();
    loop {
        let report = thread.set_region_clock(None).expect("the pump runs");
        assert!(
            !report.capped,
            "the drain hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
        said.extend(drain(rx));
        if done(&said) {
            return said;
        }
        assert!(
            Instant::now() < deadline,
            "{why} within the bound; the sink had {said:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Pumps for the quiet window and returns everything the sink handed over in
/// it, which is empty when the walk posted nothing.
fn quiet(thread: &ScriptThread, rx: &Receiver<RegionNote>) -> Vec<String> {
    let deadline = Instant::now() + QUIET;
    let mut said = Vec::new();
    while Instant::now() < deadline {
        let report = thread.set_region_clock(None).expect("the pump runs");
        assert!(
            !report.capped,
            "the drain hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
        said.extend(drain(rx));
        std::thread::sleep(Duration::from_millis(5));
    }
    said
}

/// The thread the frame opened, as `held_region_start`'s `thread_of` reads it.
fn thread_of(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .expect("the frame answers for its thread")
        .blocking_wait()
        .expect("the frame answers")
        .expect("the frame opened with a script thread")
}

/// The rez the region's worker makes: the gate and the write, on the frame
/// thread, answering the seed to start. The seed is asserted present because a
/// stopped answer means the act never reached the walk at 2739 and the event
/// below would be missing for the wrong reason.
fn rez_new_script(frame: &TerrainFrame, name: &str) -> crate::rez_script::RezScriptAnswer {
    let part_id = Uuid::from_u128(PART);
    let agent = Uuid::from_u128(AGENT);
    let job = new_script_job(agent, part_id, name);
    frame
        .rez_new_script_apply(agent, job)
        .expect("the frame carries the arm the region's worker posts to")
        .blocking_wait()
        .expect("the frame answers the gate and the write")
}

/// A new script into a prim whose sibling script is owed an owner change: the
/// sibling hears `changed(CHANGED_OWNER)`, the store holds nothing owed after
/// the walk, and a second rez into the same prim hears nothing at all.
#[test]
fn a_new_script_rez_resumes_the_sibling_owed_its_owner_change() {
    let frame = frame_with_owed_sibling();
    let thread = thread_of(&frame);
    let part_id = Uuid::from_u128(PART);
    let sibling = Uuid::from_u128(SIBLING);
    let local_id = local_of(&frame, part_id);

    // The arrangement is checked before the act: the word is on the row and the
    // store's own walk names the item. A frame that never wrote it would make
    // every assertion below vacuous.
    assert!(
        owed_word(&frame, local_id, sibling),
        "the sibling was admitted without the pin's 254 word"
    );
    assert_eq!(
        owed(&frame, local_id),
        vec![sibling],
        "the store's walk names the sibling and nothing else"
    );

    let (tx, rx) = mpsc::channel();
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: sibling,
                part_id,
                asset_id: Uuid::nil(),
            },
            SIBLING_SOURCE,
            true,
            Box::new(move |note| {
                let _ = tx.send(note);
            }),
            shipped_layout(),
        )
        .expect("the frame carries the start")
        .blocking_wait()
        .expect("the frame answers the start");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the sibling is running, so its start is not held: {outcome:?}"
    );
    let before = settle(
        &thread,
        &rx,
        |said| said.iter().any(|s| s == "sibling entered"),
        "the sibling's state_entry",
    );
    assert_eq!(
        before.iter().filter(|s| *s == "sibling entered").count(),
        1,
        "the start ran the state_entry twice: {before:?}"
    );
    assert!(
        !before.iter().any(|s| s == OWNER_CHANGED),
        "the sibling heard the owner change before anything rez'd it: {before:?}"
    );

    // 2739, through the door the region's worker makes.
    let answer = rez_new_script(&frame, NEW_SCRIPT_NAME);
    assert!(
        answer.seed.is_some(),
        "the act stored nothing, so the walk at 2739 never ran: {answer:?}"
    );

    // 2027-2029: the sibling hears the owner change the walk posted, and the
    // mask it is told is `Changed.OWNER`'s 128 and not another bit. The add's
    // own `Changed.INVENTORY` (1104, posted at `apply_rez_new_script`'s landed
    // arm) reaches the same handler as a 1, which is what makes the mask the
    // thing this test reads and not the event's arrival.
    let after = settle(
        &thread,
        &rx,
        |said| said.iter().any(|s| s == OWNER_CHANGED),
        "the sibling's owner-change event",
    );
    assert_eq!(
        after.iter().filter(|s| *s == OWNER_CHANGED).count(),
        1,
        "the walk posted the owner change twice: {after:?}"
    );
    assert!(
        !after.iter().any(|s| s == "sibling entered"),
        "the resume re-ran the sibling's state_entry: {after:?}"
    );

    // 2030, read from the store: the walk cleared the word it posted.
    assert!(
        owed(&frame, local_id).is_empty(),
        "the walk left the sibling owed after posting it: {:?}",
        owed(&frame, local_id)
    );
    assert!(
        !owed_word(&frame, local_id, sibling),
        "the sibling's stored word survived the walk"
    );

    // A second rez into the same prim posts nothing, because the word is gone.
    let second = rez_new_script(&frame, "q897 resume sibling two");
    assert!(
        second.seed.is_some(),
        "the second act stored nothing either: {second:?}"
    );
    let extra = quiet(&thread, &rx);
    assert!(
        !extra.iter().any(|s| s == OWNER_CHANGED),
        "the second rez posted an owner change to a script no longer owed: {extra:?}"
    );
}

/// A region with scripts off walks nothing: `SceneObjectGroup.Inventory.cs`
/// 606-607 returns above the parts, so the owed word survives the rez and the
/// store's walk still names the item.
#[test]
fn a_region_with_scripts_off_leaves_the_owed_word_alone() {
    let frame = frame_with_owed_sibling();
    let part_id = Uuid::from_u128(PART);
    let sibling = Uuid::from_u128(SIBLING);
    let local_id = local_of(&frame, part_id);

    let state = frame
        .write_region_debug(true, false, false)
        .expect("the frame carries the estate debug write")
        .blocking_wait()
        .expect("the frame answers the write");
    assert!(
        !state.scripts_enabled,
        "the region's scripts are still on: {state:?}"
    );

    let answer = rez_new_script(&frame, NEW_SCRIPT_NAME);
    assert!(
        answer.seed.is_some(),
        "the act stored nothing, so this reads a refusal and not the guard: {answer:?}"
    );

    assert!(
        owed_word(&frame, local_id, sibling),
        "the walk ran above the guard and cleared a word 606 owes it"
    );
    assert_eq!(
        owed(&frame, local_id),
        vec![sibling],
        "the store's walk no longer names the sibling the guard should have left"
    );
}
