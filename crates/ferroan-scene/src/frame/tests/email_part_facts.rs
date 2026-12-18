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
//!
//! The last two tests drive the other half of the seam: the seat
//! `TerrainFrame::run` installs, from a region start through the frame's own
//! `StartRegionScript` handler, so that `set_part_facts_ask`, the thread's
//! `Command::PartFactsAsk` arm and the region start's `email_registrations`
//! loop each carry the ask to a body a compiled script called. The four tests
//! above hand the frame's channel a `FramePartFacts` they built and witness
//! `Scene::part_facts`; those two witness the install — deleting `run`'s
//! `set_part_facts_ask` call site or the registration loop reddens them, and a
//! region whose seat never landed records no send at all, because every body
//! asks the seat before it sends.

use super::*;
use ferroan_scripting::{
    EmailSend, PartFactsAsk, RegionNote, ServiceDoor, ServiceDoorSource, ServiceHost, ServiceMail,
};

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

/// The seat witness's second and third script items, each with its own
/// creator: a send carries the facts the body asked for and `item_creator` is
/// the row's, so in the three-name witness each name's send names the session
/// whose body made it.
const PF_ITEM_B: u128 = 0x370_0033;
const PF_ITEM_CREATOR_B: u128 = 0x370_0034;
const PF_ITEM_C: u128 = 0x370_0035;
const PF_ITEM_CREATOR_C: u128 = 0x370_0036;

/// The account the recording door answers the three-argument form's recipient
/// lookup with (`LSLSystemAPI.cs` 21598-21599), which Q370b's production
/// account service will supply.
const SEAT_ACCOUNT: &[u8] = b"owner-account@example.invalid";

/// The longest a send's record is waited for. The bodies run on lane workers
/// and record before they answer, so what is waited for is the workers' round
/// trip through the frame's channel and the recorder — not the sessions'
/// 20-second sleeps, which the answer's `delay_ms` carries and which land
/// after the record.
const SEAT_WAIT: Duration = Duration::from_secs(30);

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

// ── The seat, driven from a region start (Q370, first-pass check 7) ───────
//
// The four tests above hand the frame's own channel a `FramePartFacts` they
// built. Nothing in the tree drove the other half of the seam — the install
// `TerrainFrame::run` performs through `ScriptThread::set_part_facts_ask`, the
// thread's `Command::PartFactsAsk` arm, and the region start's
// `email_registrations(door, part_facts_ask)` loop — so deleting any of them
// left the suite green while a region whose seat never landed answered the
// pin's null `World` on all three calls with only `run`'s `log::error!`. These
// two drive the production path instead and read the send back out of a
// recording door, which is the half of the gap that does not wait for Q370b's
// module: every body asks the seat before it sends, so a recorded send is a
// send the installed seat answered for. The door is a stand-in for the
// region's services Q370b registers; the witness is of the seat and the
// registrations, not of the door.

/// What the recording door heard: every send, in the order the bodies made
/// them.
#[derive(Default)]
struct SeatRecorder {
    sends: Mutex<Vec<EmailSend>>,
}

/// One session's door over the shared recorder. The account answer is what
/// the three-argument form's recipient lookup needs to reach the send
/// (`LSLSystemAPI.cs` 21598-21602); `None` from `email_send` is the pin's
/// missing-module return, which the body answers by returning into its own
/// `finally` — the sleep — exactly as the no-services door does.
struct SeatDoor {
    host: ServiceHost,
    recorder: Arc<SeatRecorder>,
}

impl ServiceDoor for SeatDoor {
    fn host(&self) -> ServiceHost {
        self.host
    }

    fn email_next(&self, _sender: &[u8], _subject: &[u8]) -> Option<ServiceMail> {
        None
    }

    fn account_email(&self, _id: Uuid) -> Option<Vec<u8>> {
        Some(SEAT_ACCOUNT.to_vec())
    }

    fn email_send(&self, request: &EmailSend) -> Option<&'static str> {
        self.recorder
            .sends
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        None
    }
}

/// The source the thread is handed before any start, the shape
/// `crates/ferroan-region`'s `ScriptServiceDoorSource` takes in production and
/// Q370b's row supplies for real.
struct SeatSource {
    recorder: Arc<SeatRecorder>,
}

impl ServiceDoorSource for SeatSource {
    fn door(&self, host: ServiceHost) -> Arc<dyn ServiceDoor> {
        Arc::new(SeatDoor {
            host,
            recorder: Arc::clone(&self.recorder),
        })
    }
}

/// A frame holding the given parts with a recording door installed on the
/// thread `run` built, before any start. The seat itself is left exactly as
/// `run` installed it — that is what these tests witness — and the door is
/// installed through the frame's own test seam for the thread, the one
/// `crates/ferroan-scripting`'s region tests use to hand a thread its
/// services.
fn seat_frame(
    parts: Vec<ObjectPart>,
) -> (TerrainFrame, Arc<SeatRecorder>, Arc<Mutex<Vec<String>>>) {
    let frame = email_frame(parts);
    let recorder = Arc::new(SeatRecorder::default());
    let notes: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let thread = frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("a frame built with object settings has its script thread");
    thread
        .set_service_source(Arc::new(SeatSource {
            recorder: Arc::clone(&recorder),
        }))
        .expect("the recording door reaches the thread before any start");
    (frame, recorder, notes)
}

/// One more script item row on the fixture part, with its own creator, so a
/// send's `item_creator` names the session whose body asked for it.
fn push_seat_item(part: &mut ObjectPart, item: u128, creator: u128) {
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = crate::region_start::INV_TYPE_LSL;
    row.running = true;
    row.creator_id = Uuid::from_u128(creator).to_string();
    part.items.push(row);
}

/// One script's region start through the frame's production path — the
/// `StartRegionScript` handler and the thread's region-start command behind
/// it, the entry `simulator_data_replay` drives. The lane call suspends the
/// handler mid-`state_entry` (`lane.rs` 80), so the start's first drive
/// returns before `state_entry` completes and `ran_state_entry` is not yet
/// set, as the Q460 replay's own comment records; the witness is the send,
/// which the body records before it answers and before the answer's
/// 20-second sleep, and not the start's says. The sink's notes are kept for
/// the wait's failure message, so a start whose registration is missing reads
/// as the lane's own fault and not as silence.
fn start_seat_script(
    frame: &TerrainFrame,
    item: u128,
    source: &str,
    notes: &Arc<Mutex<Vec<String>>>,
) {
    let notes = Arc::clone(notes);
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(item),
                part_id: Uuid::from_u128(PF_ROOT),
                asset_id: Uuid::nil(),
            },
            source.as_bytes(),
            true,
            Box::new(move |note| {
                let rendered = match note {
                    RegionNote::Says(says) => says
                        .iter()
                        .map(|say| String::from_utf8_lossy(&say.message).to_string())
                        .collect::<Vec<_>>()
                        .join("; "),
                    RegionNote::Fault(message) => format!("FAULT: {message}"),
                    RegionNote::Killed { message } => format!("KILLED: {message}"),
                    RegionNote::Ran(_) => "ran".to_owned(),
                };
                let _ = notes
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(rendered);
            }),
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    match outcome {
        RegionScriptOutcome::Started { .. } => {}
        other => panic!("the seat witness's start of item {item:#x} did not start: {other:?}"),
    }
}

/// The recorded sends, up to `count`, waiting the workers' round trip. The
/// failure message carries what the sink was told, so the two ways the seam
/// fails — the seat never landed, or the name never resolved a body — are told
/// apart in the panic and not both read as a silence.
fn wait_for_sends(
    recorder: &SeatRecorder,
    notes: &Arc<Mutex<Vec<String>>>,
    count: usize,
    what: &str,
) -> Vec<EmailSend> {
    let deadline = Instant::now() + SEAT_WAIT;
    loop {
        let sends = recorder
            .sends
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if sends.len() >= count {
            return sends;
        }
        if Instant::now() >= deadline {
            let told = notes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .join("; ");
            panic!(
                "{what}: the bodies recorded {} of {count} sends inside {SEAT_WAIT:?}; \
                 the sink was told: [{told}]",
                sends.len()
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The frame's derivation of the fixture, field for field, with the one field
/// that is the session's own (`item_creator`) passed in: what the installed
/// seat must have carried to the send for the witness to hold. The same values
/// the field tests above hold for `Scene::part_facts`, asserted here on what
/// reached a live send through the seat.
fn assert_seat_facts(facts: &ferroan_scripting::PartFacts, item_creator: Uuid, what: &str) {
    assert!(
        facts.present,
        "{what}: the region holds the part, so `findPrim` answered"
    );
    assert_eq!(facts.name, PF_NAME, "{what}: the part's own name");
    assert_eq!(
        facts.position, "(10, 20, 30)",
        "{what}: the group's position truncated toward zero (`EmailModule.cs` 352's `(int)`)"
    );
    assert_eq!(
        facts.region, "Q370 Region (256000, 128000)",
        "{what}: the region text the frame was given (338-339)"
    );
    assert_eq!(
        facts.local,
        vec![Uuid::from_u128(PF_ROOT)],
        "{what}: `IsLocal`'s set for a region holding one part (316-327)"
    );
    assert_eq!(
        facts.group_owner,
        Uuid::from_u128(PF_OWNER),
        "{what}: `parent.OwnerID` (21587)"
    );
    assert_eq!(
        facts.group_id,
        Uuid::from_u128(PF_GROUP),
        "{what}: `parent.GroupID` (21587)"
    );
    assert_eq!(
        facts.root_creator,
        Uuid::from_u128(PF_CREATOR),
        "{what}: `parent.RootPart.CreatorID` (21593)"
    );
    assert!(
        facts.item_present,
        "{what}: the part holds the script's own item (21592)"
    );
    assert_eq!(
        facts.item_creator, item_creator,
        "{what}: the script item's own creator (21592-21593), the row this \
         session was started on"
    );
}

/// The `llEmail` script: the async lane's name, as `Shim_llEmail` routes it
/// (`SyscallShim.cs` 2331-2343), over the pin's three-string declaration.
const SEAT_LL_EMAIL: &str = r#"default {
    state_entry() {
        llEmail("ll-email@example.invalid", "subj-ll-email", "body-ll-email");
    }
}"#;

/// The three-argument `llTargetedEmail`, target 2 (the object owner): the
/// recipient rule mails the group's owner and the address is the account the
/// door looked up (`LSLSystemAPI.cs` 21587, 21598-21599, 21602).
const SEAT_THREE_ARG: &str = r#"default {
    state_entry() {
        llTargetedEmail(2, "subj-three-arg", "body-three-arg");
    }
}"#;

/// The four-argument `llTargetedEmail`, type 2 (`TARGETED_EXTERNAL`, which is
/// `llEmail`'s own path, 21657): the script's address, charged to the host
/// owner.
const SEAT_FOUR_ARG: &str = r#"default {
    state_entry() {
        llTargetedEmail(
            2,
            "ll-targeted-4@example.invalid",
            "subj-four-arg",
            "body-four-arg"
        );
    }
}"#;

/// The seat `TerrainFrame::run` installs, driven from a region start: a
/// compiled script's `llEmail` call parks in the async lane, its body asks the
/// seat the frame installed — the request landing back on this frame's own
/// channel — and the send the body makes carries this frame's derivation of
/// the fixture, field for field, out of the door the test installed.
///
/// This is the witness `run`'s install site has: delete the
/// `set_part_facts_ask` call and the body boxes with `None`, asks nothing,
/// sends nothing, and the wait below fails on the empty recorder. The hand
/// built `FramePartFacts` the four tests above use cannot see that failure,
/// because it stands in for the install instead of being driven by it.
#[test]
fn the_region_started_send_resolves_its_facts_through_the_installed_seat() {
    let (frame, recorder, notes) = seat_frame(vec![email_part(PF_ROOT, PF_NAME, 1, Some(PF_ITEM))]);
    start_seat_script(&frame, PF_ITEM, SEAT_LL_EMAIL, &notes);
    let sends = wait_for_sends(&recorder, &notes, 1, "the llEmail seat witness");
    assert_eq!(
        sends.len(),
        1,
        "the llEmail witness has one body and one send, got {}",
        sends.len()
    );
    let send = &sends[0];
    assert_eq!(
        send.object_id,
        Uuid::from_u128(PF_ROOT),
        "the send is charged to the prim the script is in (15440)"
    );
    assert_eq!(
        send.owner_id,
        Uuid::from_u128(PF_OWNER),
        "`llEmail` is charged to `m_host.OwnerID` (15440)"
    );
    assert_eq!(
        send.address, b"ll-email@example.invalid",
        "no address rewritten"
    );
    assert_eq!(send.subject, b"subj-ll-email", "the script's own subject");
    assert_eq!(send.body, b"body-ll-email", "the script's own message");
    assert_seat_facts(
        &send.facts,
        Uuid::from_u128(PF_ITEM_CREATOR),
        "the llEmail seat witness",
    );
}

/// The three lane names over the region-start path, the shape
/// `service-email.txt`'s prim is of: one part holding three scripts, each
/// session's bodies boxed at its own start over the one seat the frame
/// installed, and each name's send told apart by the texts it carries and by
/// the item creator the session's body asked for.
///
/// This is the witness the region start's `email_registrations` loop has:
/// delete the loop and no name resolves a body, the three calls fault the
/// sessions with the lane's own "no service body is registered" — which the
/// wait's failure message carries from the sink — and no send is recorded.
#[test]
fn the_three_email_names_resolve_to_bodies_registered_with_the_installed_seat() {
    let mut part = email_part(PF_ROOT, PF_NAME, 1, Some(PF_ITEM));
    push_seat_item(&mut part, PF_ITEM_B, PF_ITEM_CREATOR_B);
    push_seat_item(&mut part, PF_ITEM_C, PF_ITEM_CREATOR_C);
    let (frame, recorder, notes) = seat_frame(vec![part]);
    start_seat_script(&frame, PF_ITEM, SEAT_LL_EMAIL, &notes);
    start_seat_script(&frame, PF_ITEM_B, SEAT_THREE_ARG, &notes);
    start_seat_script(&frame, PF_ITEM_C, SEAT_FOUR_ARG, &notes);
    let sends = wait_for_sends(&recorder, &notes, 3, "the three-name seat witness");
    assert_eq!(
        sends.len(),
        3,
        "three names and three bodies, got {}",
        sends.len()
    );
    let by_subject = |want: &[u8]| {
        sends
            .iter()
            .find(|send| send.subject == want)
            .unwrap_or_else(|| {
                panic!(
                    "no send carries the subject {}: the recorded sends are {:?}",
                    String::from_utf8_lossy(want),
                    sends
                        .iter()
                        .map(|send| String::from_utf8_lossy(&send.subject).to_string())
                        .collect::<Vec<_>>()
                )
            })
    };

    let ll_email = by_subject(b"subj-ll-email");
    assert_eq!(
        ll_email.address, b"ll-email@example.invalid",
        "`llEmail`'s own address, unwritten (15440)"
    );
    assert_eq!(ll_email.body, b"body-ll-email");
    assert_eq!(
        ll_email.owner_id,
        Uuid::from_u128(PF_OWNER),
        "`llEmail` is charged to `m_host.OwnerID` (15440)"
    );
    assert_seat_facts(
        &ll_email.facts,
        Uuid::from_u128(PF_ITEM_CREATOR),
        "`llEmail`'s send",
    );

    let three_arg = by_subject(b"subj-three-arg");
    assert_eq!(
        three_arg.address, SEAT_ACCOUNT,
        "target 2 mails the group's owner and the address is the account the \
         door looked up (21598-21599)"
    );
    assert_eq!(three_arg.body, b"body-three-arg");
    assert_eq!(
        three_arg.owner_id,
        Uuid::from_u128(PF_OWNER),
        "the three-argument send is charged to `parent.OwnerID` (21602)"
    );
    assert_seat_facts(
        &three_arg.facts,
        Uuid::from_u128(PF_ITEM_CREATOR_B),
        "the three-argument send",
    );

    let four_arg = by_subject(b"subj-four-arg");
    assert_eq!(
        four_arg.address, b"ll-targeted-4@example.invalid",
        "type 2 is `llEmail`'s own path and carries the script's address (21657)"
    );
    assert_eq!(four_arg.body, b"body-four-arg");
    assert_eq!(
        four_arg.owner_id,
        Uuid::from_u128(PF_OWNER),
        "the four-argument send is charged to the host owner (21657, 15440)"
    );
    assert_seat_facts(
        &four_arg.facts,
        Uuid::from_u128(PF_ITEM_CREATOR_C),
        "the four-argument send",
    );

    for send in &sends {
        assert_eq!(
            send.object_id,
            Uuid::from_u128(PF_ROOT),
            "every send is charged to the prim the three scripts are in"
        );
    }
}
