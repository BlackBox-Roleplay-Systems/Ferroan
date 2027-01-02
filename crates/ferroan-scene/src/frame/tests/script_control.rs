// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q846 (P4.11a) — the viewer's three script-control packets on the frame's own
//! doors, over a real script thread.
//!
//! The bodies are `Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs`
//! 3561–3579 and `Scene.PacketHandlers.cs` 480–491, the two subscribers of
//! `EventManager.TriggerStartScript` and `TriggerStopScript`
//! (`EventManager.cs` 1852–1892) and the two permission gates
//! (`PermissionsModule.cs` 1421–1433 and 2540–2553), all at Pin10
//! `7dbaf74dd6`. The engine half behind them is Q799's, and the first review's FIX 1
//! moved it onto the script thread's three **queued** doors —
//! `queue_region_set_enabled` for the general enable the Running checkbox writes,
//! `queue_region_reset` for the reset and `ask_region_lifecycle` for the read —
//! so that this frame stays free to answer the bridge calls a reset makes
//! (`scene_state.rs` 1558–1572 and 1592–1606) while the command runs. The read
//! below is the pin's `GetScriptRunning` (`PhloxExecutionScheduler.cs` 924–939).
//!
//! Nine things held here: the first four are what the row's evidence asks for,
//! and the last five are what the reviews of this branch added.
//!
//! * **the counting script** —
//!   [`a_counting_script_is_read_stopped_carried_on_and_reset_to_zero`], the
//!   row's own scenario at the frame's door: a script that counts is read
//!   running, stopped and keeps its value, goes on from that value on a start,
//!   and begins at zero after a reset. The three acts are Q799's, and what is
//!   new here is the route: a `SceneCall`'s three ids, the actor the circuit
//!   authenticated and the reply the asker's own feed carries.
//! * **the counting scenario in one viewer's hands** —
//!   [`a_viewer_scenario_holds_the_count_across_a_denied_write_stop_resume_and_reset`],
//!   the fourth review's third point: the same four acts over one object, one
//!   item and one script, with a seated owner whose acts land and a seated
//!   stranger whose write is refused and leaves the count intact. The two cases
//!   above and below held those observables apart; this holds them together, and
//!   the live run still waits on the bot door the module doc names at its foot.
//! * **the two gates** —
//!   [`the_two_gates_refuse_a_viewer_who_owns_nothing_and_the_read_answers_anyway`].
//!   The read has no gate at all (`Scene.GetScriptRunning` 3576–3579 goes
//!   straight to the trigger), so a stranger is answered; the write and the
//!   reset do have one, and both refusals are silent, as the pin's two handlers
//!   are.
//! * **an item the engine holds no session for** —
//!   [`an_item_the_thread_holds_no_session_for_gets_no_reply_and_changes_nothing`]:
//!   `PhloxEngine.OnGetScriptRunning` (1022–1034) replies only for a script its
//!   own scheduler holds, so the answer is no reply and not a false.
//! * **the two notes** —
//!   [`the_packet_route_marks_a_worn_attachment_in_both_directions`]: the
//!   checkbox's trigger fires `AttachmentsModule.OnScriptStarted` (290–295) and
//!   `OnScriptStopped` (297–309), which mark the worn group and nothing else.
//! * **the frame staying free** —
//!   [`a_reset_whose_release_nobody_answers_leaves_the_frame_free`]: the first
//!   review's FIX 1, over a bridge whose release nobody answers, which is the
//!   production bridge with the frame's half of the exchange removed.
//! * **the region's mode and the worn flag** —
//!   [`both_script_gates_read_the_regions_mode_and_the_worn_flag`]: the first
//!   review's FIXes 3 and 4, over a deeded object worn by the agent seated on it
//!   and a member of its group seated beside them. The rule's own four arms are
//!   at `object_permissions.rs`; what this holds is that the two gates read the
//!   scene's mode and the group's live worn flag rather than `Enforce` and the
//!   derez path's false.
//! * **the region's script-editors setting** —
//!   [`the_regions_script_editors_setting_refuses_the_owner_at_the_checkbox`]:
//!   the second review's FIX 1, over the same owner and object as the counting
//!   case. `CanEditScript`'s rule at 1426–1427 refuses an ordinary owner under
//!   `allowed_script_editors = gods`; what this holds is the carry from the
//!   region's key to the gate, and not the rule's own arms.
//! * **the event form a default region takes** —
//!   [`a_region_with_an_event_queue_answers_on_the_queue_and_on_no_feed`] and
//!   [`the_event_element_matches_the_pins_encoder_field_for_field`]: the first
//!   review's FIX 2. `SendScriptRunningReply` (`LLClientView.cs` 3697–3717) asks
//!   the scene for an `IEventQueue` and sends the UDP packet only when the answer
//!   is null, so a region holding the module — and every default region holds
//!   one — never sends that packet for a read. The first drives a read through a
//!   scene with a sink installed and holds both the element's bytes and the fact
//!   that neither feed got a packet; the second holds every recorded payload —
//!   the three compile targets', the two engine states and the nil ids — against
//!   the pin's own encoder. The packet the pin sends with no
//!   module installed is every case above, and none of them installs a sink.
//!
//! The two forms are alternatives and not two answers to one read:
//! `Scene::script_out` present sends the element and no packet, and absent sends
//! the packet and no element, which is the pin's `if (eq is null)` at 3700.
//! Ferroan's per-viewer event queue is `ferroan_client`'s `CapsRegistry`, and the
//! region installs the sink over `enqueue_raw_for` in
//! `crates/ferroan-region/src/startup.rs`, so a running region takes the element
//! branch. The `Engine` and `EngineChoice` pair is portable and both states are
//! held: `LLClientView.WantsScriptEngines` (3719–3724) asks the region's caps
//! module whether this viewer listed `SetScriptEngine` in its seed request, and
//! `TerrainFrame::set_script_engines_wanted` points that question at
//! `CapsRegistry::seed_flags`, which latches the same bit from the same seed name
//! (`scene_script_control`'s module doc gives the lines).
//!
//! The live scenario the row's pass names — both servers, a counting script, a
//! real viewer — stays pending. It is no longer waiting on a harness: Q842c's
//! merged `cargo xtask live` starts the pinned region beside the Ferroan one
//! (`xtask/src/live.rs` 4). It is waiting on a bot path that can put an LSL
//! script into an object's inventory, and `tools/bot/src/` has none. That was
//! read off the crate rather than assumed, for the fourth review's third point:
//! the bot's one inventory- and asset-writing door is `upload_texture`
//! (`tools/bot/src/scenario.rs` 2755), which hardcodes `"texture"` for both
//! `asset_type` and `inventory_type` (2765–2766) and posts to the agent's own
//! Textures folder (2767), never to an object's; the crate's whole cap
//! vocabulary is `tools/bot/src/caps.rs` 82–88 plus the two per-scenario extras,
//! and nothing in it builds a `CreateAsset`, `CreateInventory`, `UpdateInventory`,
//! `CreateItem`, `LinkInst`, `SetItemFlags`, `TransferInventory`,
//! `AddInventoryLayer` or `ObjectImport` request; a hand-written `"script"` seed
//! would be refused anyway, because `upload_kind` knows only mesh, sound,
//! animation and texture
//! (`crates/ferroan-region/src/fetch_caps.rs` 1061–1082, else 714); and no
//! region-side seeding puts one there either, since `cargo xtask live` deletes
//! every SQLite file per run (`xtask/src/live.rs` 1699, 2242–2256) so the region
//! starts empty, the only console line it types is `create user` (1629), and
//! `admin_load_oar` is listed (`remote_admin.rs` 593) but unimplemented (80).
//! The observation door is not the missing half — `world::chat_heard`
//! (`tools/bot/src/world.rs` 303) decodes a `ChatFromSimulator` — so what is
//! missing is the one write that would give it something to hear.
//! `docs/found/Q846.md` records that and the rest of what this row leaves open.

use super::*;
use crate::frame::scene_script_control::script_running_event;
use crate::script_compile_target::ScriptCompileTarget;
use ferroan_scripting::{
    CHANGED_REGION_START, RegionEvent, RegionNote, RegionSink, SceneAnswer, SceneBridge, SceneCall,
    StartRouting,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{
    Mutex,
    mpsc::{self, Receiver, Sender},
};
use std::time::Instant;

/// The stored part, its two items, the asset and the two viewers, each a distinct
/// id.
const SCRIPT_PART: u128 = 0x8460_0001;
const SCRIPT_ITEM: u128 = 0x8460_0011;
/// A second item in the same part which no case ever starts: the item the script
/// thread holds no session for.
const SCRIPT_IDLE: u128 = 0x8460_0012;
const SCRIPT_ASSET: u128 = 0x8460_0021;
const SCRIPT_AGENT: u128 = 0x8460_0031;
const SCRIPT_OTHER: u128 = 0x8460_0041;
/// The group the note case leaves unworn, and so marks for nothing.
const SCRIPT_PLAIN: u128 = 0x8460_0051;
/// The group the mode-and-worn case deeds nothing to and seats a member of, whose
/// slot is the only thing that can admit them.
const SCRIPT_GROUP: u128 = 0x8460_0061;
/// An item id that is in no part and on no thread.
const SCRIPT_UNKNOWN: u128 = 0x8460_0099;
/// The agent `attachment_scene` seats, whose uuid that helper fixes.
const SCRIPT_WEARER: u128 = 7;

/// The frozen clock's reading every run starts at, as Q799's harness picks it:
/// nonzero, so an offset proves itself.
const T0: u64 = 5_000;

/// The bound the settle waits under. Every run here is a handful of drives, and
/// a run that never settles is a failure to report and not a slow machine.
const SETTLE: Duration = Duration::from_secs(30);

/// The script the row's scenario counts with: one integer, said on every
/// `state_entry` and on every touch. A stop holds it, a start carries it on and
/// a reset takes it back to zero, so the three are three different lines and not
/// one fact read twice.
const COUNTER: &str = concat!(
    "integer n = 0;\n",
    "default\n",
    "{\n",
    "    state_entry()\n",
    "    {\n",
    "        llSay(0, \"n \" + (string)n);\n",
    "    }\n",
    "    touch_start(integer number)\n",
    "    {\n",
    "        n = n + 1;\n",
    "        llSay(0, \"n \" + (string)n);\n",
    "    }\n",
    "}\n",
);

/// One stored LSL item: the shape `GetObjectItemPermissions`
/// (`PermissionsModule.cs` 1042–1068) and `CanViewScript`'s item read
/// (2141–2160) take off the part, with both bits the edit gate requires and the
/// Running flag `start_region_script` reads.
fn script_item(item: u128, owner: Uuid) -> crate::objects::InventoryItem {
    let mut script = crate::xml::blank_item(1);
    script.item_id = Uuid::from_u128(item);
    script.asset_id = Uuid::from_u128(SCRIPT_ASSET);
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.owner_id = owner;
    script.current_permissions = ferroan_types::PERM_MODIFY | ferroan_types::PERM_COPY;
    script
}

/// Whose the part is, and the three masks the object gate reads: the base what
/// the object may give at all, the owner's own bits with Move on so `unlocked`
/// (`client_flags.rs` 150) is true, and no group at all, which leaves the group
/// and everyone slots at zero — the shipped stance for a non-deeded object, and
/// what makes a stranger answer nothing.
fn stock(part: &mut ObjectPart, owner: Uuid, item: u128) {
    part.owner_id = owner;
    part.base_mask = ferroan_types::PERM_ALL_EFFECTIVE;
    part.owner_mask =
        ferroan_types::PERM_MODIFY | ferroan_types::PERM_COPY | ferroan_types::PERM_MOVE;
    part.items.push(script_item(item, owner));
}

/// One open-circuit viewer on the scene, through the frame's own
/// `Request::Attach`. The seat is what makes `Scene::send` reach a feed instead
/// of dropping the packet (`frame.rs` 18054–18058), so it is the whole of the
/// witness that a reply went to the asker and not to the region at large.
fn seat_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    seat_viewer_with_groups(scene, agent, HashMap::new())
}

/// [`seat_viewer`] for an agent who is a member of a group, `groups` being the
/// membership map the login would have carried.
///
/// `Scene::login_groups` (frame.rs 36822–36827) reads `DeleteRights::groups` off
/// the seated viewer and that is what both script gates answer their
/// `service_group_powers` from, so a case that needs a member rather than a
/// stranger seats one with the powers. The region sets only that field at attach
/// (frame.rs 2501–2503), and `is_god` and `friend_roots` stay unset here as they
/// do in production.
fn seat_viewer_with_groups(
    scene: &mut Scene,
    agent: Uuid,
    groups: HashMap<Uuid, u64>,
) -> Arc<ViewerFeed> {
    let feed = Arc::new(ViewerFeed::new(AvatarBoard::default()));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of("Script"),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights {
            groups,
            ..DeleteRights::default()
        },
        god: crate::GodController::default(),
    };
    let (tx, rx) = oneshot::channel();
    assert!(
        answer(
            Request::Attach {
                agent,
                link,
                reply: tx
            },
            scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the scene stopped on the viewer attach"
    );
    rx.blocking_recv()
        .expect("the viewer attach did not answer");
    feed
}

/// Install the attachments module through the frame's own door, as Q571b's
/// `attachments.rs` does. Without it `script_note` returns at its first line and
/// the second half of the trigger is not observed at all.
fn install_attachments_module(
    scene: &mut Scene,
    config: crate::attachments::AttachmentsModuleConfig,
    inventory_access: bool,
) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::AttachmentsConfig {
            config,
            inventory_access,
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

/// The replies one feed holds right now, drained.
fn drain_replies(feed: &ViewerFeed) -> Vec<ferroan_protocol::msgs::ScriptRunningReply> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::ScriptRunningReply(reply) => Some(*reply),
            _ => None,
        })
        .collect()
}

/// The `ScriptRunningReply` packets one feed holds, in the order the scene sent
/// them, waiting for `want` of them under [`SETTLE`]. Every other packet the
/// seat left on it is dropped, so a case reads the replies and nothing else.
///
/// The wait is there because the read is a queued ask since the first review's FIX:
/// its answer rides the script thread's command loop and reaches the feed a hop
/// after the post returns rather than inside it. `want` 0 waits for nothing and
/// is only sound behind [`quiet`], which is what turns "none" into an
/// observation rather than a guess about how long the thread takes.
fn replies(feed: &ViewerFeed, want: usize) -> Vec<ferroan_protocol::msgs::ScriptRunningReply> {
    let deadline = Instant::now() + SETTLE;
    let mut seen = drain_replies(feed);
    while seen.len() < want && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        seen = drain_replies(feed);
    }
    seen
}

/// The barrier a case that expects **no** reply reads past: one command on the
/// script thread's own queue, waited for.
///
/// [`ScriptThread::set_region_clock`] is a submit-and-wait on the command
/// channel, and that channel is FIFO, so when it returns every command queued
/// before it has run — including a [`ScriptThread::ask_region_lifecycle`] ask,
/// whose sink sends the reply on the script thread and not on this one. A feed
/// drained after this has been drained of everything the thread was going to put
/// on it, which is the fact a negative assertion needs and a sleep cannot give.
fn quiet(thread: &ScriptThread) {
    thread
        .set_region_clock(None)
        .expect("the barrier command answered");
}

/// One item on one thread: the identity the scheduler keys it by, the notes it
/// hands over, and what those notes said. The thread is passed in rather than
/// owned because the scene holds the seat of it, as Q799's harness does for the
/// same reason.
struct Counter {
    item: Uuid,
    notes: Receiver<RegionNote>,
    said: Vec<String>,
}

impl Counter {
    /// The counting script rezzed and run, then settled so the first drive has
    /// run: `state_entry` has said the count it begins at.
    fn start(thread: &ScriptThread, item: Uuid, part: Uuid) -> Counter {
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        thread
            .set_region_clock(Some(T0))
            .expect("the clock was set");
        thread
            .region_start(
                item,
                Uuid::from_u128(SCRIPT_ASSET),
                COUNTER.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                StartRouting {
                    object: part,
                    flags: 0,
                    layout: shipped_layout(),
                },
                None,
            )
            .expect("the counting script started");
        let mut counter = Counter {
            item,
            notes: rx,
            said: Vec::new(),
        };
        counter.settle(thread);
        counter
    }

    /// The bounded wait: pump-and-drain rounds until two consecutive rounds are
    /// quiet, under a deadline whose failure carries what the session said.
    fn settle(&mut self, thread: &ScriptThread) {
        let deadline = Instant::now() + SETTLE;
        let mut quiet_rounds = 0;
        loop {
            let report = thread.set_region_clock(None).expect("the clock was set");
            assert!(
                !report.capped,
                "the drain hit a cap after {} passes and {} drives",
                report.passes, report.drives
            );
            let seen = self.said.len();
            self.drain();
            let quiet = report.drives == 0 && self.said.len() == seen;
            if quiet {
                quiet_rounds += 1;
                if quiet_rounds >= 2 {
                    break;
                }
            } else {
                quiet_rounds = 0;
            }
            assert!(
                Instant::now() < deadline,
                "the session never settled within the bound: said {:?}",
                self.said
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// One touch, as the pin's `TouchStart` post reaches the session.
    fn touch(&mut self, thread: &ScriptThread) {
        thread
            .region_post(self.item, RegionEvent::TouchStart)
            .expect("the touch posted");
        self.settle(thread);
    }

    /// The owner's flag, `PhloxExecutionScheduler.GetScriptRunning` (924–939)
    /// over a session the thread holds.
    fn running(&self, thread: &ScriptThread) -> bool {
        thread
            .region_lifecycle(self.item)
            .expect("the lifecycle read answered")
            .expect("the thread holds the session")
            .running
    }

    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        assert_eq!(say.channel, 0, "the counting script spoke off channel 0");
                        self.said
                            .push(String::from_utf8_lossy(&say.message).into_owned());
                    }
                }
                // The ran trace is not this row's subject.
                RegionNote::Ran(_) => {}
                RegionNote::Fault(message) => panic!("the session faulted: {message}"),
                RegionNote::Killed { message } => panic!("the session was killed: {message}"),
            }
        }
    }
}

/// The scene the counting cases run on: one stored part owned by `owner` and
/// carrying the counting script and an item no case starts, the agent present at
/// its point, and the script thread installed as the frame's own start installs
/// one (`health_damage.rs` 492–493 does the same).
fn counting_scene(owner: Uuid) -> (Scene, Arc<ScriptThread>) {
    counting_scene_flagged(owner, 0)
}

/// [`counting_scene`], with the counting item's stored flags set to `flags`.
///
/// The flag word is what `Scene.GetScriptCompileTarget` (`Scene.Inventory.cs`
/// 271–275) reads off the item to name the running-state event's compile-target
/// fields, so the event case carries a real one rather than the zero every other
/// case has: `blank_item` initialises `flags` to 0 (`xml_read.rs` 1017), and a
/// builder that hardcoded an arm would pass on it.
fn counting_scene_flagged(owner: Uuid, flags: u32) -> (Scene, Arc<ScriptThread>) {
    let mut group = cube_group(SCRIPT_PART, 9);
    stock(&mut group.parts[0], owner, SCRIPT_ITEM);
    group.parts[0].items[0].flags = flags;
    group.parts[0].items.push(script_item(SCRIPT_IDLE, owner));
    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    let agent = Uuid::from_u128(SCRIPT_AGENT);
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at([128.0, 128.0, 25.0]), false, serials()),
    );
    let thread = Arc::new(ScriptThread::start().expect("the script thread started"));
    scene.script_clock.thread = Some(Arc::clone(&thread));
    (scene, thread)
}

/// The row's own scenario, at the frame's door and over a real script thread.
///
/// The three acts are Q799's — `ApplyEnableDisable`'s two arms and `ResetNow` —
/// and what this holds is the route to them: each post carries the circuit's
/// authenticated agent, the object and item ids the viewer named, and the answer
/// to the read comes back on that viewer's own feed with the two ids echoed. A
/// post that dropped the item id, answered a different viewer, or called the
/// reset's door where the checkbox's belongs is red on one line below.
#[test]
fn a_counting_script_is_read_stopped_carried_on_and_reset_to_zero() {
    let (mut scene, thread) = counting_scene(Uuid::from_u128(SCRIPT_AGENT));
    let agent = Uuid::from_u128(SCRIPT_AGENT);
    let part = Uuid::from_u128(SCRIPT_PART);
    let item = Uuid::from_u128(SCRIPT_ITEM);
    let feed = seat_viewer(&mut scene, agent);
    let mut counter = Counter::start(&thread, item, part);

    // The start ran `state_entry`, which says the count it begins at, and two
    // touches climb it.
    assert_eq!(counter.said, vec!["n 0".to_owned()]);
    counter.touch(&thread);
    counter.touch(&thread);
    assert_eq!(
        counter.said,
        vec!["n 0".to_owned(), "n 1".to_owned(), "n 2".to_owned()],
        "the count climbs with the touches"
    );

    // (243) the read: one reply on the asker's own feed, echoing the two ids
    // the viewer named and answering the owner's flag.
    apply(
        Inbound::GetScriptRunning {
            agent,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    let asked = replies(&feed, 1);
    assert_eq!(asked.len(), 1, "the read answers once, to the asker");
    assert_eq!(
        asked[0].script.object_id, part,
        "`SendScriptRunningReply` echoes the object id the viewer asked about"
    );
    assert_eq!(asked[0].script.item_id, item, "and the item id");
    assert!(asked[0].script.running, "the script is running");

    // (245) the checkbox unticked: `TriggerStopScript`, and the count is held.
    // `ApplyEnableDisable`'s stop arm takes the session off the run queue and
    // turns the owner's flag off; the interpreter and its globals stay.
    apply(
        Inbound::SetScriptRunning {
            agent,
            object_id: part,
            item_id: item,
            running: false,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert!(
        !counter.running(&thread),
        "the owner's flag is off, which is all the checkbox writes"
    );
    counter.touch(&thread);
    assert_eq!(
        counter.said.len(),
        3,
        "a stopped script says nothing and keeps its count"
    );

    // The read answers the flag the write left, and not the one from before it.
    apply(
        Inbound::GetScriptRunning {
            agent,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    let asked = replies(&feed, 1);
    assert_eq!(asked.len(), 1, "the second read answers once");
    assert!(
        !asked[0].script.running,
        "the read answers what the write left"
    );

    // (245) ticked again: `StartAfterStop` puts the session back on the run
    // queue, and the count it held carries on — the next touch says three, not
    // one, which is the whole of "it goes on".
    apply(
        Inbound::SetScriptRunning {
            agent,
            object_id: part,
            item_id: item,
            running: true,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert!(counter.running(&thread), "the start turns the flag on");
    counter.touch(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 3"),
        "the start carries the held count on"
    );

    // (246) the reset: `ResetNow` runs `state_entry` again, and a reset
    // re-initialises the globals, so the count begins at zero again.
    apply(
        Inbound::ScriptReset {
            agent,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 0"),
        "the reset runs `state_entry` again and the count starts from zero"
    );
    counter.touch(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 1"),
        "and the script runs on from there"
    );
}

/// The counting scenario in one viewer's hands: a denied write, a stop, a resume
/// and a reset, in that order, over one seated owner and one seated stranger.
///
/// The fourth review's third point is that the three observables it names were
/// spread over two cases and neither was a scenario: [`a_counting_script_is_read_stopped_carried_on_and_reset_to_zero`] holds the stop, the resume and the
/// reset for an owner who is never refused, and
/// [`the_two_gates_refuse_a_viewer_who_owns_nothing_and_the_read_answers_anyway`]
/// holds the denied write for a stranger who never stops, resumes or resets.
/// This holds all four acts over one object, one item and one script, which is
/// the shape the review asked for: a denied write leaves the count intact, a
/// stop preserves it, a resume carries it on, and a reset returns it to zero.
///
/// Every act goes in through the frame's own door as a viewer's packet, with the
/// circuit's authenticated agent, the object and item ids the viewer named, and
/// the count read off what a real LSL script said — [`COUNTER`]'s one integer,
/// said on every `state_entry` and on every touch — over the same
/// [`ScriptThread`] the frame installs. What is *not* here is the live run: the
/// two-server comparison and a real viewer stay pending, for the reason the
/// module doc gives at the foot of this file, which is that `tools/bot/` has no
/// door that can put an LSL script into a rezzed object's inventory.
#[test]
fn a_viewer_scenario_holds_the_count_across_a_denied_write_stop_resume_and_reset() {
    // The object belongs to `SCRIPT_AGENT`, the agent the other cases seat, so
    // that one is the owner whose acts land and `SCRIPT_OTHER` is the stranger
    // whose write is refused. Both are present and both hold an open circuit:
    // the seat is what makes a reply reach a feed rather than the region at
    // large, and the refusal below is witnessed by neither feed getting one.
    let owner = Uuid::from_u128(SCRIPT_AGENT);
    let stranger = Uuid::from_u128(SCRIPT_OTHER);
    let part = Uuid::from_u128(SCRIPT_PART);
    let item = Uuid::from_u128(SCRIPT_ITEM);
    let (mut scene, thread) = counting_scene(owner);
    scene.presences.insert(
        stranger,
        Avatar::new(stranger, pose_at([130.0, 128.0, 25.0]), false, serials()),
    );
    let owner_feed = seat_viewer(&mut scene, owner);
    let stranger_feed = seat_viewer(&mut scene, stranger);
    let mut counter = Counter::start(&thread, item, part);

    let write = |scene: &mut Scene, agent: Uuid, running: bool| {
        apply(
            Inbound::SetScriptRunning {
                agent,
                object_id: part,
                item_id: item,
                running,
            },
            scene,
        );
    };

    // The start ran `state_entry`, which says the count it begins at, and two
    // touches climb it.
    assert_eq!(counter.said, vec!["n 0".to_owned()]);
    counter.touch(&thread);
    counter.touch(&thread);
    assert_eq!(
        counter.said,
        vec!["n 0".to_owned(), "n 1".to_owned(), "n 2".to_owned()],
        "the count stands at two, running"
    );

    // (1) The denied write. `Scene.SetScriptRunning` (3561–3574) runs
    // `CanEditScript` before it resolves the part, and the stranger answers
    // nothing at the everyone slot (1039) on an object whose owner mask gives
    // the owner Modify, so 1426–1433 refuses them and the script keeps running
    // with the count it had.
    write(&mut scene, stranger, false);
    counter.settle(&thread);
    assert!(
        counter.running(&thread),
        "the stranger's stop was refused, so the owner's flag is untouched"
    );
    counter.touch(&thread);
    assert_eq!(
        counter.said,
        vec![
            "n 0".to_owned(),
            "n 1".to_owned(),
            "n 2".to_owned(),
            "n 3".to_owned()
        ],
        "a denied write leaves the count intact and the script still runs"
    );
    // 3563–3564 is a bare return, so the refusal answers no packet on either
    // feed — the stranger's included, which is the checkbox learning nothing.
    quiet(&thread);
    assert!(
        drain_replies(&stranger_feed).is_empty() && drain_replies(&owner_feed).is_empty(),
        "a refusal answers nothing, to the asker or to anybody else"
    );

    // (2) The owner's stop preserves the count. `ApplyEnableDisable`'s stop arm
    // takes the session off the run queue and turns the owner's flag off; the
    // interpreter and its globals stay, so the next touch says nothing and the
    // one after the resume says four, not one.
    write(&mut scene, owner, false);
    counter.settle(&thread);
    assert!(
        !counter.running(&thread),
        "the owner's stop lands where the stranger's was refused"
    );
    counter.touch(&thread);
    assert_eq!(
        counter.said.len(),
        4,
        "a stopped script says nothing and keeps its count"
    );

    // (3) The resume carries it on. `StartAfterStop` puts the session back on
    // the run queue without re-running `state_entry`.
    write(&mut scene, owner, true);
    counter.settle(&thread);
    assert!(counter.running(&thread), "the start turns the flag on");
    counter.touch(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 4"),
        "the start carries the held count on"
    );

    // (4) The reset returns it to zero. `ResetNow` runs `state_entry` again and
    // a reset re-initialises the globals, so the count begins at zero again and
    // the script runs on from there.
    apply(
        Inbound::ScriptReset {
            agent: owner,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 0"),
        "the reset runs `state_entry` again and the count starts from zero"
    );
    counter.touch(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 1"),
        "and the script runs on from there"
    );
}

/// The two gates, and the one packet that has none.
///
/// `Scene.SetScriptRunning` (3561–3574) runs `CanEditScript` before it resolves
/// the part, and `Scene.PacketHandlers.ProcessScriptReset` (480–491) resolves the
/// part first and then runs `CanResetScript`; both refusals are a bare return,
/// so a denial sends no packet and the checkbox learns nothing. The read is the
/// exception: `Scene.GetScriptRunning` (3576–3579) is one line into the trigger
/// with no gate at all, which is why the stranger below is answered.
///
/// The object is owned by the second seated viewer, so the write that lands is
/// that viewer's: `GetObjectPermissions`'s owner arm (963) gives the owner
/// Modify and the everyone slot (1039) gives a stranger nothing, and the item's
/// own word (1046) carries both bits the edit gate requires.
#[test]
fn the_two_gates_refuse_a_viewer_who_owns_nothing_and_the_read_answers_anyway() {
    // The object belongs to `SCRIPT_OTHER`, so the agent the other three cases
    // seat — `SCRIPT_AGENT` — is the stranger here, and the two names below say
    // which is which rather than leaving `agent` and `other` to be read.
    let (mut scene, thread) = counting_scene(Uuid::from_u128(SCRIPT_OTHER));
    let stranger = Uuid::from_u128(SCRIPT_AGENT);
    let owner = Uuid::from_u128(SCRIPT_OTHER);
    let part = Uuid::from_u128(SCRIPT_PART);
    let item = Uuid::from_u128(SCRIPT_ITEM);
    scene.presences.insert(
        owner,
        Avatar::new(owner, pose_at([128.0, 128.0, 25.0]), false, serials()),
    );
    let asked_feed = seat_viewer(&mut scene, stranger);
    let owner_feed = seat_viewer(&mut scene, owner);
    let mut counter = Counter::start(&thread, item, part);

    // The read has no gate, so a stranger is answered — and only the asker is.
    apply(
        Inbound::GetScriptRunning {
            agent: stranger,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    assert_eq!(
        replies(&asked_feed, 1).len(),
        1,
        "3576–3579 goes straight to the trigger, so a stranger is answered"
    );
    quiet(&thread);
    assert!(
        drain_replies(&owner_feed).is_empty(),
        "the reply goes to the asker's feed and to no other"
    );

    // The write is refused, silently, and the script keeps running.
    apply(
        Inbound::SetScriptRunning {
            agent: stranger,
            object_id: part,
            item_id: item,
            running: false,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert!(
        counter.running(&thread),
        "1421–1433 refuses a stranger on an object whose everyone slot carries no Modify"
    );
    counter.touch(&thread);
    assert_eq!(counter.said.len(), 2, "the script still runs");
    // `touch` ends in a settle, whose clock commands are the barrier: every
    // command the refused write queued has run, so what the two feeds hold now
    // is all the refusal answered.
    assert!(
        drain_replies(&asked_feed).is_empty() && drain_replies(&owner_feed).is_empty(),
        "3563–3564 is a bare return: a refusal answers nothing"
    );

    // The reset is refused too, and runs no `state_entry`.
    apply(
        Inbound::ScriptReset {
            agent: stranger,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert_eq!(
        counter.said.len(),
        2,
        "2540–2553 reads the same object mask and 480–491 returns without a trigger"
    );

    // The owner passes both gates on the same object and the same item: the
    // reset runs `state_entry` again from zero, and the write stops the script.
    counter.touch(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 2"),
        "the owner's touch reaches the script"
    );
    apply(
        Inbound::ScriptReset {
            agent: owner,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 0"),
        "the owner's reset lands and `state_entry` runs again"
    );
    apply(
        Inbound::SetScriptRunning {
            agent: owner,
            object_id: part,
            item_id: item,
            running: false,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert!(
        !counter.running(&thread),
        "the owner's write lands and the checkbox's flag is off"
    );
}

/// An item the script thread holds no session for.
///
/// `PhloxEngine.OnGetScriptRunning` (1022–1034) replies only for a script its
/// own scheduler holds: `HasScript` is the ownership check, and a script the
/// engine does not hold gets **no reply at all**, not a false one, so that a
/// second engine cannot answer for a script it knows nothing about. The stored
/// part carrying the item is not enough — the read asks the engine and not the
/// store — and the write and the reset reach an id the engine does not hold and
/// change nothing, as `ChangeEnabledStatus`'s enqueue-then-drop and
/// `ResetScript`'s missing interpreter do.
///
/// The last two posts name an item that is in no part at all, which the edit gate
/// refuses one step earlier: `CanViewScript`'s `GetInventoryItem(script)` answers
/// null (2141–2143) and the gate returns false before the engine is asked. The
/// reset over that id reaches the engine, since `CanResetScript` reads the
/// object's mask and not the item's, and is dropped there.
#[test]
fn an_item_the_thread_holds_no_session_for_gets_no_reply_and_changes_nothing() {
    let (mut scene, thread) = counting_scene(Uuid::from_u128(SCRIPT_AGENT));
    let agent = Uuid::from_u128(SCRIPT_AGENT);
    let part = Uuid::from_u128(SCRIPT_PART);
    let held = Uuid::from_u128(SCRIPT_ITEM);
    let idle = Uuid::from_u128(SCRIPT_IDLE);
    let unknown = Uuid::from_u128(SCRIPT_UNKNOWN);
    let feed = seat_viewer(&mut scene, agent);
    let mut counter = Counter::start(&thread, held, part);

    // The idle item is stored in the same part and the thread holds no session
    // for it, so the read answers nothing; the unknown item answers nothing from
    // the store's side. Neither fact is read off an empty feed here: the ask
    // below is queued after these two on a FIFO command channel, so its reply
    // arriving proves both ran first and sent nothing.
    apply(
        Inbound::GetScriptRunning {
            agent,
            object_id: part,
            item_id: idle,
        },
        &mut scene,
    );
    apply(
        Inbound::GetScriptRunning {
            agent,
            object_id: part,
            item_id: unknown,
        },
        &mut scene,
    );

    // The item the thread does hold is answered, so the two above are the
    // absence and not a feed that never carries a reply.
    apply(
        Inbound::GetScriptRunning {
            agent,
            object_id: part,
            item_id: held,
        },
        &mut scene,
    );
    let asked = replies(&feed, 1);
    assert_eq!(asked.len(), 1, "the held item is answered");
    assert_eq!(
        asked[0].script.item_id, held,
        "1022–1034 answers a script the engine does not hold with no reply, not a false: the \
         only reply on the feed is the held item's, so the idle and unknown asks above sent \
         nothing"
    );
    assert!(asked[0].script.running);

    // The write and the reset over an item the engine does not hold change
    // nothing, and the two over an item that is in no part never reach the
    // engine. None of the four answers: every post is one-way.
    apply(
        Inbound::SetScriptRunning {
            agent,
            object_id: part,
            item_id: idle,
            running: false,
        },
        &mut scene,
    );
    apply(
        Inbound::ScriptReset {
            agent,
            object_id: part,
            item_id: idle,
        },
        &mut scene,
    );
    apply(
        Inbound::SetScriptRunning {
            agent,
            object_id: part,
            item_id: unknown,
            running: false,
        },
        &mut scene,
    );
    apply(
        Inbound::ScriptReset {
            agent,
            object_id: part,
            item_id: unknown,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert!(
        counter.running(&thread),
        "the session the thread holds is untouched by the four posts"
    );
    assert_eq!(
        counter.said,
        vec!["n 0".to_owned()],
        "and nothing ran: a reset of an item with no session starts nothing"
    );
    // `replies` above drained the feed, and the settle is the barrier: every
    // command the four posts queued has run, so what is left on it is empty.
    // None of the four answered, and the reply above was the only one.
    assert!(
        drain_replies(&feed).is_empty(),
        "no post answered, so the feed holds nothing the four posts left on it"
    );
}

/// A bridge whose listen release nobody answers.
///
/// [`UnansweredBridge::release_listens`] is [`FrameBridge::deliver_release`]
/// (`scene_state.rs` 1558–1572) with the frame's half of the exchange removed:
/// the release is handed over and then waited for, and the answer never comes,
/// because the thread that would give it is the thread that called the reset.
/// A thread with no bridge at all — what [`counting_scene`] installs — is not
/// this shape: its release is the trait's no-op and returns at once, which is
/// why the cases above run green over a reset that the production bridge would
/// have tied the two threads together over.
struct UnansweredBridge {
    entered: Sender<()>,
    release: Mutex<Receiver<()>>,
    /// Set once the release has been let go. The blocking door this case
    /// replaces cannot have returned before it is set: `region_reset`
    /// (`crates/ferroan-scripting/src/thread.rs` 6215–6222) waits for the
    /// command to be applied, and the command's reset arm is what calls
    /// [`UnansweredBridge::release_listens`].
    finished: Arc<AtomicBool>,
}

impl SceneBridge for UnansweredBridge {
    fn call(&self, _call: SceneCall) -> SceneAnswer {
        // The counting script makes no scene call, so this bridge never answers
        // one; a refusal names that rather than guessing an answer.
        SceneAnswer::Failed("the unanswered bridge answers no scene call".into())
    }

    fn release_listens(&self, _item: Option<Uuid>, _forget: bool) {
        let _ = self.entered.send(());
        // Bounded, so that an assertion below which fails leaves the script
        // thread to finish and the test binary to exit rather than hang on a
        // release nobody is going to answer.
        let _ = self
            .release
            .lock()
            .expect("the bridge's release lock")
            .recv_timeout(SETTLE);
        self.finished.store(true, Ordering::SeqCst);
    }
}

/// the first review's FIX 1: the frame's three doors do not wait for the script
/// thread, so a reset whose release the frame has not answered cannot tie the
/// two together.
///
/// The cycle the review names: `FrameBridge::deliver_release` hands a reset's
/// listen release to the frame and blocks at `scene_state.rs` 1562 for its
/// answer, and the frame answers every request on its own loop (D39). The reset
/// used to run on that same loop — `Scene::reset_script` called
/// [`ScriptThread::region_reset`], which waits for the command to be applied —
/// so a reset that reached the release waited for a frame that was waiting for
/// it, and neither could finish. The pin has no such wait: `ResetScript`
/// enqueues the id on `m_PendingResets`, wakes the scheduler and returns void
/// (`PhloxExecutionScheduler.cs` 785–790), and `ChangeEnabledStatus` does the
/// same on its own queue (774–783).
///
/// This test thread **is** the frame, so the two posts below are the frame's own
/// and each must return while the release is outstanding. The old shape is a
/// failure here and not a hang: against the blocking doors the same two posts
/// leave [`UnansweredBridge::finished`] set by the time the reset's door
/// returns, and the assertion below says so. What makes the case non-vacuous on
/// the queued door is the wait for [`UnansweredBridge::release_listens`]: a
/// reset that never reached the bridge would leave that bound the failure, and
/// the read's reply on the feed below would not be there.
///
/// The read is queued before the reset and answered before the reset is applied,
/// so it is the one fact here that separates "the frame answered and moved on"
/// from "nothing ever reached the script thread".
#[test]
fn a_reset_whose_release_nobody_answers_leaves_the_frame_free() {
    let (mut scene, thread) = counting_scene(Uuid::from_u128(SCRIPT_AGENT));
    let agent = Uuid::from_u128(SCRIPT_AGENT);
    let part = Uuid::from_u128(SCRIPT_PART);
    let item = Uuid::from_u128(SCRIPT_ITEM);
    let feed = seat_viewer(&mut scene, agent);
    let mut counter = Counter::start(&thread, item, part);

    let (entered, entered_rx) = mpsc::channel::<()>();
    let (release, release_rx) = mpsc::channel::<()>();
    let finished = Arc::new(AtomicBool::new(false));
    thread
        .set_scene_bridge(Arc::new(UnansweredBridge {
            entered,
            release: Mutex::new(release_rx),
            finished: Arc::clone(&finished),
        }))
        .expect("the bridge was installed");

    // The read and the reset, both through the frame's own doors and neither
    // waiting for the thread.
    apply(
        Inbound::GetScriptRunning {
            agent,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    apply(
        Inbound::ScriptReset {
            agent,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );

    // The reset's door returned with its release still outstanding, so the
    // release has not been let go and the flag cannot be set. The blocking door
    // this case replaces cannot do that: `region_reset` waits for the command
    // to be applied and the command's reset arm *is* the release, so on it this
    // assertion fails after the bound below elapses rather than the run having
    // to be killed. Nothing has sent `release` yet, so on the queued door the
    // assertion costs no time and cannot pass by accident.
    assert!(
        !finished.load(Ordering::Acquire),
        "the reset's door returned only after the release had been answered"
    );

    // The reset is inside the release and waiting for an answer that cannot
    // come. Bounded, so a reset that never reaches the bridge fails here rather
    // than passing by never having been observed.
    entered_rx
        .recv_timeout(SETTLE)
        .expect("the reset never reached the bridge's release");

    // The frame is this thread and it is free: the read the script thread
    // answered before the reset was queued is on the asker's feed alone.
    let asked = replies(&feed, 1);
    assert_eq!(
        asked.len(),
        1,
        "the read was answered and its door returned while the release is outstanding"
    );
    assert!(
        asked[0].script.running,
        "and answered the flag the script had"
    );

    // Let the answer land: the reset completes, `state_entry` runs again and
    // the count begins at zero, so what was queued was a reset and not a
    // refusal, and the frame's freedom cost the command nothing.
    release.send(()).expect("the release was taken");
    counter.settle(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 0"),
        "the queued reset ran once the release was answered"
    );
}

/// The trigger's other subscriber, reached from the checkbox rather than from
/// Q571b's `Inbound` posts.
///
/// `EventManager.TriggerStartScript` (1852–1871) has two subscribers and the
/// packet's write runs both: the engine's general enable, which the cases above
/// hold, and `AttachmentsModule.OnScriptStarted` (290–295) / `OnScriptStopped`
/// (297–309), which mark the worn group. The stop's mark runs behind the wearer's
/// presence and its client's active flag (305–307) because the detach path stops
/// the scripts of a group whose wearer is already gone; the start's has no such
/// check.
///
/// Both groups are the wearer's and both carry a full-perm item, so the edit gate
/// passes on both and the mark or the lack of it is the attachments module's and
/// not a refusal's. The item id rides the post and neither handler reads it —
/// both take `(uint localID, UUID itemID)` and use the first — so this holds the
/// mark and not the id; the id's own witness is the engine half above, and the
/// last post is the gate's: `CanViewScript` takes the item off the part's
/// inventory (2141) and answers the pin's null for one the part does not hold
/// (2142–2143), so a write naming another part's item marks nothing.
#[test]
fn the_packet_route_marks_a_worn_attachment_in_both_directions() {
    let wearer = Uuid::from_u128(SCRIPT_WEARER);
    let mut worn = cube_pair(SCRIPT_PART, 9);
    stock(&mut worn.parts[0], wearer, SCRIPT_ITEM);
    let mut plain = cube_group(SCRIPT_PLAIN, 9);
    stock(&mut plain.parts[0], wearer, SCRIPT_IDLE);
    let (mut scene, agent) = attachment_scene(vec![worn, plain]);
    assert_eq!(
        agent, wearer,
        "the scene seats the agent this case stocked for"
    );
    assert!(install_attachments_module(
        &mut scene,
        crate::attachments::AttachmentsModuleConfig::default(),
        true
    ));
    seat_viewer(&mut scene, agent);
    let worn_root = scene.objects.groups[0].parts[0].local_id;
    let plain_root = scene.objects.groups[1].parts[0].local_id;
    scene.add_attachment(agent, worn_root, 4).unwrap();
    let part = Uuid::from_u128(SCRIPT_PART);
    let plain_part = Uuid::from_u128(SCRIPT_PLAIN);
    let item = Uuid::from_u128(SCRIPT_ITEM);
    let idle = Uuid::from_u128(SCRIPT_IDLE);

    // The start: the worn group marks.
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::SetScriptRunning {
            agent,
            object_id: part,
            item_id: item,
            running: true,
        },
        &mut scene,
    );
    assert!(
        scene.objects.changed_ticks_for_test(worn_root) > before,
        "OnScriptStarted marks the worn group the checkbox started a script in"
    );

    // The stop: the same mark behind the active-wearer check, which an open
    // circuit and a present wearer pass.
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::SetScriptRunning {
            agent,
            object_id: part,
            item_id: item,
            running: false,
        },
        &mut scene,
    );
    assert!(
        scene.objects.changed_ticks_for_test(worn_root) > before,
        "OnScriptStopped marks it too, behind 305–307"
    );

    // An unworn group: `IsAttachment` is false, so neither direction marks.
    let before = scene.objects.changed_ticks_for_test(plain_root);
    apply(
        Inbound::SetScriptRunning {
            agent,
            object_id: plain_part,
            item_id: idle,
            running: true,
        },
        &mut scene,
    );
    apply(
        Inbound::SetScriptRunning {
            agent,
            object_id: plain_part,
            item_id: idle,
            running: false,
        },
        &mut scene,
    );
    assert_eq!(
        scene.objects.changed_ticks_for_test(plain_root),
        before,
        "an unworn group does not mark, on a start or on a stop"
    );

    // The gate's own witness: the worn part, and an item id it does not hold.
    // `CanViewScript` reads the item off the part's inventory and answers the
    // pin's null when the part carries none under that id (2141–2143), so the
    // write refuses where the object's masks would have passed it, and the
    // group the start above marked stays unmarked. An edit gate that took any
    // item off the part rather than the one named would mark here.
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::SetScriptRunning {
            agent,
            object_id: part,
            item_id: idle,
            running: true,
        },
        &mut scene,
    );
    assert_eq!(
        scene.objects.changed_ticks_for_test(worn_root),
        before,
        "an item the named part does not hold refuses at 2142–2143 and marks nothing"
    );
}

/// The Luau subtype an item's flags carry: the low byte holding 1, the value
/// Second Life's viewer uses as a script item's subtype for Lua
/// (`ScriptCompileTarget.cs` 23–24, read by `FromFlags` 148–153).
const LUAU_SUBTYPE: u32 = 0x0000_0001;

/// The name a Ferroan script's engine answers, held here as the literal the wire
/// carries and not through `Engine::Phlox.name()` (`ferroan_scripting`'s
/// `routing.rs` 112–121): `PhloxEngineHeader.PhloxName`
/// (`PhloxEngineHeader.cs` 69) is the string the viewer is told, and a test that
/// read it off the implementation would follow that implementation anywhere.
const ENGINE_PHLOX: &str = "InWorldz.Phlox";

/// The element recording `tools/script-control-oracle` writes, read by the two
/// tests below and by nothing else. It copies `EventQueueGetHandlers.cs`'s
/// `StartEvent` 48–56, `ScriptRunningEvent` 409–435 and `EndEventToBytes` 68–73
/// verbatim and renders them through the `UtopiaSkye.OpenMetaverse` 1.2.9
/// assemblies the pinned Tranquillity ships — the packages
/// `tools/parcel-id-oracle` references for the same reason — so every expected
/// element here is a byte string the pinned encoder wrote and not one re-derived
/// from the C# by the hand that wrote the builder.
const SCRIPT_CONTROL_CASES: &str = include_str!("../../../../../fixtures/script-control/cases.txt");
const SCRIPT_CONTROL_DIGEST: &str =
    include_str!("../../../../../fixtures/script-control/digest.txt");
/// The pin the recording is of. A recording taken anywhere else fails here rather
/// than comparing quietly, as `tests/trace_fixture`'s `PIN` does for Q799's.
const SCRIPT_CONTROL_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// One recorded element case: its name, the inputs the tool handed the pinned
/// encoder and the bytes the encoder wrote. `engines` is the recording's record of
/// whether the case passed an engine at all, so the seven-argument call and the
/// six-argument one are two recorded facts and not one derived here: 427's
/// `if (engine is not null)` is the pin's own branch and is held by the tool.
struct RecordedElement {
    name: String,
    target: String,
    object: String,
    item: String,
    running: bool,
    engines: bool,
    engine: String,
    engine_choice: String,
    xml: String,
}

/// Every recorded element case, in the order the tool wrote them. The `datagram`
/// lines beside them are the three inbound packets and belong to
/// `circuit_tests`, which reads the same file.
fn recorded_elements() -> Vec<RecordedElement> {
    let mut out = Vec::new();
    for line in SCRIPT_CONTROL_CASES.lines() {
        let Some(rest) = line.strip_prefix("element case=") else {
            continue;
        };
        // The xml is last and holds a space (`<uuid />`), so the split is on the
        // key and not on whitespace.
        let (head, xml) = rest
            .split_once(" xml=")
            .expect("an element line records its xml");
        let mut fields = head.split(' ');
        let name = fields
            .next()
            .expect("an element line names its case")
            .to_owned();
        let (mut target, mut object, mut item, mut running) = (None, None, None, None);
        let (mut engines, mut engine, mut choice) = (None, None, None);
        for field in fields {
            let (key, value) = field
                .split_once('=')
                .expect("an element field is key=value");
            match key {
                "target" => target = Some(value),
                "object" => object = Some(value),
                "item" => item = Some(value),
                "running" => {
                    running = Some(value.parse().expect("a recorded flag is true or false"))
                }
                "engines" => {
                    engines = Some(match value {
                        // The tool writes `on` and `off` and not the `true` and
                        // `false` `running=` carries, because this one is a fact about
                        // the call the encoder was handed and not about the script.
                        "on" => true,
                        "off" => false,
                        other => panic!("a recorded engine flag is on or off, not {other}"),
                    })
                }
                // The two names the case passed. `choice=` and `engine=` with no
                // text after the `=` are the pin's `string.Empty`, which
                // `Scene.Inventory.cs` 321-331 and 334-338 answer for a script no
                // loaded engine holds and one saved with no choice; they are not a
                // missing field, so both default to the empty string below.
                "engine" => engine = Some(value),
                "choice" => choice = Some(value),
                other => panic!("the fixture records an unknown element field {other}"),
            }
        }
        out.push(RecordedElement {
            name,
            target: target
                .expect("an element line records its target")
                .to_owned(),
            object: object
                .expect("an element line records its object id")
                .to_owned(),
            item: item
                .expect("an element line records its item id")
                .to_owned(),
            running: running.expect("an element line records its running state"),
            engines: engines.expect("an element line records whether it passed an engine"),
            engine: engine.unwrap_or_default().to_owned(),
            engine_choice: choice.unwrap_or_default().to_owned(),
            xml: xml.to_owned(),
        });
    }
    out
}

/// One recorded element case by name. A case the recording lost fails the test
/// that reads it, and does not silently compare against nothing.
fn recorded_element(name: &str) -> RecordedElement {
    recorded_elements()
        .into_iter()
        .find(|case| case.name == name)
        .unwrap_or_else(|| panic!("the fixture records no {name} element"))
}

/// What a region's event-queue sink has been handed: the agent it was handed to
/// and the element's bytes.
///
/// [`Scene::script_out`] is `Option<ScriptSender>` and `ScriptSender` is
/// `Arc<dyn Fn(Uuid, &[u8])>`, so the recorder is an `Arc` behind the closure and
/// the test holds the other `Arc`. The field is set directly and not through
/// [`TerrainFrame::set_script_sender`], because that posts a [`Request`] on the
/// frame's loop and waits for the answer, and every case but
/// `the_two_doors_a_shipped_region_uses_answer_on_the_installed_sink` drives
/// `Scene` with no loop running; that one opens the door itself over a real
/// frame, which is the only way its install can be witnessed.
#[derive(Default)]
struct ScriptQueue {
    took: Mutex<Vec<(Uuid, Vec<u8>)>>,
}

impl ScriptQueue {
    /// The recorder and the sink over it.
    fn new() -> (Arc<ScriptQueue>, ScriptSender) {
        let queue = Arc::new(Self::default());
        let sink: ScriptSender = {
            let queue = Arc::clone(&queue);
            Arc::new(move |agent: Uuid, element: &[u8]| {
                queue
                    .took
                    .lock()
                    .expect("the script recorder's lock")
                    .push((agent, element.to_vec()));
            })
        };
        (queue, sink)
    }

    /// What the sink has taken, drained.
    fn take(&self) -> Vec<(Uuid, Vec<u8>)> {
        std::mem::take(&mut *self.took.lock().expect("the script recorder's lock"))
    }
}

/// The elements one recorder holds, waiting for `want` of them under [`SETTLE`],
/// for the reason [`replies`] gives: the sink runs on the script thread's command
/// loop, so the element lands a hop after the post returns.
fn queued(queue: &ScriptQueue, want: usize) -> Vec<(Uuid, Vec<u8>)> {
    let deadline = Instant::now() + SETTLE;
    let mut seen = queue.take();
    while seen.len() < want && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        seen = queue.take();
    }
    seen
}

/// The event form a default region takes, end to end through the packet's own
/// door (the first review's FIX 2).
///
/// `SendScriptRunningReply` (`LLClientView.cs` 3697–3717 at Pin10) asks the scene
/// for an `IEventQueue` and sends the UDP packet only when the answer is null
/// (3700–3707); with a module it calls `ScriptRunningEvent` (3715) and sends no
/// packet at all. Ferroan's per-viewer event queue is `ferroan_client`'s
/// `CapsRegistry`, and the region installs the sink over
/// `CapsRegistry::enqueue_raw_for` in `crates/ferroan-region/src/startup.rs`, so
/// this scene installs one and the read has to come back as an element.
///
/// Two viewers are seated, so the element naming the asker is a witness and not a
/// tautology: a reply that went to the region at large would pass a test with one
/// seat. Both feeds are drained after [`quiet`] — the barrier that turns "nothing
/// arrived" into an observation and not a guess about how long the script thread
/// takes — because the two forms are alternatives, and a region that sent both
/// would answer a viewer twice for one read.
///
/// The item carries the Luau subtype, so the element's `Luau` and `LuauLanguage`
/// fields witness that the target is read off the stored item the way
/// `Scene.GetScriptCompileTarget` (`Scene.Inventory.cs` 271–275) reads it and not
/// hardcoded: `blank_item` gives every item `flags: 0` (`xml_read.rs` 1017), so a
/// builder that never read the item would say `Mono` here.
#[test]
fn a_region_with_an_event_queue_answers_on_the_queue_and_on_no_feed() {
    let (mut scene, thread) = counting_scene_flagged(Uuid::from_u128(SCRIPT_AGENT), LUAU_SUBTYPE);
    let asker = Uuid::from_u128(SCRIPT_AGENT);
    let bystander = Uuid::from_u128(SCRIPT_OTHER);
    let part = Uuid::from_u128(SCRIPT_PART);
    let item = Uuid::from_u128(SCRIPT_ITEM);
    scene.presences.insert(
        bystander,
        Avatar::new(bystander, pose_at([130.0, 128.0, 25.0]), false, serials()),
    );
    let asker_feed = seat_viewer(&mut scene, asker);
    let bystander_feed = seat_viewer(&mut scene, bystander);
    let (queue, sink) = ScriptQueue::new();
    scene.script_out = Some(sink);
    let counter = Counter::start(&thread, item, part);

    apply(
        Inbound::GetScriptRunning {
            agent: asker,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    let answered = queued(&queue, 1);
    assert_eq!(
        answered.len(),
        1,
        "the read answers once, and as an element"
    );
    assert_eq!(
        answered[0].0, asker,
        "`Enqueue(…, avatarID)` at 434 names the viewer who asked"
    );
    assert_eq!(
        String::from_utf8_lossy(&answered[0].1),
        recorded_element("luau-running").xml.as_str(),
        "the element is the recording's own bytes for a running Luau script"
    );

    quiet(&thread);
    assert!(
        drain_replies(&asker_feed).is_empty(),
        "3700–3707 sends the packet only with no event queue, so the element \
         replaces it and does not accompany it"
    );
    assert!(
        drain_replies(&bystander_feed).is_empty(),
        "and no other viewer is told"
    );
    assert!(
        counter.running(&thread),
        "a read changes nothing, as 3576–3579's trigger is a read"
    );
}

/// The engine pair rides the viewer that asked for it, per read and not latched
/// (the second review's FIX 2).
///
/// `LLClientView.WantsScriptEngines` (3719–3724 at Pin10) reads
/// `m_scene.CapsModule?.GetCapsForUser(CircuitCode).Flags` at the moment
/// `SendScriptRunningReply` builds the element (3711–3712), so what the pin asks
/// is the seed request that viewer already made and nothing about the script. Two
/// viewers ask about one item here, over the probe a shipped region installs:
/// true for the viewer that listed `SetScriptEngine` in its seed request and false
/// for the one that did not. Both answers are the recording's own bytes —
/// `engines-luau-held` and `luau-running`, one item, one target and one running
/// state, differing only in the pair 427 writes — so a builder that ignored the
/// probe, one that read it once at login, and one that answered every viewer the
/// same all fail here.
///
/// The third read drops the probe, which is the pin's `CapsModule?` null: no
/// viewer is told a script's engines, and the scene logs nothing about it.
#[test]
fn the_engine_pair_rides_only_the_viewer_that_asked_for_engines() {
    let (mut scene, thread) = counting_scene_flagged(Uuid::from_u128(SCRIPT_AGENT), LUAU_SUBTYPE);
    let asker = Uuid::from_u128(SCRIPT_AGENT);
    let bystander = Uuid::from_u128(SCRIPT_OTHER);
    scene.presences.insert(
        bystander,
        Avatar::new(bystander, pose_at([130.0, 128.0, 25.0]), false, serials()),
    );
    let asker_feed = seat_viewer(&mut scene, asker);
    let bystander_feed = seat_viewer(&mut scene, bystander);
    let (queue, sink) = ScriptQueue::new();
    scene.script_out = Some(sink);
    // The probe `crates/ferroan-region/src/startup.rs` installs over
    // `CapsRegistry::seed_flags`: this viewer listed `SetScriptEngine` in its
    // seed request and that one did not. The latch behind it is what the registry
    // holds, and the test holds the other end so the last read can drop it.
    let listed = Arc::new(AtomicBool::new(true));
    let probe: ScriptEnginesWanted = {
        let listed = Arc::clone(&listed);
        Arc::new(move |agent: Uuid| agent == asker && listed.load(Ordering::Acquire))
    };
    scene.script_engines_wanted = Some(probe);
    let counter = Counter::start(
        &thread,
        Uuid::from_u128(SCRIPT_ITEM),
        Uuid::from_u128(SCRIPT_PART),
    );

    apply(
        Inbound::GetScriptRunning {
            agent: asker,
            object_id: Uuid::from_u128(SCRIPT_PART),
            item_id: Uuid::from_u128(SCRIPT_ITEM),
        },
        &mut scene,
    );
    let told = queued(&queue, 1);
    assert_eq!(
        String::from_utf8_lossy(&told[0].1),
        recorded_element("engines-luau-held").xml.as_str(),
        "a viewer that listed SetScriptEngine is told the engines of a script the \
         region holds on Phlox"
    );

    apply(
        Inbound::GetScriptRunning {
            agent: bystander,
            object_id: Uuid::from_u128(SCRIPT_PART),
            item_id: Uuid::from_u128(SCRIPT_ITEM),
        },
        &mut scene,
    );
    let not_told = queued(&queue, 1);
    assert_eq!(
        not_told[0].0, bystander,
        "the second answer is the second viewer's and not the first's again"
    );
    assert_eq!(
        String::from_utf8_lossy(&not_told[0].1),
        recorded_element("luau-running").xml.as_str(),
        "a viewer that did not list SetScriptEngine is told nothing about engines, \
         for the same item the last read answered with the pair"
    );

    // The pin's `CapsModule?` null. The latch still says the asker listed the
    // name, so what changes the answer is the probe going away and not the seed
    // request it would have read.
    scene.script_engines_wanted = None;
    apply(
        Inbound::GetScriptRunning {
            agent: asker,
            object_id: Uuid::from_u128(SCRIPT_PART),
            item_id: Uuid::from_u128(SCRIPT_ITEM),
        },
        &mut scene,
    );
    let unasked = queued(&queue, 1);
    assert_eq!(
        String::from_utf8_lossy(&unasked[0].1),
        recorded_element("luau-running").xml.as_str(),
        "a scene with no probe answers the five-argument element and logs nothing"
    );

    quiet(&thread);
    assert!(
        drain_replies(&asker_feed).is_empty() && drain_replies(&bystander_feed).is_empty(),
        "3700–3707 sends the packet only with no event queue, so neither viewer \
         gets one for any of the three reads"
    );
    assert!(
        counter.running(&thread),
        "a read tells a viewer and changes no script"
    );
}

/// The two doors a shipped region uses, and the wire their product answers on
/// (the first review's FIX 2).
///
/// Every other case in this file drives `Scene` with no frame loop running and
/// sets `script_out` beside the read, which is the shape of one unit of the body.
/// A shipped region does neither: `crates/ferroan-region/src/startup.rs` installs
/// the sink over `CapsRegistry::enqueue_raw_for` through
/// [`TerrainFrame::set_script_sender`], which posts `Request::ScriptOut` on the
/// frame's own loop, and the circuit's `SceneCall::GetScriptRunning` arm calls
/// [`TerrainFrame::get_script_running`], which pushes the inbound. So the form a
/// viewer really reads back is the product of two doors no other case here opens,
/// and an install that were missing — or one that landed after logins were
/// enabled, the order this branch's `558c3e5981` nearly shipped — would answer on
/// the packet form while every case above stayed green.
///
/// The frame is real and so is its script thread: one stored part carries a
/// running LSL item and is started through the region's own start door, because a
/// read answers nothing at all for an item the engine holds no session for
/// (`PhloxEngine.cs` 1022–1034). The element's bytes are the recording's
/// `luau-running` case, whose object and item ids are this file's two constants
/// and whose compile target the stored item's flags carry, so what the shipped
/// wire answers is measured against the pin's encoder and not against another
/// re-derivation of it. [`quiet`] is the barrier the packet form's absence reads
/// past, and the two forms are one `match` inside the sink
/// (`scene_script_control.rs` 288–310), so the element's arrival is what proves
/// the packet branch did not run for the same read.
#[test]
fn the_two_doors_a_shipped_region_uses_answer_on_the_installed_sink() {
    let part_id = Uuid::from_u128(SCRIPT_PART);
    let item_id = Uuid::from_u128(SCRIPT_ITEM);
    let owner = Uuid::from_u128(SCRIPT_AGENT);

    let mut part = crate::xml::blank_part();
    part.uuid = part_id;
    part.owner_id = owner;
    let mut item = crate::xml::blank_item(1);
    item.item_id = item_id;
    item.asset_id = Uuid::from_u128(SCRIPT_ASSET);
    item.inv_type = crate::region_start::INV_TYPE_LSL;
    item.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    item.owner_id = owner;
    item.current_permissions = ferroan_types::PERM_MODIFY | ferroan_types::PERM_COPY;
    item.running = true;
    item.flags = LUAU_SUBTYPE;
    part.items.push(item);

    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .expect("the frame admits the stored group");
    let (_seat, feed, _seeds) = attach(&frame, owner);

    let (notes_tx, _notes) = mpsc::channel::<RegionNote>();
    let started = frame
        .start_region_script(
            crate::region_start::RegionScriptItem {
                item_id,
                part_id,
                asset_id: Uuid::nil(),
            },
            COUNTER.as_bytes(),
            true,
            Box::new(move |note| {
                let _ = notes_tx.send(note);
            }),
            shipped_layout(),
        )
        .expect("the start posted")
        .blocking_wait()
        .expect("the start answered");
    assert!(
        matches!(
            started,
            crate::region_start::RegionScriptOutcome::Started { .. }
        ),
        "the engine holds a session for the item, which is what makes the read \
         answer at all: {started:?}"
    );

    let (queue, sink) = ScriptQueue::new();
    frame
        .set_script_sender(sink)
        .expect("the install posted")
        .blocking_wait()
        .expect("the install answered");

    frame
        .get_script_running(owner, part_id, item_id)
        .expect("the read posted");
    let answered = queued(&queue, 1);
    assert_eq!(
        answered.len(),
        1,
        "the read answers once, on the sink the frame's door installed"
    );
    assert_eq!(
        answered[0].0, owner,
        "`Enqueue(…, avatarID)` at 434 names the viewer who asked"
    );
    assert_eq!(
        String::from_utf8_lossy(&answered[0].1),
        recorded_element("luau-running").xml.as_str(),
        "the element is the recording's own bytes for a running Luau script"
    );

    let thread = frame
        .script_thread_handle()
        .expect("the frame's worker")
        .blocking_wait()
        .expect("the worker handle")
        .expect("the frame started no script thread");
    quiet(&thread);
    assert!(
        drain_replies(&feed).is_empty(),
        "3700–3707 sends the packet only with no event queue, so the installed \
         sink replaces it and does not accompany it"
    );
}

/// The element's payload against the pin's own encoder, field for field.
///
/// Every literal below is read off `EventQueueGetHandlers.ScriptRunningEvent`
/// (`EventQueueGetHandlers.cs` 409–435 at Pin10) with the emitter each field
/// takes named, and the six emitters are **not all in one repository**.
/// `StartEvent` 48–56, which opens the closed map and writes `message` and
/// `body`, and `EndEventToBytes` 68–73, which closes body and event, are in that
/// same file. The four `Add*` calls it makes between them are
/// `LLSDxmlEncode2`'s — libopenmetaverse
/// `OpenMetaverse.StructuredData/LLSD/LLSDxmlEncode.cs` 40 at
/// `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, the libopenmetaverse pin
/// `docs/REFERENCES.md` 14 records — at `AddArrayAndMap` 440–445, which opens
/// `Script`, `AddElem(string, UUID)` 675–689, which writes a uuid and `<uuid />`
/// for a zero one, `AddElem(string, bool)` 456–466, which writes
/// `<boolean>1</boolean>` and `<boolean>0</boolean>`, and `AddEndMapAndArray`
/// 113–116, which closes the element's map and array. This repository's own
/// `Source/OpenSim.Framework/LLSDxmlEncode.cs` holds a class of the same shape
/// at 38 named `LLSDxmlEncode`, taking a `StringBuilder` where `LLSDxmlEncode2`
/// takes an `osUTF8`, and numbering those four methods 412–417, 656–670,
/// 434–445 and 107–110; it is not what `EventQueueGetHandlers.cs` calls, and
/// `frame/scene_script_control.rs` gives the full comparison together with the
/// `osUTF8Const` constant each of them writes through.
///
/// The expected bytes are **recorded, not re-derived here**.
/// `tools/script-control-oracle` copies those three methods verbatim, runs them
/// through the `UtopiaSkye.OpenMetaverse` 1.2.9 assemblies the pinned
/// Tranquillity ships and writes `fixtures/script-control/cases.txt`; the test
/// below compares the builder against that file, and
/// [`the_element_fixture_is_the_pinned_recording`] holds its digest and its pin
/// line, so a hand-edited case cannot pass as a recorded one. The tool refuses to
/// run against any other build: it checks both assemblies' informational version,
/// `1.2.9+a3596616c1`, which carries the package version and the libopenmetaverse
/// commit it was built from. What no recording holds is the envelope —
/// `EventQueueGetModule.GetEvents` batches the queue's elements under
/// `EventHeader` = `<llsd><map><key>events</key><array>` (437) — and that is the
/// cap's and not the element's. An earlier round of this row derived the same six
/// strings by reading the C# and checked them against a probe under `.scratch/`;
/// `docs/found/Q846.md` records both that run and the recording that replaced it.
///
/// Five things a builder could get wrong are each red on one case: the
/// compile target's three arms (the `if` at 417 sends `Mono` alone for
/// `Unspecified` and three fields otherwise, with `LuauLanguage` true for `Luau`
/// and not for `LslOnLuau`), the running flag's spelling when it is false, the
/// uuid's zero form, the pair of engine fields 427 writes only where the caller
/// passed an engine, and the key order. Each case also holds the recording's own
/// record of the inputs it was rendered from, so a case whose ids or target
/// drifted from what the builder is given cannot compare a different element and
/// pass for the wrong reason.
/// One row of the element test's table, in the order the recording writes its
/// fields: the case's name in the fixture, the target the recording names, the
/// two ids, the running state, the compile target the builder is handed, the two
/// engine names it is handed where the recording passed an engine at all and
/// `None` for the rows 427's `if` skips, and what the pin's arm writes for it.
type ElementCase = (
    &'static str,
    &'static str,
    u128,
    u128,
    bool,
    ScriptCompileTarget,
    Option<(&'static str, &'static str)>,
    &'static str,
);

#[test]
fn the_event_element_matches_the_pins_encoder_field_for_field() {
    // The two zero-id rows are 675–689's `e.IsZero()` arm at 681: a nil uuid is
    // `<uuid />`, self-closed and empty, and not `<uuid>00000000-…</uuid>`. The
    // emitter holds that branch itself rather than leaving it to a caller, and
    // the packet reaches the first of the two rows: `get_script_running` resolves
    // the part only to read the compile target and the two engine fields, and
    // echoes the object id the viewer named into the reply without gating on that
    // resolution, so a viewer naming a nil ObjectID beside a live ItemID does
    // reach 681. `both-nil` is the row no packet reaches, because the engine holds
    // no session for a nil item and `ask_region_lifecycle` answers `None` for one;
    // it stands on the emitter's own arm and not on a caller's.
    let cases: [ElementCase; 10] = [
        (
            "unspecified-running",
            "unspecified",
            SCRIPT_PART,
            SCRIPT_ITEM,
            true,
            ScriptCompileTarget::Unspecified,
            None,
            // 417–420: `Unspecified` sends `Mono` and nothing else. This is the
            // arm every Ferroan item takes today, `flags: 0` and all.
            "419 sends Mono true and no Luau field",
        ),
        (
            "unspecified-stopped",
            "unspecified",
            SCRIPT_PART,
            SCRIPT_ITEM,
            false,
            ScriptCompileTarget::Unspecified,
            None,
            // 416 with a false `running`: the same emitter, the other spelling.
            "456–466 writes 0 for false and 1 for true, and nothing else changes",
        ),
        (
            "luau-running",
            "luau",
            SCRIPT_PART,
            SCRIPT_ITEM,
            true,
            ScriptCompileTarget::Luau,
            None,
            // 421–426: a Luau target sends `Mono` false, `Luau` true and
            // `LuauLanguage` true.
            "423–425 sends the three fields in this order",
        ),
        (
            "lsluau-running",
            "lsluau",
            SCRIPT_PART,
            SCRIPT_ITEM,
            true,
            ScriptCompileTarget::LslOnLuau,
            None,
            // The other Luau target: `LuauLanguage` is `target == Luau` (425),
            // so `LslOnLuau` sends it false and `Mono` false with `Luau` true.
            "425's comparison is against `Luau` alone",
        ),
        (
            "object-nil",
            "unspecified",
            0,
            SCRIPT_ITEM,
            true,
            ScriptCompileTarget::Unspecified,
            None,
            "681–682 writes `<uuid />` for the zero id and keeps the item's text",
        ),
        (
            "both-nil",
            "unspecified",
            0,
            0,
            true,
            ScriptCompileTarget::Unspecified,
            None,
            "681–682 writes `<uuid />` for both zero ids",
        ),
        (
            "engines-held",
            "unspecified",
            SCRIPT_PART,
            SCRIPT_ITEM,
            true,
            ScriptCompileTarget::Unspecified,
            Some((ENGINE_PHLOX, "")),
            // 427–431 with the names `Scene.GetScriptEngineRunning`
            // (321–331) and `GetScriptEngineChoice` (334–338) answer for a
            // script a loaded engine holds and one saved with no choice: the
            // pair comes last, after the target fields, and an empty name is
            // `<string />` (LLSDxmlEncode.cs 672–686) and not an absent key.
            "427–431 appends Engine then EngineChoice, and the empty choice is `<string />`",
        ),
        (
            "engines-yengine-choice",
            "unspecified",
            SCRIPT_PART,
            SCRIPT_ITEM,
            true,
            ScriptCompileTarget::Unspecified,
            Some((ENGINE_PHLOX, "YEngine")),
            // `ScriptEngineChoices.s_table` (209–213) holds YEngine first, so
            // this is the choice the pin's `NameFor` answers for an item whose
            // flags carry the YEngine bit, and it is the engine the viewer
            // asked to be told about rather than the one that holds the script.
            "the choice is the saved one and is not the engine holding the script",
        ),
        (
            "engines-no-engine",
            "unspecified",
            SCRIPT_PART,
            SCRIPT_ITEM,
            true,
            ScriptCompileTarget::Unspecified,
            Some(("", "")),
            // The empty engine `GetScriptEngineRunning` answers where no loaded
            // module holds the script, which is the pin's own case and not a
            // nil: `engine is not null` is still true, so the pair is written
            // and both names are `<string />`.
            "427's test is against null and an empty name still writes the pair",
        ),
        (
            "engines-luau-held",
            "luau",
            SCRIPT_PART,
            SCRIPT_ITEM,
            true,
            ScriptCompileTarget::Luau,
            Some((ENGINE_PHLOX, "")),
            // The pair follows the target's three fields, so 427's test and the
            // `if` at 417 are independent and a Luau item tells its engines.
            "the engine fields come after the Luau three and are not part of them",
        ),
    ];

    for (name, target, object, item, running, compiled, engines, why) in cases {
        let recorded = recorded_element(name);
        let object = Uuid::from_u128(object);
        let item = Uuid::from_u128(item);
        assert_eq!(
            recorded.target, target,
            "{name}: the recording is of this target"
        );
        assert_eq!(
            recorded.object,
            object.to_string(),
            "{name}: the recording is of this object id"
        );
        assert_eq!(
            recorded.item,
            item.to_string(),
            "{name}: the recording is of this item id"
        );
        assert_eq!(
            recorded.running, running,
            "{name}: the recording is of this running state"
        );
        // Whether the tool passed an engine is a recorded fact and not one read
        // off the names: `engines-no-engine` passes two empty strings, so the
        // names cannot say it and only the recording can.
        assert_eq!(
            recorded.engines,
            engines.is_some(),
            "{name}: the recording is of this call, seven arguments or six"
        );
        assert_eq!(
            (recorded.engine.as_str(), recorded.engine_choice.as_str()),
            engines.unwrap_or(("", "")),
            "{name}: the recording is of these two names"
        );
        let (engine, engine_choice) = engines.unwrap_or(("", ""));
        assert_eq!(
            String::from_utf8_lossy(&script_running_event(
                object,
                item,
                running,
                compiled,
                engines.is_some(),
                engine,
                engine_choice
            ))
            .into_owned(),
            recorded.xml,
            "{name}: {why}"
        );
    }

    // A case the recording lost or gained is a case this table does not hold, so
    // the two sets are the same size and not merely overlapping.
    assert_eq!(
        recorded_elements().len(),
        cases.len(),
        "every recorded element case is held here"
    );
}

/// The recording is the tool's and of the pin: the digest covers the whole file,
/// the header lines with it, so a hand-edited case cannot pass as a recorded one.
#[test]
fn the_element_fixture_is_the_pinned_recording() {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(SCRIPT_CONTROL_CASES.as_bytes());
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest,
        SCRIPT_CONTROL_DIGEST.trim(),
        "the fixture is the tool's output"
    );
    assert!(
        SCRIPT_CONTROL_CASES.contains(&format!("# pin {SCRIPT_CONTROL_PIN} ")),
        "the fixture's own header names the pin it was recorded at"
    );
}

/// The region's permissions mode and the object's worn state, read at the frame's
/// own door (the first review's FIXes 3 and 4).
///
/// Two wirings, one object and two actors. `CanResetScript`'s first statement is
/// `if (m_bypassPermissions) return m_bypassPermissionsValue;`
/// (`PermissionsModule.cs` 2543), ahead of `GetGroupByPrim` (2545), and a region
/// with no permissions module installed has no handler for the scene to consult,
/// so the handler-less `Scene.CanResetScript` answers true (`Scene.Permissions.cs`
/// 814–826). And `GetObjectPermissions` answers 0 for a worn group (961–962)
/// ahead of the group and everyone slots, while a viewer can stand inside the
/// object it is asking about. The two gates hard-coded `PermissionMode::Enforce`
/// and built their target through `Scene::with_target`, whose `attachment: false`
/// is the derez path's on purpose.
///
/// The observable is the reset's own effect: `queue_region_reset` re-runs
/// `state_entry`, so a reset that lands says the count it begins at again and a
/// refused one says nothing. Four rounds, each red on one wrong wiring — the
/// member refused on the worn object (the worn flag), the owner admitted on that
/// same object (958–959 runs ahead of 961–962, and the proof that the first round
/// was a refusal and not a scene that cannot reset at all), the member admitted
/// on it under `NoModule` (the mode arm, which runs ahead of everything), and the
/// member admitted once the object is off the wearer (so the first refusal was the
/// flag and not the masks, which the group slot would have answered for them).
#[test]
fn both_script_gates_read_the_regions_mode_and_the_worn_flag() {
    let wearer = Uuid::from_u128(SCRIPT_WEARER);
    let member = Uuid::from_u128(SCRIPT_OTHER);
    let part = Uuid::from_u128(SCRIPT_PART);
    let item = Uuid::from_u128(SCRIPT_ITEM);
    let mut deeded = cube_group(SCRIPT_PART, 9);
    stock(&mut deeded.parts[0], wearer, SCRIPT_ITEM);
    // Moddable to the member's group and owned by nobody in it, so the group slot
    // is the only thing that can admit them and no mask is a reason for a
    // refusal. `stock` leaves `group_id` nil and `group_mask` at zero.
    deeded.parts[0].group_id = Uuid::from_u128(SCRIPT_GROUP);
    deeded.parts[0].group_mask = ferroan_types::PERM_MODIFY | ferroan_types::PERM_COPY;
    let (mut scene, agent) = attachment_scene(vec![deeded]);
    assert_eq!(
        agent, wearer,
        "the scene seats the agent this case stocked for"
    );
    let thread = Arc::new(ScriptThread::start().expect("the script thread started"));
    scene.script_clock.thread = Some(Arc::clone(&thread));
    seat_viewer(&mut scene, wearer);
    let powers = [(Uuid::from_u128(SCRIPT_GROUP), 0_u64)]
        .into_iter()
        .collect();
    seat_viewer_with_groups(&mut scene, member, powers);
    let worn_root = scene.objects.groups[0].parts[0].local_id;
    assert!(
        scene.add_attachment(wearer, worn_root, 4).is_some(),
        "the object is worn by the agent present at its point"
    );
    let mut counter = Counter::start(&thread, item, part);

    // The member on the worn object under enforcement: 961–962 answers 0 ahead of
    // the group slot, so the reset is refused and the count says nothing.
    let before = counter.said.len();
    apply(
        Inbound::ScriptReset {
            agent: member,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert_eq!(
        counter.said.len(),
        before,
        "961–962 refuses a worn group before it weighs the group slot"
    );

    // The owner on that same worn object: 958–959 returns first, so the same gate
    // admits them and the reset lands.
    apply(
        Inbound::ScriptReset {
            agent: wearer,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert_eq!(
        counter.said.len(),
        before + 1,
        "958–959 runs ahead of the worn arm, and this scene can reset at all"
    );
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 0"),
        "the reset ran `state_entry` again"
    );

    // The member again on a region with no permissions module: the handler-less
    // scene answers true and the worn object is beside the point, because 2543's
    // arm runs ahead of `GetGroupByPrim`.
    scene.permission_mode = PermissionMode::NoModule;
    apply(
        Inbound::ScriptReset {
            agent: member,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert_eq!(
        counter.said.len(),
        before + 2,
        "814–826 answers true with no handler, on an object whose masks refuse \
         this actor"
    );

    // And the member on the same object once it is off the wearer: the group slot
    // answers, so the first round's refusal was the worn flag.
    scene.permission_mode = PermissionMode::Enforce;
    assert!(
        scene.remove_attachment(wearer, worn_root),
        "the object came off the wearer"
    );
    apply(
        Inbound::ScriptReset {
            agent: member,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert_eq!(
        counter.said.len(),
        before + 3,
        "977 reads the group slot once the worn arm no longer answers"
    );
}

/// The region's `allowed_script_editors` key, carried to the checkbox gate.
///
/// `PermissionsModule.CanEditScript`'s second rule (1426–1427) refuses an
/// ordinary owner when `m_allowedScriptEditors == UserSet.Administrators`, ahead
/// of the masks `CanViewScript` reaches through at 1432, and the key moves that
/// field off its `UserSet.All` initializer (102, 177–178). The object below is
/// the case the rule names: [`counting_scene`]'s owner owns a modifiable object
/// with a copyable, modifiable script, so every mask admits them and one value
/// the region reads at startup is the only thing left that can refuse them.
///
/// What this holds is the carry and not the rule. `object_permissions.rs` holds
/// the rule's arms and `config.rs` holds the key's parse; between them sits a
/// `StoredScene` field the frame fills once at startup and both script gates
/// read, and a gate that stopped reading it would pass every assertion in either
/// of those two files.
///
/// The acts are the pin's own order. 1424's bypass arm runs first, so the two
/// handler-less modes answer true whatever the key says; the reset is
/// `CanResetScript` (2540–2553), which reads no such field; and the read has no
/// gate at all (3576–3579), so it answers the flag a refused write left.
#[test]
fn the_regions_script_editors_setting_refuses_the_owner_at_the_checkbox() {
    let agent = Uuid::from_u128(SCRIPT_AGENT);
    let part = Uuid::from_u128(SCRIPT_PART);
    let item = Uuid::from_u128(SCRIPT_ITEM);
    let (mut scene, thread) = counting_scene(agent);
    let feed = seat_viewer(&mut scene, agent);
    let mut counter = Counter::start(&thread, item, part);
    counter.touch(&thread);
    counter.touch(&thread);
    assert_eq!(counter.said.len(), 3, "the count stands at two, running");

    // (245), the tick this case wants. Every act below is this one call with a
    // different region behind it, so a gate that read nothing but the masks
    // would answer the same way six times.
    let write = |scene: &mut Scene, running: bool| {
        apply(
            Inbound::SetScriptRunning {
                agent,
                object_id: part,
                item_id: item,
                running,
            },
            scene,
        );
    };

    // The region's default, the key absent: the pin's initializer is
    // `UserSet.All` (102), so the owner's checkbox writes.
    assert!(
        !scene.objects.script_editors_admins_only(),
        "the stored scene starts at the pin's initializer"
    );
    write(&mut scene, false);
    counter.settle(&thread);
    assert!(
        !counter.running(&thread),
        "the default admits the owner's stop"
    );
    write(&mut scene, true);
    counter.settle(&thread);
    assert!(counter.running(&thread), "and admits the start");

    // `gods`: the same owner, the same object and the same item are refused at
    // 1426–1427, the flag holds, the script keeps saying, and the read — which
    // has no gate — answers the flag the refused write left on. The write goes
    // through the `Arc<StoredScene>` rather than the region's `TerrainFrame`
    // door, which is that door's whole body: the region has no other handle on
    // the frame thread's scene.
    scene.objects.set_script_editors_admins_only(true);
    write(&mut scene, false);
    counter.settle(&thread);
    assert!(
        counter.running(&thread),
        "1426–1427 refused the stop, ahead of the masks 1432 reaches"
    );
    counter.touch(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 3"),
        "a script the region will not stop still runs, and its count still climbs"
    );
    apply(
        Inbound::GetScriptRunning {
            agent,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    let asked = replies(&feed, 1);
    assert_eq!(asked.len(), 1, "the read answers once");
    assert!(
        asked[0].script.running,
        "and answers the flag, which the refused write left on"
    );

    // The reset is the other gate, and `CanResetScript` (2540–2553) reads no
    // editors field: under the same setting it lands and takes the count to zero.
    apply(
        Inbound::ScriptReset {
            agent,
            object_id: part,
            item_id: item,
        },
        &mut scene,
    );
    counter.settle(&thread);
    assert_eq!(
        counter.said.last().map(String::as_str),
        Some("n 0"),
        "2540–2553 knows nothing of the key, so the reset ran `state_entry` again"
    );

    // 1424's bypass arm runs ahead of the rule, so the two handler-less modes
    // answer true whatever the key says.
    for mode in [PermissionMode::Bypass, PermissionMode::NoModule] {
        scene.permission_mode = mode;
        write(&mut scene, false);
        counter.settle(&thread);
        assert!(
            !counter.running(&thread),
            "{mode:?} answers true at 1424, before 1426 is reached"
        );
        write(&mut scene, true);
        counter.settle(&thread);
        assert!(counter.running(&thread), "{mode:?} admits the start too");
    }

    // Back under enforcement, the rule's second conjunct holds: the administrator
    // 1427 names is not refused, and the region installs that answer the way
    // `StaffGate::is_administrator` gives it — here the rule names the acting
    // agent, which is the only agent 1427 ever asks about.
    scene.permission_mode = PermissionMode::Enforce;
    let parcels = Arc::new(crate::parcels::test_parcel_cover(agent, 0));
    parcels.set_administrator(Arc::new(move |asked| asked == agent));
    scene.parcels = Some(parcels);
    assert!(
        scene.is_administrator(agent),
        "the region's rule now names this agent an administrator"
    );
    write(&mut scene, false);
    counter.settle(&thread);
    assert!(
        !counter.running(&thread),
        "1427's `!IsAdministrator(userID)` is false for an administrator"
    );
}

/// The key's numeric and comma-separated forms, through the same checkbox gate.
///
/// The review's first finding is a setting the region's parser left open: with
/// `[Permissions] allowed_script_editors = 1` the pin's `Enum.Parse` (598) still
/// reaches `UserSet.Administrators`, so 1426–1427 still refuses an ordinary
/// owner, while the comparison this project had kept matched only the two words
/// `gods` and `administrators`. The fourth review's first finding is the same
/// shape one arm further on: 598 also accepts a comma-separated list of the
/// enum's member names and combines their values, so `All, Administrators`
/// reaches 1 too, and a conversion that compared the whole setting to one name
/// left that text open. `config.rs` carries both arms now and
/// `script_editors_setting_matches_the_recorded_parse` compares them against the
/// recording; this holds the other half of the wire, that over the same owner,
/// object and item as the case above the checkbox gate refuses the owner exactly
/// where the recording says `CanEditScript` refused them.
///
/// The answers are read from the recording rather than typed here, so the boolean
/// the gate is driven with is the one the pin's own `CanEditScript` gave for that
/// text. What this test compares is therefore the pin's answer against the gate's
/// behaviour, and the text-to-boolean comparison itself belongs to
/// `script_editors_setting_matches_the_recorded_parse`, which is the test that puts
/// every recorded text through the region's conversion.
/// `numeric-zero` is here beside `numeric-one`, and `comma-all-all` beside
/// `comma-all-administrators`, because a gate that refused every text of the key
/// would pass the first half of this test and prove nothing.
#[test]
fn the_numeric_script_editors_setting_refuses_the_owner_at_the_checkbox() {
    let agent = Uuid::from_u128(SCRIPT_AGENT);
    let part = Uuid::from_u128(SCRIPT_PART);
    let item = Uuid::from_u128(SCRIPT_ITEM);

    #[derive(serde::Deserialize)]
    struct Recording {
        /// The revision the recording was taken at, which this test asserts
        /// beside the region test's own: the gate is compared against the pin's
        /// answers, so a fixture recorded at another pin would compare the gate
        /// against a different module and read as a pass.
        revision: String,
        cases: Vec<Case>,
    }
    #[derive(serde::Deserialize)]
    struct Case {
        input: Input,
        expected: Expected,
    }
    #[derive(serde::Deserialize)]
    struct Input {
        name: String,
    }
    #[derive(serde::Deserialize)]
    struct Expected {
        /// What the pin answered for the ordinary owner: `true` admits them.
        owner: bool,
    }
    let recording: Recording = serde_json::from_str(include_str!(
        "../../../../../fixtures/permissions/script-editors.json"
    ))
    .expect("the permissions recording is committed");
    assert_eq!(
        recording.revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the recording stands at the pin REFERENCES.md names, so the answers \
         below are the pin's and not another revision's"
    );
    let admitted = |name: &str| {
        recording
            .cases
            .iter()
            .find(|case| case.input.name == name)
            .unwrap_or_else(|| panic!("the recording carries {name}"))
            .expected
            .owner
    };
    assert!(
        admitted("key-absent"),
        "the pin's initializer is UserSet.All (102)"
    );
    assert!(
        !admitted("numeric-one"),
        "1 is UserSet.Administrators to the parse at 598"
    );
    assert!(
        admitted("numeric-zero"),
        "0 is the enum's other value (70–74), so the gate stays open"
    );
    assert!(
        !admitted("comma-all-administrators"),
        "`All, Administrators` combines to UserSet.Administrators at 598"
    );
    assert!(
        admitted("comma-all-all"),
        "`All, All` combines to the enum's other value, so the gate stays open"
    );

    for name in [
        "numeric-one",
        "numeric-zero",
        "comma-all-administrators",
        "comma-all-all",
    ] {
        // The gate is driven with the answer the pin recorded for this text, so
        // `opens` is what `CanEditScript` gave the ordinary owner and `!opens`
        // is the key's reading of it: admins-only refuses, `All` admits.
        let opens = admitted(name);
        let (mut scene, thread) = counting_scene(agent);
        let _feed = seat_viewer(&mut scene, agent);
        let mut counter = Counter::start(&thread, item, part);
        counter.touch(&thread);
        counter.touch(&thread);
        assert_eq!(
            counter.said.len(),
            3,
            "{name}: the count stands at two, running"
        );
        scene.objects.set_script_editors_admins_only(!opens);
        apply(
            Inbound::SetScriptRunning {
                agent,
                object_id: part,
                item_id: item,
                running: false,
            },
            &mut scene,
        );
        counter.settle(&thread);
        assert_eq!(
            counter.running(&thread),
            !opens,
            "{name}: the owner's stop is {} at the checkbox",
            if opens { "admitted" } else { "refused" }
        );
    }
}
