// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q720's estate Experience delta against the live estate model
//! (`EstateManagementModule.cs` 1312-1571 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a): the pin's **second** estate delta
//! worker's six branches - the key add and remove (1407, 1440), the allowed add
//! and remove (1460, 1493) and the blocked add and remove (1516, 1549) - the cap
//! on each of the three lists and the one `sentAllowedFull` flag they share
//! (1323), `EstateSettings`'s zero and duplicate skips and its removes' silent
//! miss, the no-reply bit all six gate their reply on, and the absence of the
//! access worker's owner drop.
//!
//! Two ways in, and the split is the one the wire needs. The branch tests below
//! call [`Scene::estate_experience_delta`] on a bare scene, which drops the
//! sends and answers the model and the verdict: they are the six branches, the
//! two skips, the miss, the cap's two sides and the flag's arithmetic, each read
//! off the model the branch left. Everything a viewer can see - the alerts and
//! the `setexperience` reply's blocks - goes through
//! [`TerrainFrame::estate_experience_delta`] and the real frame thread with a
//! viewer attached, because a bare scene has no feed and an alert sent into one
//! is an alert this file would never have noticed dropping. The recorded-row
//! replay at the end runs the thirty-five rows that compare through that door,
//! one frame and four viewers for the lot, so every row's alerts, its reply's
//! three runs, its model and its stored entry are compared against the recording
//! and not against Ferroan's own encoder.
//!
//! The reply's packet *shape* is pinned twice over and not rebuilt here: the
//! `experience-list` rows of `fixtures/estate-delta` run the pin's own
//! `SendEstateExperiences` (`LLClientView.cs` 6567-6619) over the empty estate,
//! one list, the three lists and the three at their caps, and the replay below
//! decodes Ferroan's packet against them block for block. The cap is 8 on all
//! three lists (`Constants.cs` 105-106, the blocked list reusing the allowed
//! figure at `EstateSettings.cs` 526-529), so the reply carries at most 5 + 24
//! blocks and never splits - the pin allocates `5 + numberIDs` and batches
//! nothing (6580-6587), unlike `SendEstateList`'s 63-id `do`/`while` (6507-6564).
//!
//! The cap's readout is a process-global counter and cargo runs one binary's
//! tests in parallel, so the tests that can move it take
//! `crate::parcels::limits_lock()`, as Q620's cap tests do.
//!
//! What the gate answers - who may change the estate at all, and the fan-out
//! facts the region's worker walks with - is `ferroan-region`'s: the same rows
//! replay through `StaffGate`'s own replay in `ferroan-region/src/staff.rs`.

use super::*;
use crate::estate::{
    ESTATE_EXPERIENCE_LIMIT, EXPERIENCE_ALLOWED_FULL_ALERT, EXPERIENCE_BLOCKED_FULL_ALERT,
    EstateExperienceCircuit, EstateExperienceDeltaSend, EstateExperienceListDelta,
    EstateExperienceVerdict,
};
use crate::region_info::EstateInfo;

/// The fixture's roles, the ids `fixtures/estate-delta` names, so a reader
/// carries one set of words between the recording and these tests.
const OWNER: Uuid = Uuid::from_u128(0x2a);
const MANAGER: Uuid = Uuid::from_u128(0x2b);
const STRANGER: Uuid = Uuid::from_u128(0x2c);
const ADDED: Uuid = Uuid::from_u128(0x2d);
const INVOICE: Uuid = Uuid::from_u128(0x77);

/// The experience bits (Q720) - **the same six numbers** as the access worker's
/// allow, group and ban bits, and a different meaning, because the two workers
/// read the one `estateAccessType` against their own branches and
/// `LLClientView.cs` 11147 and 11156 are two method names over two handlers.
const KEY_ADD: i32 = 4;
const KEY_REMOVE: i32 = 8;
const ALLOWED_ADD: i32 = 16;
const ALLOWED_REMOVE: i32 = 32;
const BLOCKED_ADD: i32 = 64;
const BLOCKED_REMOVE: i32 = 128;
/// The pin's `doOtherEstates` mask, `(estateAccessType & 3) != 0` at 919: either
/// bit alone turns the owner's other estates into a walk.
const DO_OTHER_ESTATES_MASK: i32 = 1 | 2;
/// The bit the experience rows record beside a list bit - `bits=5`, `bits=9` and
/// `bits=17` in `fixtures/estate-delta` - which is bit one alone, the form Q719's
/// `bit-one-alone` row names and its `bit-two-alone` row names the other.
const DO_OTHER_ESTATES: i32 = 1;
const NO_REPLY: i32 = 1024;

/// The session a delta is posted on through [`Door::post`] and
/// [`Door::run`], and the one [`SpyDoor::new`] seats as the agent's current
/// circuit, so the two agree and the dequeue gate at 1359–1360 passes for every
/// test that does not mean it to (Q720).
const SESSION: Uuid = Uuid::from_u128(0x31);
/// The session a replacement login seats. The pin's request carries the client
/// object it arrived on (`EstateManagementModule.cs` 1271–1277 at Pin10
/// `7dbaf74dd6`), so a request posted on [`SESSION`] after the agent's session
/// became this one is the request 1359–1360 discards.
const REPLACEMENT_SESSION: Uuid = Uuid::from_u128(0x32);

/// The circuit generation a delta is posted on beside [`SESSION`], and the one
/// [`SpyDoor::new`] seats with it. The pin needs no figure of its own here: its
/// request carries the **client object** (1271–1277), and two logins on
/// one session id are two objects there. Ferroan's session row keeps a
/// generation beside the session id and mints a fresh one per admission
/// (`crates/ferroan-region/src/simulation.rs`, `accept`), so the generation is
/// the object's name on this side and both halves ride the request together.
const GENERATION: Uuid = Uuid::from_u128(0x33);
/// The generation a replacement admission mints. A replayed admission keeps the
/// session id and moves this, which is the case the pin cannot reach and
/// [`REPLAY_CIRCUIT`] names.
const REPLACEMENT_GENERATION: Uuid = Uuid::from_u128(0x34);

/// The circuit [`Door::post`] and [`Door::run`] post on, and the one
/// [`SpyDoor::new`] seats, so the two agree and the dequeue gate at 1359–1360
/// passes for every test that does not mean it to (Q720).
const CIRCUIT: EstateExperienceCircuit = EstateExperienceCircuit {
    session: SESSION,
    generation: GENERATION,
};
/// The circuit a session replaced by a login seats: both halves moved, the shape
/// a logout and a login inside the queue's wait leaves.
const REPLACEMENT_CIRCUIT: EstateExperienceCircuit = EstateExperienceCircuit {
    session: REPLACEMENT_SESSION,
    generation: REPLACEMENT_GENERATION,
};
/// The circuit a **replayed admission that kept the session id** seats: the
/// session half is [`SESSION`] and only the generation moved. This is the shape
/// the pin's queue cannot inherit an edit from, because its key is the client
/// object and a replayed admission is a new object there, while a door that read
/// the session alone answers yes for it - so the two tests below name it at the
/// dequeue gate and at the flush.
const REPLAY_CIRCUIT: EstateExperienceCircuit = EstateExperienceCircuit {
    session: SESSION,
    generation: REPLACEMENT_GENERATION,
};

/// The recheck's refusal (`EstateManagementModule.cs` 1380), the access worker's
/// own sentence at 931 down to its comment's typo. The region's gate builds it
/// into `EstateExperienceDeltaSend::alert` and the frame never raises it; the
/// door test below hands it over so the frame's own two sentences can be told
/// apart from a third.
const RECHECK_ALERT: &str = "Method EstateAccess Failed, you don't have permissions";

/// The three add branches' sentences as the pin writes them (1414, 1467, 1523),
/// written out here and not taken from the constants under test, so a changed
/// noun reddens the test and not only the constant.
const ALLOWED_FULL_SENTENCE: &str = "Estate Allowed Experiences list is full";
const BLOCKED_FULL_SENTENCE: &str = "Estate Blocked Experiences list is full";

/// The delta rows' seed word: the oracle's `SeededExperience(index)` parses
/// `00000000-0000-0000-0000-<0700 + index>`, the same run `AccessListText`
/// collapses to `base=000000000700,count=<n>`. All three of the delta rows' seed
/// words come from this one base, so a case that seeds two lists with the same
/// word seeds them with the same ids - which is what
/// `the_id_on_both_lists_answers_in_both_runs` reads.
const DELTA_SEED: u128 = 0x700;

/// One seeded Experience id, the delta rows' run.
fn seeded_experience(index: usize) -> Uuid {
    Uuid::from_u128(DELTA_SEED + index as u128)
}

/// One uniform Experience run from `seed`, `count` ids long - the form
/// `AccessListText` names above four entries and the form the recorded rows
/// carry above that.
fn experience_run(seed: u128, count: usize) -> Vec<Uuid> {
    (0..count)
        .map(|index| Uuid::from_u128(seed + index as u128))
        .collect()
}

/// `ESTATE_EXPERIENCE_LIMIT` ids from the delta seed: the cap's own count, the
/// shape the full-list rows need and the uniform run the fixture's `base=` form
/// names.
fn full_experiences() -> Vec<Uuid> {
    experience_run(DELTA_SEED, ESTATE_EXPERIENCE_LIMIT)
}

/// The estate the oracle's scene runs: `EstateID` 0, which is what every
/// recorded `estate=` field on these rows carries, the owner and one manager the
/// gate's rows name, and nothing else.
fn experience_estate() -> EstateInfo {
    EstateInfo {
        estate_id: 0,
        owner: OWNER,
        managers: vec![MANAGER],
        ..Default::default()
    }
}

/// The bare scene the branch tests run against: the live estate model installed
/// the way the region's startup installs it, and nothing else. The three branches
/// read no wall clock and no permission, so - unlike the ban branch - they need
/// no seam, and unlike the access branch's they write no parcel mirror.
fn experience_scene() -> Scene {
    let mut scene = object_scene(
        Vec::new(),
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.region_info = crate::region_info::RegionInfoModel {
        estate: experience_estate(),
        ..Default::default()
    };
    scene
}

/// One Experience list branch the gate would have routed: the two arm flags and
/// the target. The reply flag rides the payload, unlike the group branch's - all
/// six of these arms gate their write on `needReply` (1435, 1456, 1488, 1509,
/// 1544, 1565).
fn delta(add: bool, remove: bool, target: Uuid) -> EstateExperienceListDelta {
    EstateExperienceListDelta {
        invoice: INVOICE,
        target,
        add,
        remove,
        need_reply: true,
    }
}

/// One delta carrying the three lists' branch instructions and nothing else.
fn send(
    key: Option<EstateExperienceListDelta>,
    allowed: Option<EstateExperienceListDelta>,
    blocked: Option<EstateExperienceListDelta>,
) -> EstateExperienceDeltaSend {
    EstateExperienceDeltaSend {
        alert: None,
        key,
        allowed,
        blocked,
        fan_out: None,
    }
}

/// The key list only, the shape most of these tests need.
fn key_send(add: bool, remove: bool, target: Uuid) -> EstateExperienceDeltaSend {
    send(Some(delta(add, remove, target)), None, None)
}

/// The six branch flags the verdict carries, as one word, for the asserts that
/// read "any branch ran" - which is also the pin's `changed` entry (1433, 1454,
/// 1486, 1507, 1542, 1563) and so the frame's store admission and the flush's
/// stored row.
fn any_branch_ran(verdict: &EstateExperienceVerdict) -> bool {
    verdict.key_add
        || verdict.key_remove
        || verdict.allowed_add
        || verdict.allowed_remove
        || verdict.blocked_add
        || verdict.blocked_remove
}

/// One `setexperience` reply read the way Q618's `list_parts` reads a
/// `setaccess`: the estate id and the literal `"0"` the pin's layout comment
/// calls `send_to_agent_only` (6577, 6591), the three counts in the wire's
/// order - blocked, key, allowed (6592-6594) - and the three id runs in the same
/// order (6596-6614), each id the raw 16 bytes `UUID.GetBytes()` writes.
struct ExperienceReply {
    estate: u32,
    send_to_agent_only: String,
    blocked: Vec<Vec<u8>>,
    key: Vec<Vec<u8>>,
    allowed: Vec<Vec<u8>>,
}

fn experience_reply(packet: &ferroan_protocol::msgs::EstateOwnerMessage) -> ExperienceReply {
    assert_eq!(packet.method_data.method, b"setexperience\0", "6574");
    // The count blocks are NUL-terminated decimal text (`Utils.StringToBytes`'s
    // one-argument form); the id blocks are the raw bytes and are not decoded
    // here, because the recording carries ids and not bytes and the two are
    // compared as the ids they parse to.
    let text = |index: usize| -> String {
        let bytes = &packet.param_list[index].parameter;
        let end = bytes
            .iter()
            .rposition(|byte| *byte != 0)
            .map_or(0, |pos| pos + 1);
        String::from_utf8(bytes[..end].to_vec()).unwrap()
    };
    let counts = [text(2), text(3), text(4)];
    let counts: Vec<usize> = counts
        .iter()
        .map(|text| text.parse().expect("the count blocks are decimal"))
        .collect();
    let ids = |from: usize, count: usize| -> Vec<Vec<u8>> {
        packet.param_list[from..from + count]
            .iter()
            .map(|block| block.parameter.clone())
            .collect()
    };
    assert_eq!(
        packet.param_list.len(),
        5 + counts.iter().sum::<usize>(),
        "the pin allocates `5 + numberIDs` blocks and writes every one (6582-6587)"
    );
    ExperienceReply {
        estate: text(0).parse().expect("block 0 is the estate id"),
        send_to_agent_only: text(1),
        blocked: ids(5, counts[0]),
        key: ids(5 + counts[0], counts[1]),
        allowed: ids(5 + counts[0] + counts[1], counts[2]),
    }
}

/// One id run as bytes, for the reply's three runs.
fn run_bytes(ids: &[Uuid]) -> Vec<Vec<u8>> {
    ids.iter().map(|id| id.as_bytes().to_vec()).collect()
}

/// A frame with one viewer attached per actor the replayed rows reach it as, and
/// the estate model installed beside them. `attach` posts, so the frame is
/// running by the time it returns and the first drain takes the attach's own
/// packets out of the way.
struct Door {
    frame: TerrainFrame,
    feeds: Vec<(Uuid, std::sync::Arc<ViewerFeed>)>,
}

impl Door {
    fn new(actors: &[Uuid]) -> Door {
        let frame = TerrainFrame::start_region(
            None,
            Some(crate::parcels::test_parcel_cover(Uuid::from_u128(1), 0)),
        )
        .unwrap();
        let mut feeds = Vec::new();
        for actor in actors {
            let (_, feed, _) = attach(&frame, *actor);
            feeds.push((*actor, feed));
        }
        Door { frame, feeds }
    }

    /// The feed of one actor, panicking on a stranger: a send to an agent this
    /// door seated nowhere is a send the pin's viewer would not have seen either,
    /// and the test that made it should say so.
    fn feed(&self, actor: Uuid) -> &std::sync::Arc<ViewerFeed> {
        &self
            .feeds
            .iter()
            .find(|(seated, _)| seated == &actor)
            .unwrap_or_else(|| panic!("the door seated no viewer for {actor}"))
            .1
    }

    /// Drain one actor's feed.
    fn drain(&self, actor: Uuid) -> Vec<AvatarPacket> {
        self.feed(actor).take_avatar_packets(usize::MAX)
    }

    /// One delta through the request door, with the estate model installed
    /// freshly for it: the answer, the packets on the actor's feed after the
    /// flush, and the live model. The feed is drained on both sides of the delta
    /// (the attach's own leftovers before it, so what comes back is the delta's
    /// and not the seat's), and the alerts are on the feed by the time the arm
    /// answers while the reply is not, because the pin's worker sends the alerts
    /// inline (1380, 1414, 1467, 1523) and holds the reply for its idle flush
    /// (1319, 1344-1345). [`Self::flushed`] runs that flush.
    fn run(
        &self,
        actor: Uuid,
        estate: EstateInfo,
        send: &EstateExperienceDeltaSend,
    ) -> (EstateExperienceVerdict, Vec<AvatarPacket>, EstateInfo) {
        self.run_on(actor, CIRCUIT, estate, send)
    }

    /// [`Self::run`] on a circuit of its own (Q720): the dequeue gate's question
    /// is asked with the circuit the packet arrived on, so a test that seats a
    /// different one in the door and posts on this one reads the answer to that
    /// question and not to the default.
    fn run_on(
        &self,
        actor: Uuid,
        circuit: EstateExperienceCircuit,
        estate: EstateInfo,
        send: &EstateExperienceDeltaSend,
    ) -> (EstateExperienceVerdict, Vec<AvatarPacket>, EstateInfo) {
        self.install(estate);
        let _ = self.drain(actor);
        let verdict = self.post_on(actor, circuit, send);
        let queued = self.flushed(actor);
        (verdict, queued, self.model())
    }

    /// The estate writer's inbox, taken once: the flush's admission is the row
    /// the region's writer would store (1338–1339), and reading it is how the
    /// store leg is witnessed without a writer of its own.
    fn inbox(&self) -> Option<crate::estate_write::EstateWriteInbox> {
        self.frame.estate_write_inbox()
    }

    /// Replace the estate model, for the single-delta cases that want a model of
    /// their own and not the one the last delta left.
    fn install(&self, estate: EstateInfo) {
        self.frame
            .set_region_info_model(crate::region_info::RegionInfoModel {
                estate,
                ..Default::default()
            })
            .unwrap()
            .blocking_wait()
            .unwrap();
    }

    /// Post one delta and wait for the arm's answer. The model is **not**
    /// replaced, so two of these in a row are one burst and not two runs - which
    /// is what the idle flush is for.
    fn post(&self, actor: Uuid, send: &EstateExperienceDeltaSend) -> EstateExperienceVerdict {
        self.post_on(actor, CIRCUIT, send)
    }

    /// [`Self::post`] on a circuit of its own (Q720). The branch resolves a send
    /// by agent and estate, so the circuit matters at the dequeue gate
    /// (1359–1360), in the reply's coalescing key - the pin's
    /// `Dictionary<IClientAPI, UUID>` at 1319 - and at the flush's delivery
    /// (1344–1345), and nowhere else.
    fn post_on(
        &self,
        actor: Uuid,
        circuit: EstateExperienceCircuit,
        send: &EstateExperienceDeltaSend,
    ) -> EstateExperienceVerdict {
        self.frame
            .estate_experience_delta(actor, circuit, send.clone())
            .unwrap()
            .blocking_wait()
            .unwrap()
    }

    /// Run the frame's idle flush and take the actor's feed: the alerts were
    /// already there when the arm answered, and the flush's reply and the store
    /// admission join them here. [`TerrainFrame::experience_flush`] posts onto
    /// the same channel as the delta, so the flush lands after every request
    /// posted before it and the frame has run it by the time this answers.
    fn flushed(&self, actor: Uuid) -> Vec<AvatarPacket> {
        self.flush();
        self.drain(actor)
    }

    /// Run the frame's idle flush without reading a feed, for the rows and the
    /// cases that read the estate writer's inbox instead.
    fn flush(&self) {
        self.frame
            .experience_flush()
            .unwrap()
            .blocking_wait()
            .unwrap();
    }

    /// The live model, as the flush reads it when it builds its reply.
    fn model(&self) -> EstateInfo {
        self.frame
            .region_info_state()
            .unwrap()
            .blocking_wait()
            .unwrap()
            .0
            .estate
    }
}

/// What one actor's feed carried, in the order the arm sent it: the alerts and
/// then the reply, the pin's worker's own order (1380, 1414, 1467, 1523 and then
/// the flush at 1344-1345).
fn feed_parts(queued: &[AvatarPacket]) -> (Vec<String>, Vec<ExperienceReply>) {
    let mut alerts = Vec::new();
    let mut replies = Vec::new();
    for packet in queued {
        match packet {
            AvatarPacket::Alert(text) => alerts.push(text.clone()),
            AvatarPacket::EstateExperienceList(packet) => {
                replies.push(experience_reply(packet));
            }
            other => panic!("the door sent something else: {other:?}"),
        }
    }
    (alerts, replies)
}

/// The key add (1407-1438): the id on the trusted list, no alert, the flush's
/// one reply carrying all three lists with the key count at 1 and the other two
/// at 0, and nothing else on the scene.
#[test]
fn the_key_add_commits_the_id_and_answers_all_three_lists() {
    let mut scene = experience_scene();
    let verdict = scene.estate_experience_delta(OWNER, CIRCUIT, &key_send(true, false, ADDED));
    assert_eq!(
        scene.region_info.estate.key_experiences,
        vec![ADDED],
        "`AddKeyExperience` (502-509) at 1432"
    );
    assert!(
        scene.region_info.estate.allowed_experiences.is_empty()
            && scene.region_info.estate.blocked_experiences.is_empty()
    );
    assert!(verdict.key_add, "1419: the fan-out loop would run");
    assert!(
        !verdict.key_remove
            && !verdict.allowed_add
            && !verdict.allowed_remove
            && !verdict.blocked_add
            && !verdict.blocked_remove
    );
    assert_eq!(verdict.estate_id, 0, "1372");
    assert_eq!(verdict.owner, OWNER, "1387");
    assert!(verdict.fan_out.is_none(), "no bit 1 or 2 (1369)");
}

/// The key remove (1440-1458): `RemoveKeyExperience` (511-515) takes the one
/// occurrence, then the same two lines the add's `else` holds - `changed`
/// (1454) and the queued reply (1456).
#[test]
fn the_key_remove_takes_the_id_and_answers() {
    let mut scene = experience_scene();
    scene.region_info.estate.key_experiences = vec![STRANGER, ADDED];
    let verdict = scene.estate_experience_delta(OWNER, CIRCUIT, &key_send(false, true, STRANGER));
    assert_eq!(
        scene.region_info.estate.key_experiences,
        vec![ADDED],
        "`List.Remove` takes the first occurrence"
    );
    assert!(verdict.key_remove && !verdict.key_add);
}

/// The allowed pair (1460-1491, 1493-1511) and the blocked pair (1516-1547,
/// 1549-1567), each on its own list: the blocked branch's cap re-tests the
/// **allowed** figure (1518, `EstateSettings.cs` 526-529), which is why its
/// alert is the one of the three that names its own list.
#[test]
fn the_allowed_and_blocked_pairs_commit_on_their_own_lists() {
    let mut scene = experience_scene();
    scene.estate_experience_delta(
        OWNER,
        CIRCUIT,
        &send(None, Some(delta(true, false, ADDED)), None),
    );
    assert_eq!(
        scene.region_info.estate.allowed_experiences,
        vec![ADDED],
        "`AddAllowedExperience` (482-489) at 1485"
    );
    assert!(scene.region_info.estate.key_experiences.is_empty());
    assert!(scene.region_info.estate.blocked_experiences.is_empty());

    let mut scene = experience_scene();
    scene.estate_experience_delta(
        OWNER,
        CIRCUIT,
        &send(None, None, Some(delta(true, false, STRANGER))),
    );
    assert_eq!(
        scene.region_info.estate.blocked_experiences,
        vec![STRANGER],
        "`AddBlockedExperience` (522-530) at 1541"
    );
    assert!(scene.region_info.estate.key_experiences.is_empty());
    assert!(scene.region_info.estate.allowed_experiences.is_empty());
}

/// The add's duplicate skip (`AddKeyExperience`'s `!Contains` test, 504-505):
/// nothing added and no alert, and still a `changed` entry and still a queued
/// reply, because 1433 and 1435 sit outside the method. This path carries no
/// "already on the list" sentence, which is the ban branch's and not this one's.
#[test]
fn the_duplicate_add_commits_nothing_but_still_answers() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = experience_scene();
    scene.region_info.estate.key_experiences = vec![STRANGER];
    let hits = || crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_EXPERIENCES, "refuse");
    let before = hits();
    let verdict = scene.estate_experience_delta(OWNER, CIRCUIT, &key_send(true, false, STRANGER));
    assert_eq!(
        scene.region_info.estate.key_experiences,
        vec![STRANGER],
        "one, not two"
    );
    assert!(verdict.key_add, "1419 sits outside the method's tests");
    assert_eq!(hits(), before, "a duplicate is not a cap hit");
}

/// The add's zero-id skip (`AddKeyExperience`'s first test, 504-505): the entry
/// returns before the cap and the duplicate are read, silently, and the reply
/// still queues. The list the entry left is the one the reply carries - unlike
/// the ban list, the three Experience lists are unfiltered on the wire
/// (6596-6614), so a nil can only reach one from a store row, and both sides
/// send it.
#[test]
fn the_zero_id_add_is_skipped_and_still_answers() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = experience_scene();
    scene.region_info.estate.key_experiences = vec![ADDED];
    let hits = || crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_EXPERIENCES, "refuse");
    let before = hits();
    let verdict =
        scene.estate_experience_delta(OWNER, CIRCUIT, &key_send(true, false, Uuid::nil()));
    assert_eq!(
        scene.region_info.estate.key_experiences,
        vec![ADDED],
        "the nil id is not stored"
    );
    assert!(verdict.key_add);
    assert_eq!(hits(), before, "a nil target is not a cap hit");
}

/// The remove's miss (1440-1458 on a list without the target):
/// `RemoveKeyExperience` answers false and nothing reads it, so the branch runs
/// to 1454 and 1456 either way - a reply carrying the list unchanged. The
/// fixture's `owner-removes-absent` and `owner-removes-nil` rows record it.
#[test]
fn the_remove_miss_is_silent_and_still_answers() {
    let mut scene = experience_scene();
    scene.region_info.estate.key_experiences = vec![ADDED];
    let verdict = scene.estate_experience_delta(OWNER, CIRCUIT, &key_send(false, true, STRANGER));
    assert_eq!(scene.region_info.estate.key_experiences, vec![ADDED]);
    assert!(verdict.key_remove, "1456 runs whatever the remove found");
}

/// The cap's refusal on each of the three lists: the count test at 1409, 1462
/// and 1518 reads its own list against the one figure of 8, and the refusal
/// takes the whole of the branch's work with it - the `else` at 1419-1437,
/// 1472-1490 and 1528-1546 holds the fan-out loop, the add, `changed` and the
/// queued reply. The sentences are the door test's; this is the model, the
/// verdict and the readout.
#[test]
fn the_cap_refuses_each_of_the_three_lists_and_commits_nothing() {
    let _limits = crate::parcels::limits_lock();
    let hits = || crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_EXPERIENCES, "refuse");
    for list in ["key", "allowed", "blocked"] {
        let mut scene = experience_scene();
        let mut estate = experience_estate();
        match list {
            "key" => estate.key_experiences = full_experiences(),
            "allowed" => estate.allowed_experiences = full_experiences(),
            _ => estate.blocked_experiences = full_experiences(),
        }
        scene.region_info.estate = estate;
        let before = hits();
        let payload = match list {
            "key" => key_send(true, false, ADDED),
            "allowed" => send(None, Some(delta(true, false, ADDED)), None),
            _ => send(None, None, Some(delta(true, false, ADDED))),
        };
        let verdict = scene.estate_experience_delta(OWNER, CIRCUIT, &payload);
        assert_eq!(
            scene.region_info.estate.key_experiences.len()
                + scene.region_info.estate.allowed_experiences.len()
                + scene.region_info.estate.blocked_experiences.len(),
            ESTATE_EXPERIENCE_LIMIT,
            "the refusal commits nothing on the {list} list"
        );
        assert!(!any_branch_ran(&verdict), "no loop ran on the {list} list");
        assert_eq!(
            hits(),
            before + 1,
            "the refusal reports estate.max-experiences once on the {list} list"
        );
    }
}

/// **The key branch's noun** (TB459), read off a viewer's feed: the trusted list
/// full and the allowed list empty still alerts `Estate Allowed Experiences list
/// is full`, because 1414 says so and 1467 says the same for the list it does
/// touch. The two branches are indistinguishable on the wire, which is the bug;
/// Ferroan reproduces the string and corrects neither noun. The blocked branch
/// is the one of the three that names its own list (1523).
#[test]
fn the_key_branch_alerts_the_allowed_lists_sentence_when_the_trusted_list_is_full() {
    let _limits = crate::parcels::limits_lock();
    let door = Door::new(&[OWNER]);
    let mut estate = experience_estate();
    estate.key_experiences = full_experiences();
    assert!(
        estate.allowed_experiences.is_empty(),
        "the list the sentence names has room"
    );
    let (_, queued, _) = door.run(OWNER, estate, &key_send(true, false, ADDED));
    let (alerts, replies) = feed_parts(&queued);
    assert_eq!(
        alerts,
        vec![ALLOWED_FULL_SENTENCE.to_owned()],
        "1414, byte for byte, and not 1523's"
    );
    assert!(replies.is_empty(), "the refusal queues no reply");
    assert_eq!(
        EXPERIENCE_ALLOWED_FULL_ALERT, ALLOWED_FULL_SENTENCE,
        "the constant carries 1414's text"
    );

    // The same sentence from the allowed branch (1467), where the noun is the
    // list's own.
    let mut estate = experience_estate();
    estate.allowed_experiences = full_experiences();
    let (_, queued, _) = door.run(
        OWNER,
        estate,
        &send(None, Some(delta(true, false, ADDED)), None),
    );
    let (alerts, replies) = feed_parts(&queued);
    assert_eq!(alerts, vec![ALLOWED_FULL_SENTENCE.to_owned()], "1467");
    assert!(replies.is_empty());
    assert_eq!(
        EXPERIENCE_ALLOWED_FULL_ALERT, ALLOWED_FULL_SENTENCE,
        "the constant carries 1467's text"
    );

    // And the blocked branch's own (1523), the one sentence of the three that
    // names the list it refuses to grow.
    let mut estate = experience_estate();
    estate.blocked_experiences = full_experiences();
    let (_, queued, _) = door.run(
        OWNER,
        estate,
        &send(None, None, Some(delta(true, false, ADDED))),
    );
    let (alerts, replies) = feed_parts(&queued);
    assert_eq!(alerts, vec![BLOCKED_FULL_SENTENCE.to_owned()], "1523");
    assert!(replies.is_empty());
    assert_eq!(
        EXPERIENCE_BLOCKED_FULL_ALERT, BLOCKED_FULL_SENTENCE,
        "the constant carries 1523's text"
    );
}

/// **The shared flag.** `sentAllowedFull` (1323) is one `bool` across all three
/// add branches - tested at 1411, set at 1412, tested again at 1464 and 1520 -
/// and never reset inside the worker's loop, so a delta carrying a key bit and
/// an allowed bit with both lists full alerts **once**. It compounds TB459 in
/// the direction that matters: with the key and the blocked lists both full, the
/// key branch runs first (1407 before 1516), sets the flag and sends the allowed
/// list's sentence, and the blocked branch - the one whose list is full and the
/// one that would have named it - stays silent. The fixture's
/// `owner-key-and-allowed-full` and `owner-key-and-blocked-full` rows record the
/// two, and the replay below compares both against the door.
#[test]
fn one_delta_finding_two_full_lists_alerts_once() {
    let _limits = crate::parcels::limits_lock();
    let door = Door::new(&[OWNER]);
    let mut estate = experience_estate();
    estate.key_experiences = full_experiences();
    estate.allowed_experiences = full_experiences();
    let hits = || crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_EXPERIENCES, "refuse");
    let before = hits();
    let (verdict, queued, _) = door.run(
        OWNER,
        estate.clone(),
        &send(
            Some(delta(true, false, ADDED)),
            Some(delta(true, false, ADDED)),
            None,
        ),
    );
    assert_eq!(hits(), before + 2, "the readout counts both refusals");
    assert!(!any_branch_ran(&verdict), "both adds were refused");
    let (alerts, replies) = feed_parts(&queued);
    assert_eq!(
        alerts,
        vec![ALLOWED_FULL_SENTENCE.to_owned()],
        "one alert, the first branch's"
    );
    assert!(replies.is_empty());
    assert_eq!(estate.key_experiences.len(), ESTATE_EXPERIENCE_LIMIT);
    assert_eq!(estate.allowed_experiences.len(), ESTATE_EXPERIENCE_LIMIT);

    // The same delta with the blocked list full instead of the allowed one: the
    // key branch still speaks first and the blocked branch's own sentence never
    // rides. This is the row the recording holds as
    // `owner-key-and-blocked-full`.
    let mut estate = experience_estate();
    estate.key_experiences = full_experiences();
    estate.blocked_experiences = full_experiences();
    let (_, queued, _) = door.run(
        OWNER,
        estate,
        &send(
            Some(delta(true, false, ADDED)),
            None,
            Some(delta(true, false, ADDED)),
        ),
    );
    let (alerts, replies) = feed_parts(&queued);
    assert_eq!(
        alerts,
        vec![ALLOWED_FULL_SENTENCE.to_owned()],
        "1414 before 1523, and the flag silences the second"
    );
    assert!(replies.is_empty());
}

/// The boundary and the cap's other side: 7 ids leave one slot, so the add
/// commits the eighth and raises nothing; a remove at 8 has no cap at all and
/// takes one. The fixture's `owner-key-at-boundary`, `owner-blocked-at-boundary`
/// and `owner-key-removes-at-cap` rows record the three.
#[test]
fn the_boundary_add_commits_the_eighth_and_the_remove_has_no_cap() {
    let _limits = crate::parcels::limits_lock();
    let hits = || crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_EXPERIENCES, "refuse");
    let before = hits();

    let mut scene = experience_scene();
    scene.region_info.estate.key_experiences =
        experience_run(DELTA_SEED, ESTATE_EXPERIENCE_LIMIT - 1);
    let verdict =
        scene.estate_experience_delta(OWNER, CIRCUIT, &key_send(true, false, seeded_experience(7)));
    assert!(verdict.key_add);
    assert_eq!(
        scene.region_info.estate.key_experiences,
        experience_run(DELTA_SEED, ESTATE_EXPERIENCE_LIMIT),
        "the 8th entry, and the run stays uniform the fixture's `base=` form names"
    );

    let mut scene = experience_scene();
    scene.region_info.estate.blocked_experiences = full_experiences();
    let verdict = scene.estate_experience_delta(
        OWNER,
        CIRCUIT,
        &send(None, None, Some(delta(false, true, seeded_experience(0)))),
    );
    assert!(verdict.blocked_remove, "1551 reads no cap");
    assert_eq!(
        scene.region_info.estate.blocked_experiences.len(),
        ESTATE_EXPERIENCE_LIMIT - 1
    );
    assert_eq!(hits(), before, "neither row is a cap hit");
}

/// The no-reply bit (1368, inverted): all six branches gate their reply on it,
/// so a delta carrying bit 1024 changes the lists and the pin's `changed`
/// dictionary while the flush queues nothing. Unlike the group branches, whose
/// write is unconditional (1043, 1063) - Q620's closing case - there is nothing
/// for 1024 to silence here, and the two flags part company: the branch ran and
/// no packet is owed.
#[test]
fn the_no_reply_bit_changes_the_lists_and_owes_no_reply() {
    let mut scene = experience_scene();
    let payload = EstateExperienceListDelta {
        need_reply: false,
        ..delta(true, false, ADDED)
    };
    let verdict = scene.estate_experience_delta(OWNER, CIRCUIT, &send(Some(payload), None, None));
    assert_eq!(
        scene.region_info.estate.key_experiences,
        vec![ADDED],
        "the list moved whatever the bit"
    );
    assert!(verdict.key_add);

    // And through the door, where the reply's absence is the claim.
    let door = Door::new(&[OWNER]);
    let (verdict, queued, estate) = door.run(
        OWNER,
        experience_estate(),
        &send(
            Some(EstateExperienceListDelta {
                need_reply: false,
                ..delta(true, false, ADDED)
            }),
            None,
            None,
        ),
    );
    assert!(verdict.key_add);
    assert_eq!(estate.key_experiences, vec![ADDED]);
    assert!(queued.is_empty(), "1435 sits behind `needReply`");
}

/// The bit's arithmetic, so the words cannot drift from the recording: 1028 is
/// `1024 | 4`, the key add with the reply bit clear, and 1032 is `1024 | 8`,
/// its remove. Q620's fixture caught a case table carrying 1032 under a name
/// that claimed the remove of bit 32; the two asserts are the guard.
#[test]
fn the_recorded_no_reply_bits_are_the_experience_pairs() {
    assert_eq!(
        NO_REPLY | KEY_ADD,
        1028,
        "the key add with the reply bit clear"
    );
    assert_eq!(
        NO_REPLY | KEY_REMOVE,
        1032,
        "the key remove with the reply bit clear"
    );
    assert_eq!(KEY_ADD | DO_OTHER_ESTATES, 5, "the key add with bit 1");
    assert_eq!(
        ALLOWED_ADD | DO_OTHER_ESTATES,
        17,
        "the allowed add with bit 1"
    );
    assert_eq!(DO_OTHER_ESTATES_MASK, 3, "919's `& 3`, either bit alone");
    assert_eq!(KEY_ADD | KEY_REMOVE, 12, "both key bits in one delta");
    assert_eq!(KEY_ADD | ALLOWED_ADD, 20, "a key bit and an allowed bit");
    assert_eq!(
        KEY_ADD | BLOCKED_ADD,
        68,
        "the two bits the shared flag's order turns on"
    );
}

/// **No owner drop.** The access worker's handler returns at 816-817 when the
/// delta names the estate owner; `handleEstateExperienceDeltaRequest`
/// (1281-1299) has no counterpart of it, so the owner is a manager of its own
/// estate like any other and a delta naming it commits. The fixture's
/// `owner-targets-owner` row records the owner's own id on the trusted list.
#[test]
fn the_owner_targeting_the_owner_commits() {
    let mut scene = experience_scene();
    let verdict = scene.estate_experience_delta(OWNER, CIRCUIT, &key_send(true, false, OWNER));
    assert_eq!(
        scene.region_info.estate.key_experiences,
        vec![OWNER],
        "816-817 has no counterpart here"
    );
    assert!(verdict.key_add);
}

/// One id on two lists: nothing cross-references the allowed and the blocked
/// lists - the pin's three add methods test their own list and no other - so an
/// experience on both appears in both runs and in both counts, and the viewer
/// replaces all three from the one packet (6578-6579). The fixture's
/// `owner-adds-on-both-lists` row records it.
#[test]
fn the_id_on_both_lists_answers_in_both_runs() {
    let mut scene = experience_scene();
    scene.region_info.estate.blocked_experiences = vec![STRANGER];
    scene.estate_experience_delta(
        OWNER,
        CIRCUIT,
        &send(None, Some(delta(true, false, STRANGER)), None),
    );
    assert_eq!(scene.region_info.estate.blocked_experiences, vec![STRANGER]);
    assert_eq!(scene.region_info.estate.allowed_experiences, vec![STRANGER]);
}

/// Two bits in one delta, the pin's branch order (1407 then 1460): the key list
/// and the allowed list both take the target, and the flush answers **once**
/// with both lists as they now stand, because its dictionary holds one client
/// and one invoice (1319, 1435). The fixture's `owner-key-and-allowed-bits` row
/// records one `SendEstateExperienceLists` entry.
#[test]
fn a_key_bit_and_an_allowed_bit_answer_once_with_both_lists() {
    let mut scene = experience_scene();
    scene.estate_experience_delta(
        OWNER,
        CIRCUIT,
        &send(
            Some(delta(true, false, ADDED)),
            Some(delta(true, false, ADDED)),
            None,
        ),
    );
    assert_eq!(scene.region_info.estate.key_experiences, vec![ADDED]);
    assert_eq!(scene.region_info.estate.allowed_experiences, vec![ADDED]);

    // Through the door: one packet, both runs in it.
    let door = Door::new(&[OWNER]);
    let (_, queued, _) = door.run(
        OWNER,
        experience_estate(),
        &send(
            Some(delta(true, false, ADDED)),
            Some(delta(true, false, ADDED)),
            None,
        ),
    );
    let (alerts, replies) = feed_parts(&queued);
    assert!(alerts.is_empty());
    assert_eq!(replies.len(), 1, "one packet, never two");
    assert_eq!(replies[0].key, run_bytes(&[ADDED]));
    assert_eq!(replies[0].allowed, run_bytes(&[ADDED]));
    assert!(replies[0].blocked.is_empty());
}

/// The same list's add and remove in one delta (bits 4 and 8): the pin's two
/// `if`s run 1407 before 1440, so the add commits and the remove takes it again
/// and the list ends empty. Run the other way round the add's duplicate skip
/// would come second and the target would stand - the order is the claim, as
/// Q620's `both_group_bits_run_add_then_remove` holds it for the group pair.
#[test]
fn both_key_bits_run_add_then_remove() {
    let mut scene = experience_scene();
    scene.region_info.estate.key_experiences = vec![ADDED];
    let verdict = scene.estate_experience_delta(OWNER, CIRCUIT, &key_send(true, true, ADDED));
    assert!(
        scene.region_info.estate.key_experiences.is_empty(),
        "the remove ran after the add's duplicate skip and took the entry"
    );
    assert!(verdict.key_add && verdict.key_remove);
}

/// A refused add beside a remove bit: the add's refusal takes its `else` with
/// it and the remove branch is a separate `if`, so it still runs and the flush
/// still answers - one delta carrying the cap's reach and the list. The two
/// branches are separate `if`s in the pin's worker and only the add's half is
/// conditional, as Q620 holds for the group pair at 1017-1024 and 1047.
#[test]
fn a_refused_add_beside_a_remove_bit_still_runs_the_remove() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = experience_scene();
    // The cap's own 8-run, with the remove's target on it: the add is refused
    // for the count and the remove takes the first occurrence.
    scene.region_info.estate.key_experiences = full_experiences();
    let verdict =
        scene.estate_experience_delta(OWNER, CIRCUIT, &key_send(true, true, seeded_experience(0)));
    assert!(verdict.key_remove, "1442 is a separate `if` from 1407");
    assert!(!verdict.key_add, "1409 refused the add");
    assert_eq!(
        scene.region_info.estate.key_experiences,
        experience_run(DELTA_SEED + 1, ESTATE_EXPERIENCE_LIMIT - 1),
        "the add was refused and the remove took the run's first"
    );
}

/// The frame's own door with the gate's recheck alert beside a key add: the
/// alerts go on the feed before the reply, the way the pin's worker sends the
/// recheck's at 1380 and reaches its flush at 1344-1345, and the reply carries
/// all three lists. The recheck alert is the region's to build
/// (`StaffGate::estate_experience_delta`), which is why the frame's own arm
/// cannot raise it and this test hands it over.
#[test]
fn the_door_answers_the_gate_s_alert_then_the_three_lists() {
    let door = Door::new(&[OWNER]);
    let (verdict, queued, estate) = door.run(
        OWNER,
        experience_estate(),
        &EstateExperienceDeltaSend {
            alert: Some(RECHECK_ALERT.to_owned()),
            key: Some(delta(true, false, ADDED)),
            allowed: None,
            blocked: None,
            fan_out: None,
        },
    );
    assert!(verdict.key_add);
    assert_eq!(estate.key_experiences, vec![ADDED], "the live model moved");
    let (alerts, replies) = feed_parts(&queued);
    assert_eq!(
        alerts,
        vec![RECHECK_ALERT.to_owned()],
        "1380, before the flush"
    );
    assert_eq!(
        replies.len(),
        1,
        "one `SendEstateExperiences`, never batched"
    );
    assert_eq!(replies[0].estate, 0, "block 0, the estate id (6589)");
    assert_eq!(
        replies[0].send_to_agent_only, "0",
        "block 1, the pin's literal (6577, 6591)"
    );
    assert_eq!(
        replies[0].blocked,
        run_bytes(&[]),
        "block 2 is a zero count"
    );
    assert_eq!(
        replies[0].key,
        run_bytes(&[ADDED]),
        "the trusted run (6605-6608)"
    );
    assert_eq!(
        replies[0].allowed,
        run_bytes(&[]),
        "block 4 is a zero count"
    );
}

/// The three runs in one packet, each from its own seed, so the replay can tell
/// them apart: blocked first, then the trusted list, then the allowed - the
/// pin's wire order and not its argument order, which is allowed, key, blocked
/// (6567). A frame that sent the module's argument order, or one list per
/// packet, answers a different packet; the `experience-list` rows record the
/// pin's own.
#[test]
fn the_three_lists_travel_in_the_wire_order_in_one_packet() {
    let door = Door::new(&[OWNER]);
    let estate = EstateInfo {
        estate_id: 120,
        owner: OWNER,
        managers: vec![MANAGER],
        blocked_experiences: experience_run(0x700, 2),
        key_experiences: experience_run(0x800, 1),
        allowed_experiences: experience_run(0x900, 3),
        ..Default::default()
    };
    let (_, queued, _) = door.run(OWNER, estate, &key_send(true, false, ADDED));
    let (alerts, replies) = feed_parts(&queued);
    assert!(alerts.is_empty());
    assert_eq!(replies.len(), 1, "one packet at every size the cap allows");
    let reply = &replies[0];
    assert_eq!(reply.estate, 120, "the region's estate id");
    assert_eq!(reply.send_to_agent_only, "0");
    assert_eq!(
        reply.blocked,
        run_bytes(&experience_run(0x700, 2)),
        "the blocked run first (6596-6600)"
    );
    let mut key = experience_run(0x800, 1);
    key.push(ADDED);
    assert_eq!(
        reply.key,
        run_bytes(&key),
        "the trusted run second, the new id last (6602-6608)"
    );
    assert_eq!(
        reply.allowed,
        run_bytes(&experience_run(0x900, 3)),
        "the allowed run last (6610-6614)"
    );
}

/// The reply's own header fields, which the recording does not carry and the
/// packet does: the requester's id (6569), the request's invoice (6573), the
/// nil session id the circuit stamps (6572) and no omitted trailing blocks
/// (6582-6587 allocate the array to the full count and write every one).
#[test]
fn the_reply_carries_the_requester_invoice_and_a_nil_session() {
    let door = Door::new(&[OWNER]);
    let (_, queued, _) = door.run(OWNER, experience_estate(), &key_send(true, false, ADDED));
    let replies: Vec<_> = queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::EstateExperienceList(packet) => Some(&**packet),
            _ => None,
        })
        .collect();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].agent_data.agent_id, OWNER, "6569");
    assert_eq!(replies[0].method_data.invoice, INVOICE, "6573");
    assert_eq!(replies[0].agent_data.session_id, Uuid::nil(), "6572");
    assert_eq!(replies[0].omitted_trailing_blocks, 0);
    assert_eq!(replies[0].param_list.len(), 6, "five blocks and the one id");
}

/// **The shared full-list flag across a burst** (Q720): the pin's
/// `sentAllowedFull` (1323) is declared outside the worker's `while` and never
/// reset inside it, so one worker run alerts at most once however many requests
/// find a full list. Two requests inside one interval - the trusted list full for
/// the first, the allowed list full for the second - alert once here, where a
/// flag held per request would alert twice and the pin would not.
#[test]
fn two_full_lists_across_one_burst_alert_once() {
    let _limits = crate::parcels::limits_lock();
    let hits = || crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_EXPERIENCES, "refuse");
    let door = Door::new(&[OWNER]);
    let mut estate = experience_estate();
    estate.key_experiences = full_experiences();
    estate.allowed_experiences = full_experiences();
    door.install(estate);
    let _ = door.drain(OWNER);

    let before = hits();
    let first = door.post(OWNER, &key_send(true, false, ADDED));
    let second = door.post(OWNER, &send(None, Some(delta(true, false, STRANGER)), None));
    assert!(
        !first.key_add,
        "the full trusted list refuses at 1409, so its loop at 1419 never ran"
    );
    assert!(
        !second.allowed_add,
        "the full allowed list refuses at 1462, so its loop at 1472 never ran"
    );
    assert_eq!(
        hits(),
        before + 2,
        "both requests reached an add branch and both were refused (1409, 1462)"
    );

    let queued = door.flushed(OWNER);
    let (alerts, replies) = feed_parts(&queued);
    // The sentence spelled out and not read off the constant under test, as the
    // cases above do: a changed noun reddens this one too.
    assert_eq!(
        alerts,
        vec![ALLOWED_FULL_SENTENCE],
        "one sentence for the run (1323), not one per request"
    );
    assert!(
        replies.is_empty(),
        "a refused add sits in the `else` (1435-1436, 1488-1489) and queues no reply"
    );
}

/// **The two-request case**, the closing condition this row's first fix names: a
/// key add and an allowed add from one client with distinct invoices, inside one
/// idle interval. The pin stores once and answers once with both edits and the
/// **later** invoice, because its worker records `changed[thisEstateID]` (1433,
/// 1486) and `sendExperienceLists[remote_client] = invoice` (1436, 1489) per
/// request and runs both at its 500 ms timeout (1338–1345), reading the three
/// lists at send time (`SendEstateExperienceLists` 1305–1310). Answering each
/// request as it arrives instead puts an intermediate snapshot on the wire under
/// the first invoice and admits a row per request.
#[test]
fn two_requests_in_one_burst_store_once_and_answer_once_with_the_later_invoice() {
    let frame = TerrainFrame::start_without_map().expect("the frame starts");
    let mut inbox = frame
        .estate_write_inbox()
        .expect("the frame owns one estate queue");
    let row = crate::estate_store::default_stored(120);
    frame
        .set_estate_base(Some(row.clone()))
        .expect("the base posts")
        .blocking_wait()
        .expect("the base installs");
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            estate: EstateInfo::from_stored(&row),
            ..Default::default()
        })
        .expect("the model posts")
        .blocking_wait()
        .expect("the model installs");
    let (_, feed, _) = attach(&frame, OWNER);

    let first = Uuid::from_u128(0x77);
    let second = Uuid::from_u128(0x78);
    let added = seeded_experience(3);
    frame
        .estate_experience_delta(
            OWNER,
            CIRCUIT,
            send(
                Some(EstateExperienceListDelta {
                    invoice: first,
                    ..delta(true, false, ADDED)
                }),
                None,
                None,
            ),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the key add ran");
    frame
        .estate_experience_delta(
            OWNER,
            CIRCUIT,
            send(
                None,
                Some(EstateExperienceListDelta {
                    invoice: second,
                    ..delta(true, false, added)
                }),
                None,
            ),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the allowed add ran");

    // Neither request ran the flush: the pin's worker holds both the store and
    // the reply until its `TryTake` comes back empty (1329, 1334-1356).
    assert!(
        inbox.try_recv().is_err(),
        "the store is the flush's (1338-1339) and not either request's"
    );
    assert!(
        feed.take_avatar_packets(usize::MAX)
            .iter()
            .all(|packet| !matches!(packet, AvatarPacket::EstateExperienceList(_))),
        "the reply is the flush's (1344-1345) and not either request's"
    );

    frame
        .experience_flush()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the flush ran");

    let job = inbox.try_recv().expect("one row for the one estate");
    assert_eq!(job.row.estate_id, 120);
    assert!(job.notify, "the raiser rides the flush (1341)");
    assert_eq!(
        job.row.key_experiences,
        vec![ADDED],
        "the first request's edit"
    );
    assert_eq!(
        job.row.allowed_experiences,
        vec![added],
        "the second request's edit"
    );
    assert!(
        inbox.try_recv().is_err(),
        "one estate stores once (1338-1339), and not once per request"
    );

    let queued = feed.take_avatar_packets(usize::MAX);
    let (alerts, replies) = feed_parts(&queued);
    assert!(alerts.is_empty(), "neither request alerted");
    assert_eq!(replies.len(), 1, "one reply for the burst, and not two");
    assert_eq!(
        replies[0].key,
        run_bytes(&[ADDED]),
        "the first request's edit, read at send time (1305-1310)"
    );
    assert_eq!(
        replies[0].allowed,
        run_bytes(&[added]),
        "the second request's edit, read at send time"
    );
    let packets: Vec<_> = queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::EstateExperienceList(packet) => Some(&**packet),
            _ => None,
        })
        .collect();
    assert_eq!(
        packets[0].method_data.invoice, second,
        "the later invoice: 1436 and 1489 overwrite the entry (6573)"
    );
    assert_eq!(packets[0].agent_data.agent_id, OWNER, "6569");
}

/// One distinct connection, for the reply bound's own flood: an entry is keyed by
/// the agent **and the circuit** the request arrived on - both halves of the pair,
/// and neither of them parsed from the packet - so bounding the list needs that
/// many connections and not that many requests from one.
fn connection(index: usize) -> Uuid {
    Uuid::from_u128(0x4d00 + index as u128)
}

/// One removal per request: the remove branch has no cap (1440–1458), so every
/// request reaches the reply queue and the lists stay empty — which keeps these
/// three cases about the bound and not about `estate.max-experiences`.
fn reply_flood() -> EstateExperienceDeltaSend {
    key_send(false, true, ADDED)
}

/// **One client's stream queues one owed reply and not one per request** (Q720):
/// the pin's `sendExperienceLists` is keyed by the client object (1319) and every
/// one of the six branches overwrites the entry it finds (1436, 1457, 1489,
/// 1510, 1545, 1566), so three requests down one connection are one reply and
/// not three. The bound counts entries and not requests for this reason, and a
/// batch that appended per request would grow the list on every packet one
/// client sends — which is what this reddens, the first of the three below.
#[test]
fn one_clients_stream_queues_one_owed_reply_and_not_one_per_request() {
    let mut scene = experience_scene();
    let before = scene.experience_batch.pending_replies();
    for _ in 0..3 {
        scene.estate_experience_delta(OWNER, CIRCUIT, &reply_flood());
    }
    assert_eq!(
        scene.experience_batch.pending_replies(),
        before + 1,
        "one entry for the connection, the pin's dictionary set at 1436"
    );
}

/// **The owed-reply list is bounded, and the bound reports** (Q720, AGENTS.md
/// §6): the pin's dictionary caps nothing and is cleared only at its flush
/// (1344–1345, 1347–1349), and neither did this batch before the bound — the
/// flush runs at the first frame tick past a deadline every admitted request
/// pushes out (1328–1329), so a frame that stops answering holds entries for the
/// life of the region. `MAX_EXPERIENCE_REPLIES` is the cap and
/// `estate.experience-replies` its readout. An unbounded list answers this one
/// by holding the 4097th entry, and a cap that reported nothing would answer it
/// by holding the 4097th silently.
#[test]
fn the_owed_reply_list_is_bounded_past_its_cap_and_reports() {
    let _limits = crate::parcels::limits_lock();
    let hits = || crate::parcels::limit_hits(ferroan_diag::ESTATE_EXPERIENCE_REPLIES, "refuse");
    let cap = crate::frame::scene_estate_experiences::MAX_EXPERIENCE_REPLIES;
    let mut scene = experience_scene();
    let before = hits();
    for index in 0..cap {
        scene.estate_experience_delta(connection(index), CIRCUIT, &reply_flood());
    }
    assert_eq!(
        scene.experience_batch.pending_replies(),
        cap,
        "every distinct connection is listed"
    );
    assert_eq!(hits(), before, "a listed connection reports nothing");
    // One connection past the cap: the fresh entry is refused and the ones
    // already listed stand, so the flush still answers them.
    scene.estate_experience_delta(connection(cap), CIRCUIT, &reply_flood());
    assert_eq!(
        scene.experience_batch.pending_replies(),
        cap,
        "the fresh entry is refused and the listed ones stand"
    );
    assert_eq!(
        hits(),
        before + 1,
        "the refusal reports under estate.experience-replies"
    );
}

/// **The bound counts entries and not requests** (Q720): a connection already
/// listed asks again past the cap, and the pin's dictionary set (1436) overwrites
/// its invoice and appends nothing, so there is no fresh entry to refuse and the
/// readout stays quiet. A bound that tested the list's length before the lookup
/// would report here and drop the overwrite, which is a different behaviour from
/// the pin's and this is what tells them apart.
#[test]
fn a_listed_client_overwrites_past_the_cap_and_reports_nothing() {
    let _limits = crate::parcels::limits_lock();
    let hits = || crate::parcels::limit_hits(ferroan_diag::ESTATE_EXPERIENCE_REPLIES, "refuse");
    let cap = crate::frame::scene_estate_experiences::MAX_EXPERIENCE_REPLIES;
    let mut scene = experience_scene();
    for index in 0..cap {
        scene.estate_experience_delta(connection(index), CIRCUIT, &reply_flood());
    }
    let before = hits();
    scene.estate_experience_delta(connection(0), CIRCUIT, &reply_flood());
    assert_eq!(
        scene.experience_batch.pending_replies(),
        cap,
        "the overwrite appends nothing"
    );
    assert_eq!(
        hits(),
        before,
        "an overwrite is not a fresh entry, so nothing is refused"
    );
}

/// **A peer reload inside the idle interval** (Q720's first fix): the two
/// accepted adds above, and a reloaded estate landing between them and the
/// flush. The pin's `changed` dictionary holds the settings object the branches
/// edited (1433, 1486) and its flush stores **that object** (1339), so a reload
/// replacing `Scene.RegionInfo.EstateSettings` (`Scene.cs` 6327) inside the
/// interval cannot take the accepted edit out of what is stored. Ferroan builds
/// its row from the live model at admit time, so the run retains the three lists
/// and the flush stores those.
///
/// The reply is the other half of the pin's split and is asserted the same way:
/// `SendEstateExperienceLists` reads `Scene.RegionInfo.EstateSettings` **at send
/// time** (1307), so after a reload the viewer is answered with the reloaded
/// lists while the store carries the edits. Both halves are the pin's, and the
/// test reddens if either moves.
#[test]
fn a_reload_inside_the_idle_interval_leaves_the_accepted_edits_in_the_store() {
    let frame = TerrainFrame::start_without_map().expect("the frame starts");
    let mut inbox = frame
        .estate_write_inbox()
        .expect("the frame owns one estate queue");
    let row = crate::estate_store::default_stored(120);
    frame
        .set_estate_base(Some(row.clone()))
        .expect("the base posts")
        .blocking_wait()
        .expect("the base installs");
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            estate: EstateInfo::from_stored(&row),
            ..Default::default()
        })
        .expect("the model posts")
        .blocking_wait()
        .expect("the model installs");
    let (_, feed, _) = attach(&frame, OWNER);

    let first = Uuid::from_u128(0x77);
    let second = Uuid::from_u128(0x78);
    let added = seeded_experience(3);
    frame
        .estate_experience_delta(
            OWNER,
            CIRCUIT,
            send(
                Some(EstateExperienceListDelta {
                    invoice: first,
                    ..delta(true, false, ADDED)
                }),
                None,
                None,
            ),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the key add ran");
    frame
        .estate_experience_delta(
            OWNER,
            CIRCUIT,
            send(
                None,
                Some(EstateExperienceListDelta {
                    invoice: second,
                    ..delta(true, false, added)
                }),
                None,
            ),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the allowed add ran");

    // The reload, and every one of its columns this can see is unlike the first:
    // the three lists carry ids of their own, so a flush that read the live model
    // instead of what the run retained stores these three and loses both edits.
    let mut reloaded = crate::estate_store::default_stored(120);
    reloaded.name = " Reloaded Estate ".to_owned();
    reloaded.allowed_experiences = vec![Uuid::from_u128(15)];
    reloaded.key_experiences = vec![Uuid::from_u128(16)];
    reloaded.blocked_experiences = vec![Uuid::from_u128(18)];
    frame
        .swap_estate(EstateInfo::from_stored(&reloaded), Some(reloaded.clone()))
        .expect("the reload posts")
        .blocking_wait()
        .expect("the reload runs");

    frame
        .experience_flush()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the flush ran");

    let job = inbox.try_recv().expect("one row for the one estate");
    assert_eq!(job.row.estate_id, 120);
    assert!(job.notify, "the raiser rides the flush (1341)");
    assert_eq!(
        job.row.key_experiences,
        vec![ADDED],
        "the first request's edit, from what the run retained (1433 stored at 1339)"
    );
    assert_eq!(
        job.row.allowed_experiences,
        vec![added],
        "the second request's edit (1486 stored at 1339)"
    );
    assert!(
        job.row.blocked_experiences.is_empty(),
        "the run never touched the blocked list, so it retains the empty one and not the reload's (1516-1547)"
    );
    // The divergence the retention does not close, asserted rather than hidden:
    // the pin's retained object carries its own name too, so a reload's other
    // columns would not reach the store there and do here, because
    // `estate_row_for_write` overlays every column the live model carries. Only
    // the three lists this worker owns have a Ferroan counterpart to retain.
    assert_eq!(
        job.row.name, " Reloaded Estate ",
        "the recorded divergence: a column the run does not own follows the reload"
    );
    assert!(inbox.try_recv().is_err(), "one estate stores once");

    let queued = feed.take_avatar_packets(usize::MAX);
    let (alerts, replies) = feed_parts(&queued);
    assert!(
        alerts.is_empty(),
        "the reload raises nothing, as 6327 does not"
    );
    assert_eq!(replies.len(), 1, "the flush answers once (1344-1345)");
    assert_eq!(replies[0].estate, 120, "block 0 is the estate id (1372)");
    // The reply reads the live model **at send time** (1307), which the reload
    // replaced, so the viewer is answered with the reloaded lists while the row
    // stored above carries the edits (1339). The split is the pin's own and not
    // Ferroan's: `SendEstateExperienceLists` takes
    // `Scene.RegionInfo.EstateSettings` at 1307 and the flush stores the object
    // the `changed` dictionary held at 1339, and a reload between the two moves
    // the first and not the second.
    assert_eq!(
        replies[0].blocked,
        run_bytes(&[Uuid::from_u128(18)]),
        "the reloaded blocked list, read at send time"
    );
    assert_eq!(
        replies[0].key,
        run_bytes(&[Uuid::from_u128(16)]),
        "the reloaded key list, and not the accepted add"
    );
    assert_eq!(
        replies[0].allowed,
        run_bytes(&[Uuid::from_u128(15)]),
        "the reloaded allowed list, and not the accepted add"
    );
}

/// **The tick's own deadline**, and the one case here that can see it. Every
/// other case that reads a reply or a stored row drives the flush through
/// [`TerrainFrame::experience_flush`], which posts onto the frame's own request
/// channel, so the call the frame's tick makes at the pin's 500 ms timeout
/// (`EstateManagementModule.cs` 1329, 1334-1356 at Pin10) is the only thing that
/// can produce both without a test asking for it — and a suite in which nothing
/// reddens when that call is deleted cannot tell a live region's flush from a
/// missing one. Nothing is flushed here. The delta is posted to a running frame
/// and the two consequences are waited for on the clock the pin's worker runs
/// on, under a bound well past the deadline and the frame's tick period, so a
/// host slow enough to outlast them says so by name instead of hanging.
#[test]
fn the_ticks_own_deadline_answers_a_delta_no_test_flushed() {
    let frame = TerrainFrame::start_without_map().expect("the frame starts");
    let mut inbox = frame
        .estate_write_inbox()
        .expect("the frame owns one estate queue");
    let row = crate::estate_store::default_stored(120);
    frame
        .set_estate_base(Some(row.clone()))
        .expect("the base posts")
        .blocking_wait()
        .expect("the base installs");
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            estate: EstateInfo::from_stored(&row),
            ..Default::default()
        })
        .expect("the model posts")
        .blocking_wait()
        .expect("the model installs");
    let (_, feed, _) = attach(&frame, OWNER);

    frame
        .estate_experience_delta(OWNER, CIRCUIT, key_send(true, false, ADDED))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the key add ran");

    // The row and the reply are the flush's and not the arm's (1338-1339,
    // 1344-1345), and the tick is the only thing left to run the flush.
    let bound = std::time::Duration::from_secs(15);
    let started = std::time::Instant::now();
    let job = loop {
        if let Ok(job) = inbox.try_recv() {
            break job;
        }
        assert!(
            started.elapsed() < bound,
            "no row was admitted within {bound:?}, and nothing in this test \
             flushed: the tick's deadline call is what admits one"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert_eq!(job.row.estate_id, 120);
    assert!(job.notify, "the raiser rides the flush (1341)");
    assert_eq!(job.row.key_experiences, vec![ADDED], "the delta's own edit");

    let mut queued = feed.take_avatar_packets(usize::MAX);
    while !queued
        .iter()
        .any(|packet| matches!(packet, AvatarPacket::EstateExperienceList(_)))
    {
        assert!(
            started.elapsed() < bound,
            "no reply reached the feed within {bound:?}, and nothing in this \
             test flushed: the pin's worker holds it for its idle flush \
             (1319, 1344-1345)"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        queued = feed.take_avatar_packets(usize::MAX);
    }

    // Read as the pin's layout says and not through the door's `feed_parts`,
    // which reddens on any other packet the tick's own clocks put on the feed
    // inside a window longer than the cases that use it span.
    let replies: Vec<ExperienceReply> = queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::EstateExperienceList(packet) => Some(experience_reply(packet)),
            _ => None,
        })
        .collect();
    assert_eq!(replies.len(), 1, "one reply for one request");
    assert_eq!(
        replies[0].key,
        run_bytes(&[ADDED]),
        "the edit, read at send time (1305-1310)"
    );
    assert!(
        replies[0].blocked.is_empty(),
        "the column no branch touched stays empty (6596-6614)"
    );
    assert!(
        replies[0].allowed.is_empty(),
        "the column no branch touched stays empty"
    );
    let packet = queued
        .iter()
        .find_map(|packet| match packet {
            AvatarPacket::EstateExperienceList(packet) => Some(&**packet),
            _ => None,
        })
        .expect("the loop above broke on one");
    assert_eq!(packet.agent_data.agent_id, OWNER, "the requester (6569)");
    assert_eq!(
        packet.method_data.invoice, INVOICE,
        "the request's own invoice, which is the burst's later invoice when a \
         burst carries two (6573)"
    );
    assert!(
        inbox.try_recv().is_err(),
        "one estate stores once (1338-1339), and not once per tick"
    );
}

/// **The stored lists after a restart of the region.** The frame's flush admits
/// one write onto the region's estate writer when any branch moved a list - the
/// pin's flush stores `changed.Values` at 1339 - and the row it admits carries
/// the model's three Experience lists over the base's, so a restart reads back
/// what the delta committed and not what the region loaded. This is the store
/// leg Q723's admission exists for, read the way the region's writer reads it.
#[test]
fn an_experience_delta_admits_one_row_and_a_restart_reads_the_lists_back() {
    let frame = TerrainFrame::start_without_map().expect("the frame starts");
    let mut inbox = frame
        .estate_write_inbox()
        .expect("the frame owns one estate queue");
    let mut row = crate::estate_store::default_stored(120);
    row.owner = OWNER;
    row.managers = vec![MANAGER];
    // The base carries a list of its own on each of the three columns, off the
    // fresh defaults, so a write built from the base alone reddens the asserts
    // below instead of matching what it was loaded with.
    row.allowed_experiences = vec![Uuid::from_u128(5)];
    row.key_experiences = vec![Uuid::from_u128(6)];
    row.blocked_experiences = vec![Uuid::from_u128(8)];
    frame
        .set_estate_base(Some(row.clone()))
        .expect("the base posts")
        .blocking_wait()
        .expect("the base installs");
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            estate: EstateInfo::from_stored(&row),
            ..Default::default()
        })
        .expect("the model posts")
        .blocking_wait()
        .expect("the model installs");

    frame
        .estate_experience_delta(
            Uuid::from_u128(7),
            CIRCUIT,
            send(
                Some(delta(true, false, ADDED)),
                Some(delta(false, true, Uuid::from_u128(5))),
                None,
            ),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();

    // The admission is the flush's and not the arm's (1338-1339): the delta
    // records `changed[thisEstateID]` and the frame's tick admits the row at the
    // first tick past the 500 ms the request set.
    frame
        .experience_flush()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the flush ran");
    let job = inbox.try_recv().expect("one row admitted, and only one");
    assert_eq!(job.row.estate_id, 120);
    assert!(
        job.notify,
        "1341: the pin raises the estate info change once its store loop has \
         returned, so the row carries the raiser and the region's writer posts \
         `update_estate` to the estate's other regions after the store lands \
         and not on the frame thread"
    );
    assert_eq!(
        job.row.key_experiences,
        vec![Uuid::from_u128(6), ADDED],
        "the model's trusted list over the base's"
    );
    assert!(
        job.row.allowed_experiences.is_empty(),
        "the base's allowed entry was removed and not carried over"
    );
    assert_eq!(
        job.row.blocked_experiences,
        vec![Uuid::from_u128(8)],
        "the column no branch touched stays on the base"
    );

    // The restart: the row the writer would store, read back the way
    // `EstateInfo::from_stored` reads a store row at startup.
    let reopened = EstateInfo::from_stored(&job.row);
    assert_eq!(reopened.key_experiences, vec![Uuid::from_u128(6), ADDED]);
    assert!(reopened.allowed_experiences.is_empty());
    assert_eq!(reopened.blocked_experiences, vec![Uuid::from_u128(8)]);
    assert!(
        inbox.try_recv().is_err(),
        "one delta admits one row, as the pin's one flush stores one settings object"
    );
}

/// A delta that changes nothing admits nothing: the pin's `changed` dictionary
/// holds no entry for a request its outer gate dropped or a branch that refused
/// at the cap, and its flush therefore stores nothing (1338-1340). The readout
/// counts the refusal; the queue takes no row.
#[test]
fn a_refused_delta_admits_no_row() {
    let _limits = crate::parcels::limits_lock();
    let frame = TerrainFrame::start_without_map().expect("the frame starts");
    let mut inbox = frame
        .estate_write_inbox()
        .expect("the frame owns one estate queue");
    let row = crate::estate_store::default_stored(120);
    frame
        .set_estate_base(Some(row.clone()))
        .expect("the base posts")
        .blocking_wait()
        .expect("the base installs");
    let mut estate = EstateInfo::from_stored(&row);
    estate.key_experiences = full_experiences();
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            estate,
            ..Default::default()
        })
        .expect("the model posts")
        .blocking_wait()
        .expect("the model installs");

    frame
        .estate_experience_delta(Uuid::from_u128(7), CIRCUIT, key_send(true, false, ADDED))
        .unwrap()
        .blocking_wait()
        .unwrap();
    // Past a flush, which the refusal did not prevent: the request still
    // restarts the pin's 500 ms (1328-1329), so the flush runs and finds a batch
    // with no store pending and no reply owed.
    frame
        .experience_flush()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the flush ran");
    assert!(
        inbox.try_recv().is_err(),
        "the cap's refusal sets no `changed` entry (1433 sits in the `else`)"
    );
}

/// The base row's three model-less columns and the model's three lists are
/// `estate_write`'s overlay's business; this is the same overlay read from the
/// Experience side, and the one thing it must not do is store a list the frame
/// changed back as it was loaded.
#[test]
fn the_overlay_takes_the_three_experience_lists_from_the_model() {
    let base = crate::estate_store::default_stored(120);
    let live = EstateInfo {
        allowed_experiences: experience_run(0x900, 2),
        key_experiences: vec![ADDED],
        blocked_experiences: Vec::new(),
        ..EstateInfo::from_stored(&base)
    };
    let row = crate::estate_write::estate_row_for_write(&base, &live);
    assert_eq!(row.allowed_experiences, live.allowed_experiences);
    assert_eq!(row.key_experiences, vec![ADDED]);
    assert!(row.blocked_experiences.is_empty(), "the model emptied it");
}

/// The door's own sentence, for the test that tells the frame's recheck apart
/// from the gate's: the region's constant is `ferroan-region`'s and this crate
/// holds no copy of it, so the spy carries a third one and the feed's alert is
/// read against all three.
const DOOR_SENTENCE: &str = "the door's own sentence";

/// A door that answers whatever a test tells it and counts what it was asked.
/// The region's own door reads a circuit registry and a staff gate
/// (`ferroan-region/src/estate_experience_door.rs`); this one stands in for both
/// so the frame's side of the dequeue gate — which question is asked, when, and
/// whether the place comes back — is witnessed without a region.
struct SpyDoor {
    active: bool,
    /// The circuit the region holds for the agent, which is what 1359–1360
    /// tests against the request's own circuit (Q720). [`Self::new`] seats
    /// [`CIRCUIT`], so a test that posts with the default circuit passes the
    /// dequeue gate and one that posts after [`Self::replace_circuit`] does not.
    current: std::sync::Mutex<EstateExperienceCircuit>,
    rights: Option<&'static str>,
    /// 1376's `isadmin`, read at consumption and asked apart from the recheck
    /// because the fan-out filter needs the two apart (Q720).
    admin: std::sync::atomic::AtomicBool,
    settled: std::sync::atomic::AtomicUsize,
    asked: std::sync::atomic::AtomicUsize,
    asked_admin: std::sync::atomic::AtomicUsize,
    /// The circuits the frame asked the dequeue gate's question with, in order.
    /// The list and not a count is the witness: it says the flush asks again
    /// **and** asks it with the entry's own circuit and not with a nil, which a
    /// count alone cannot tell apart - and it says the question was asked with
    /// **both** halves, which a list of sessions cannot.
    asked_circuits: std::sync::Mutex<Vec<EstateExperienceCircuit>>,
}

impl SpyDoor {
    fn new(active: bool, rights: Option<&'static str>) -> Arc<SpyDoor> {
        Arc::new(SpyDoor {
            active,
            current: std::sync::Mutex::new(CIRCUIT),
            rights,
            admin: std::sync::atomic::AtomicBool::new(true),
            settled: std::sync::atomic::AtomicUsize::new(0),
            asked: std::sync::atomic::AtomicUsize::new(0),
            asked_admin: std::sync::atomic::AtomicUsize::new(0),
            asked_circuits: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// How many requests gave their place back.
    fn settled(&self) -> usize {
        self.settled.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The agent's circuit is replaced, which is what a logout and a login
    /// inside the queue's wait do to the pin's `remote_client` (Q720): the row
    /// the region holds names a circuit the waiting request is no longer on, so
    /// that request answers `false` at 1359–1360 and its queued reply is
    /// dropped at the flush. Both shapes arrive here. [`REPLACEMENT_CIRCUIT`] is
    /// the one a new session came with, and [`REPLAY_CIRCUIT`] is the one a
    /// **replayed admission that kept the session id** left: `accept` mints a
    /// fresh generation per admission
    /// (`crates/ferroan-region/src/simulation.rs`), so the session half is
    /// [`SESSION`] again and only the generation moved. `seat_generation`
    /// overwrites the row the same way, which is what makes this the same move
    /// and not a look-alike.
    fn replace_circuit(&self, circuit: EstateExperienceCircuit) {
        *self
            .current
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = circuit;
    }

    /// The circuits the frame asked the dequeue gate's question with.
    fn asked_circuits(&self) -> Vec<EstateExperienceCircuit> {
        self.asked_circuits
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// How many times the frame asked the rights question.
    fn asked_rights(&self) -> usize {
        self.asked.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The requester has lost the administrator flag and still manages the
    /// estate, so the recheck at 1376–1382 passes and the flag at 1376 does not.
    fn demote(&self) {
        self.admin.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    /// How many times the frame asked the administrator question.
    fn asked_admin(&self) -> usize {
        self.asked_admin.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl crate::estate::EstateExperienceDoor for SpyDoor {
    /// 1359–1360, read against the request's own circuit and not only against
    /// the agent (Q720): a door that ignored the circuit would answer `true` for
    /// a replaced one and the frame would apply the old request to the
    /// replacement, which is the divergence the tests below redden. Both halves
    /// are read, because the pin's key is the client object and a session id is
    /// not one: [`REPLAY_CIRCUIT`] keeps [`SESSION`] and moves only the
    /// generation, and a door that compared sessions would let it through.
    fn circuit_current(&self, _agent: Uuid, circuit: EstateExperienceCircuit) -> bool {
        self.asked_circuits
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(circuit);
        let current = *self
            .current
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        self.active && current == circuit
    }

    fn lost_rights_alert(&self, _agent: Uuid) -> Option<&'static str> {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.rights
    }

    fn is_administrator(&self, _agent: Uuid) -> bool {
        self.asked_admin
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.admin.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn request_settled(&self) {
        self.settled
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Install a spy on a running frame, and wait for it: the install rides the
/// frame's own request channel, so it lands ahead of the delta the test posts
/// next and the frame has consumed it by the time `run` answers.
fn install_spy(frame: &TerrainFrame, spy: &Arc<SpyDoor>) {
    frame
        .set_experience_door(Some(
            Arc::clone(spy) as Arc<dyn crate::estate::EstateExperienceDoor>
        ))
        .expect("the door posts")
        .blocking_wait()
        .expect("the door installs");
}

/// **The pin's dequeue gate, first question** (Q720): `remote_client =
/// req.remote_client; if (!remote_client.IsActive) continue;`
/// (`EstateManagementModule.cs` 1359-1360 at Pin10
/// 7dbaf74dd6d4c520d31875b7e37a31fade29323a). The client went while the request
/// waited in the frame's channel, and the pin throws the request away **without
/// a word** — no branch, no alert, no reply and no store — so the viewer sees
/// nothing and the next request in the batch is the one that reaches the flush.
/// Ferroan's channel is a queue of its own for the reason the pin's collection
/// is, so the question is asked at consumption and not only at ingress.
#[test]
fn a_queued_delta_from_a_gone_session_is_discarded_without_a_word() {
    let door = Door::new(&[OWNER]);
    // The spy would raise the recheck's alert if the frame asked, and this test
    // is the one that says it must not: 1359-1360 precedes 1376-1382.
    let spy = SpyDoor::new(false, Some(DOOR_SENTENCE));
    install_spy(&door.frame, &spy);

    let (verdict, queued, estate) =
        door.run(OWNER, experience_estate(), &key_send(true, false, ADDED));
    let (alerts, replies) = feed_parts(&queued);
    assert!(
        alerts.is_empty(),
        "1359-1360's `continue` raises nothing, so the feed carries no alert"
    );
    assert!(
        replies.is_empty(),
        "the flush at 1344-1345 is never reached, so no `setexperience` is queued"
    );
    assert!(
        !any_branch_ran(&verdict),
        "no branch ran, so the verdict carries no fan-out flag"
    );
    assert!(
        verdict.fan_out.is_none(),
        "1369's `doOtherEstates` is read after the skip, so the region walks nothing"
    );
    assert!(
        estate.key_experiences.is_empty(),
        "the list the request named is untouched, and so no row is admitted"
    );
    assert_eq!(
        spy.settled(),
        1,
        "the discarded request still gives its place back: a place spent by a \
         request the pin throws away is a place the next viewer's edit waits for"
    );
}

/// **The dequeue gate is asked for the session and not only for the agent**
/// (Q720). `EstateExperienceDeltaRequest` carries the client object the packet
/// arrived on (`EstateManagementModule.cs` 1271–1277 at Pin10
/// `7dbaf74dd6`), and 1359–1360 tests that object against the agent's viewer now:
/// a logout and a login inside the queue's wait leaves a request on
/// [`SESSION`] that the agent's current session no longer names, and the pin
/// `continue`s past it without a word. A question asked for the agent alone
/// answers yes there, and the frame would apply the old session's edit to the
/// estate its replacement now sits in.
///
/// The replacement is installed **before** the post and not raced against it:
/// the frame consumes its request channel on its own thread, so a test that
/// posted first and replaced second could be read on either side of the swap and
/// would pass or fail on the interleaving rather than on the code. What this
/// witnesses is therefore the state at consumption - the request carries
/// [`CIRCUIT`], the door holds [`REPLACEMENT_CIRCUIT`], and the answer is no. The
/// swap itself is the region's own door's test.
#[test]
fn an_edit_queued_by_a_session_replaced_before_the_dequeue_changes_nothing() {
    let door = Door::new(&[OWNER]);
    // Active and entitled, so the circuit is the only thing wrong: a door that
    // refused for either of the other two reasons would pass this test as well.
    let spy = SpyDoor::new(true, Some(DOOR_SENTENCE));
    install_spy(&door.frame, &spy);
    spy.replace_circuit(REPLACEMENT_CIRCUIT);

    let (verdict, queued, estate) = door.run_on(
        OWNER,
        CIRCUIT,
        experience_estate(),
        &key_send(true, false, ADDED),
    );
    let (alerts, replies) = feed_parts(&queued);
    assert!(
        alerts.is_empty(),
        "1359-1360's `continue` raises nothing, so the feed carries no alert"
    );
    assert!(
        replies.is_empty(),
        "nothing was queued, so the flush has no reply to ask about"
    );
    assert!(
        !any_branch_ran(&verdict),
        "no branch ran, so the verdict carries no fan-out flag"
    );
    assert!(
        verdict.fan_out.is_none(),
        "1369's `doOtherEstates` is read after the skip, so the region walks nothing"
    );
    assert!(
        estate.key_experiences.is_empty(),
        "the list the request named is untouched, and so no row is admitted"
    );
    assert_eq!(
        spy.asked_circuits(),
        vec![CIRCUIT],
        "asked with the circuit the packet arrived on and not with the agent's \
         current one, and asked once - the flush has no entry to ask about"
    );
    assert_eq!(
        spy.settled(),
        1,
        "the discarded request gives its place back"
    );
}

/// **The flush asks the session again, and drops the reply and not the row**
/// (Q720). The pin's `sendExperienceLists` is keyed by the client object (1319)
/// and `SendEstateExperienceLists` stamps the packet with that object's own
/// `AgentId` and `SessionId` (`LLClientView.cs` 6571–6572 at Pin10
/// `7dbaf74dd6`), so a session replaced inside the idle interval is a different
/// client there and gets no reply to an invoice it never sent. The store at
/// 1338–1339 precedes 1344–1345 and nothing between the two reads the client, so
/// the edit this run accepted is still stored.
///
/// The replacement lands between the two here: the post passes the dequeue gate
/// on [`CIRCUIT`], the branch commits and the row is admitted, and only then does
/// the agent's circuit change - the frame's idle interval is the pin's 500 ms
/// wait, and this is the swap inside it.
#[test]
fn a_session_replaced_before_the_flush_keeps_the_edit_and_gets_no_reply() {
    let door = Door::new(&[OWNER]);
    // The store leg needs a base row to carry the retained lists onto, which is
    // what a region that loaded an estate has and a fresh grid has not.
    let mut row = crate::estate_store::default_stored(120);
    row.owner = OWNER;
    row.managers = vec![MANAGER];
    let mut inbox = door.inbox().expect("the frame owns one estate queue");
    door.frame
        .set_estate_base(Some(row.clone()))
        .expect("the base posts")
        .blocking_wait()
        .expect("the base installs");
    door.install(EstateInfo::from_stored(&row));
    let spy = SpyDoor::new(true, None);
    install_spy(&door.frame, &spy);

    // The dequeue gate passes on the circuit the packet arrived on, the branch
    // commits, and the reply is queued under that circuit.
    let verdict = door.post(OWNER, &key_send(true, false, ADDED));
    assert!(verdict.key_add, "1419: the branch committed");
    assert_eq!(door.model().key_experiences, vec![ADDED], "the list moved");
    assert_eq!(
        spy.asked_circuits(),
        vec![CIRCUIT],
        "asked once so far, where the request was dequeued"
    );

    // Now the agent's circuit becomes the replacement's.
    spy.replace_circuit(REPLACEMENT_CIRCUIT);
    let queued = door.flushed(OWNER);

    let (alerts, replies) = feed_parts(&queued);
    assert!(
        alerts.is_empty(),
        "the flush raises nothing of its own, and a dropped reply is not an alert"
    );
    assert!(
        replies.is_empty(),
        "1319 keys the reply by the client object, so the replacement is not \
         answered under an invoice it never sent"
    );
    assert_eq!(
        spy.asked_circuits(),
        vec![CIRCUIT, CIRCUIT],
        "the flush asks the entry's own circuit and not the agent's current one, \
         which is what makes the answer no"
    );
    let job = inbox.try_recv().expect("the edit is still stored");
    assert_eq!(
        job.row.key_experiences,
        vec![ADDED],
        "1338-1339 precedes 1344-1345, so the store is not dropped with the reply"
    );
    assert!(
        job.notify,
        "and neither is the raiser: 1341 follows the store loop and not the \
         reply, which this run dropped"
    );
}

/// **The dequeue gate is asked for the circuit and not only for the session**
/// (Q720). A replayed admission can preserve the Presence session ID while
/// replacing the circuit: the region's `accept` mints a fresh generation per
/// admission and the row keeps the session id the viewer presented, so the row
/// the dequeue gate reads names the *same* session as a request queued before it
/// and a circuit that request never had. The pin cannot inherit that request -
/// its queue is keyed by the client object (`EstateManagementModule.cs`
/// 1271–1277 at Pin10 `7dbaf74dd6`) and a replayed admission is a new
/// object there - but a question asked for the session alone answers yes here,
/// and the frame would apply the retired circuit's queued edit to the estate its
/// replacement now sits in.
///
/// [`REPLAY_CIRCUIT`] is that shape: [`SESSION`] kept and
/// [`REPLACEMENT_GENERATION`] in its place, so the only difference between this
/// test and the one above is the half that moved. The replacement is installed
/// **before** the post, for the reason that test gives.
#[test]
fn an_edit_queued_by_a_circuit_replaced_under_the_same_session_changes_nothing() {
    let door = Door::new(&[OWNER]);
    // Active and entitled, so the circuit is the only thing wrong.
    let spy = SpyDoor::new(true, Some(DOOR_SENTENCE));
    install_spy(&door.frame, &spy);
    spy.replace_circuit(REPLAY_CIRCUIT);
    // The premise, read where the test uses it: a door that compared sessions
    // answers yes to this swap, and that is the whole difference from the test
    // above.
    assert_eq!(
        REPLAY_CIRCUIT.session, SESSION,
        "the session id survived the replayed admission"
    );
    assert_ne!(REPLAY_CIRCUIT.generation, GENERATION, "the circuit did not");

    let (verdict, queued, estate) = door.run_on(
        OWNER,
        CIRCUIT,
        experience_estate(),
        &key_send(true, false, ADDED),
    );
    let (alerts, replies) = feed_parts(&queued);
    assert!(
        alerts.is_empty(),
        "1359-1360's `continue` raises nothing, so the feed carries no alert"
    );
    assert!(
        replies.is_empty(),
        "nothing was queued, so the flush has no reply to ask about"
    );
    assert!(
        !any_branch_ran(&verdict),
        "no branch ran, so the verdict carries no fan-out flag"
    );
    assert!(
        verdict.fan_out.is_none(),
        "1369's `doOtherEstates` is read after the skip, so the region walks nothing"
    );
    assert!(
        estate.key_experiences.is_empty(),
        "the retired circuit's edit never reached the lists its replacement now sits in"
    );
    assert_eq!(
        spy.asked_circuits(),
        vec![CIRCUIT],
        "asked with both halves of the circuit the packet arrived on, and once - \
         the flush has no entry to ask about"
    );
    assert_eq!(
        spy.settled(),
        1,
        "the discarded request gives its place back"
    );
}

/// **The flush drops a same-session replay's reply too, and keeps its row**
/// (Q720). The pin's `sendExperienceLists` is keyed by the client object (1319)
/// and `SendEstateExperienceLists` stamps the packet with that object's own
/// `AgentId` and `SessionId` (`LLClientView.cs` 6571–6572 at Pin10
/// `7dbaf74dd6`), so an entry whose circuit is no longer current is a different
/// client there and gets no reply to an invoice it never sent. A replayed
/// admission that kept the session id is that entry here: the edit was accepted
/// and stored, and the answer belongs to a circuit the agent no longer has - not
/// to the replacement's feed under the retired circuit's invoice.
///
/// The swap lands between the two halves, as in the test above: the post passes
/// the dequeue gate on [`CIRCUIT`], the branch commits and the row is admitted,
/// and only then does the agent's circuit change to [`REPLAY_CIRCUIT`].
#[test]
fn a_circuit_replaced_under_the_same_session_before_the_flush_gets_no_reply() {
    let door = Door::new(&[OWNER]);
    let mut row = crate::estate_store::default_stored(120);
    row.owner = OWNER;
    row.managers = vec![MANAGER];
    let mut inbox = door.inbox().expect("the frame owns one estate queue");
    door.frame
        .set_estate_base(Some(row.clone()))
        .expect("the base posts")
        .blocking_wait()
        .expect("the base installs");
    door.install(EstateInfo::from_stored(&row));
    let spy = SpyDoor::new(true, None);
    install_spy(&door.frame, &spy);

    // The dequeue gate passes on the circuit the packet arrived on, the branch
    // commits, and the reply is queued under that circuit.
    let verdict = door.post(OWNER, &key_send(true, false, ADDED));
    assert!(verdict.key_add, "1419: the branch committed");
    assert_eq!(door.model().key_experiences, vec![ADDED], "the list moved");
    assert_eq!(
        spy.asked_circuits(),
        vec![CIRCUIT],
        "asked once so far, where the request was dequeued"
    );

    // Now the agent's circuit becomes the replayed admission's: the same session
    // id, a generation the retired circuit never had.
    assert_eq!(REPLAY_CIRCUIT.session, SESSION, "the session is kept");
    spy.replace_circuit(REPLAY_CIRCUIT);
    let queued = door.flushed(OWNER);

    let (alerts, replies) = feed_parts(&queued);
    assert!(
        alerts.is_empty(),
        "the flush raises nothing of its own, and a dropped reply is not an alert"
    );
    assert!(
        replies.is_empty(),
        "1319 keys the reply by the client object, so the replacement is not \
         answered under an invoice its retired circuit sent"
    );
    assert_eq!(
        spy.asked_circuits(),
        vec![CIRCUIT, CIRCUIT],
        "the flush asks the entry's own circuit - both halves - and not the \
         agent's current one, which is what makes the answer no"
    );
    let job = inbox.try_recv().expect("the edit is still stored");
    assert_eq!(
        job.row.key_experiences,
        vec![ADDED],
        "1338-1339 precedes 1344-1345, so the store is not dropped with the reply"
    );
    assert!(
        job.notify,
        "and neither is the raiser: the accepted edit is stored and raised for \
         the run that made it"
    );
}

/// **Two circuits of one agent are two clients, and the flush answers the live
/// one alone** (Q720). The pin's `sendExperienceLists` is a
/// `Dictionary<IClientAPI, UUID>` (1319) and its key is the **client object** the
/// request arrived on (1271–1277), not the agent: an agent whose circuit was
/// replaced inside one burst is two keys there, so both requests are recorded
/// (1436, 1489) and the flush answers both (1344–1345), each on its own client's
/// feed under its own invoice, through `SendEstateExperienceLists` 1305–1310
/// which stamps that object's `AgentId` and `SessionId` (`LLClientView.cs`
/// 6571–6572 at Pin10 `7dbaf74dd6`). One of the two clients is the retired
/// circuit's and has no viewer to answer, so what the live viewer sees is **one**
/// reply and not two: the live circuit's, under the invoice the live circuit sent.
///
/// A coalescing key that read the session alone never reaches the wire. It would
/// fold the second request into the entry the first circuit asked for, and the
/// flush would then drop that entry - the circuit seated in it is no longer
/// current - and answer nothing, so the live viewer loses a reply it earned. The
/// four asks below are the witness: the gate asked each request with the circuit
/// it arrived on, and the flush asked each **entry** with the entry's own circuit,
/// so four asks are two entries and not one.
///
/// The store is the other half of the pin's split and is asserted beside it.
/// `changed` is keyed by **estate** (1318) and not by client, so the two circuits'
/// edits are one admission (1338–1339) and ride ahead of the replies
/// (1344–1345), and the one reply the live circuit gets carries both.
#[test]
fn a_replaced_circuit_of_one_agent_gets_its_own_reply_and_answers_alone() {
    let door = Door::new(&[OWNER]);
    let mut row = crate::estate_store::default_stored(120);
    row.owner = OWNER;
    row.managers = vec![MANAGER];
    let mut inbox = door.inbox().expect("the frame owns one estate queue");
    door.frame
        .set_estate_base(Some(row.clone()))
        .expect("the base posts")
        .blocking_wait()
        .expect("the base installs");
    door.install(EstateInfo::from_stored(&row));
    let spy = SpyDoor::new(true, None);
    install_spy(&door.frame, &spy);

    let first = Uuid::from_u128(0x79);
    let second = Uuid::from_u128(0x7a);
    let allowed = seeded_experience(3);

    // The retired circuit's request: the gate passes on the circuit it arrived
    // on, the branch commits, and the entry is keyed by that circuit.
    let verdict = door.post(
        OWNER,
        &send(
            Some(EstateExperienceListDelta {
                invoice: first,
                ..delta(true, false, ADDED)
            }),
            None,
            None,
        ),
    );
    assert!(verdict.key_add, "1419: the first branch committed");

    // The replayed admission lands between the two requests, as the test above
    // gives it: the session id kept and the generation moved, which is the only
    // difference from a login that moved both halves.
    assert_eq!(REPLAY_CIRCUIT.session, SESSION, "the session survived");
    assert_ne!(REPLAY_CIRCUIT.generation, GENERATION, "the circuit did not");
    spy.replace_circuit(REPLAY_CIRCUIT);

    // The replacement's own request is a different client at 1319 and not the
    // same agent asking twice, so it gets its own entry and overwrites nothing.
    let verdict = door.post_on(
        OWNER,
        REPLAY_CIRCUIT,
        &send(
            None,
            Some(EstateExperienceListDelta {
                invoice: second,
                ..delta(true, false, allowed)
            }),
            None,
        ),
    );
    assert!(
        verdict.allowed_add,
        "1472: the second branch's loop ran, on the circuit the packet arrived on"
    );

    let queued = door.flushed(OWNER);
    let (alerts, replies) = feed_parts(&queued);
    assert!(alerts.is_empty(), "neither request alerted");
    assert_eq!(
        replies.len(),
        1,
        "two entries were queued and one was dropped: the retired circuit's"
    );
    assert_eq!(
        replies[0].key,
        run_bytes(&[ADDED]),
        "the first circuit's edit"
    );
    assert_eq!(
        replies[0].allowed,
        run_bytes(&[allowed]),
        "the second circuit's edit, read at send time (1305–1310)"
    );
    let packets: Vec<_> = queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::EstateExperienceList(packet) => Some(&**packet),
            _ => None,
        })
        .collect();
    assert_eq!(
        packets[0].method_data.invoice, second,
        "the invoice the live circuit sent (6573), and not the retired one's"
    );
    assert_eq!(packets[0].agent_data.agent_id, OWNER, "6571");
    assert_eq!(
        spy.asked_circuits(),
        vec![CIRCUIT, REPLAY_CIRCUIT, CIRCUIT, REPLAY_CIRCUIT],
        "the gate asked each request with the circuit it arrived on and the flush \
         asked each entry with the entry's own circuit: four asks are two entries \
         and not one, and the retired one answered no"
    );

    // 1318 keys `changed` by estate and not by client, so the two circuits' edits
    // are one row and the raiser rides the flush (1341) ahead of the replies.
    let job = inbox.try_recv().expect("one row for the one estate");
    assert_eq!(job.row.estate_id, 120);
    assert_eq!(
        job.row.key_experiences,
        vec![ADDED],
        "the first circuit's edit, stored with the second's"
    );
    assert_eq!(
        job.row.allowed_experiences,
        vec![allowed],
        "the second circuit's"
    );
    assert!(job.notify, "the raiser rides the flush (1341)");
    assert!(inbox.try_recv().is_err(), "one estate stores once");
}

/// **The pin's dequeue gate, second question** (1376-1382): the requester who
/// lost the estate's rights while the request waited. The pin sends
/// `Method EstateAccess Failed, you don't have permissions` and then the same
/// `continue` — the alert is the only observable the recheck has, and it is sent
/// before the lists are touched, so the list the request named is untouched and
/// no reply is queued.
#[test]
fn a_queued_delta_from_a_requester_who_lost_the_rights_alerts_and_discards() {
    let door = Door::new(&[OWNER]);
    let spy = SpyDoor::new(true, Some(RECHECK_ALERT));
    install_spy(&door.frame, &spy);

    let (verdict, queued, estate) =
        door.run(OWNER, experience_estate(), &key_send(true, false, ADDED));
    let (alerts, replies) = feed_parts(&queued);
    assert_eq!(
        alerts,
        vec![RECHECK_ALERT.to_owned()],
        "1380, byte for byte"
    );
    assert!(
        replies.is_empty(),
        "the `continue` at 1382 reaches no flush, so no `setexperience` is queued"
    );
    assert!(!any_branch_ran(&verdict), "no branch ran");
    assert!(
        estate.key_experiences.is_empty(),
        "the recheck precedes the three loops (1376 against 1407)"
    );
    assert_eq!(
        spy.settled(),
        1,
        "the discarded request gives its place back"
    );
}

/// **The recheck is asked only where the gate raised nothing**, and that
/// condition is Ferroan's and not the pin's. The region's staff gate runs the
/// same recheck at ingress and builds the same sentence into the send's `alert`
/// (`StaffGate::estate_experience_delta`, 1380), so a request that arrives
/// carrying an alert has already been refused once; asking again would put the
/// sentence on the viewer's feed twice where the pin sends it once.
#[test]
fn the_frame_asks_the_rights_only_where_the_gate_raised_no_alert() {
    let door = Door::new(&[OWNER]);
    let spy = SpyDoor::new(true, Some(DOOR_SENTENCE));
    install_spy(&door.frame, &spy);

    // The shape the gate actually builds on a refusal: the alert and nothing
    // else (`StaffGate::estate_experience_delta` returns before it reads any of
    // the six bits when the recheck fails), so the request carries no branch and
    // the frame's own recheck has nothing to add to it.
    let refused = EstateExperienceDeltaSend {
        alert: Some(RECHECK_ALERT.to_owned()),
        ..Default::default()
    };
    let (verdict, queued, estate) = door.run(OWNER, experience_estate(), &refused);
    let (alerts, replies) = feed_parts(&queued);
    assert_eq!(
        alerts,
        vec![RECHECK_ALERT.to_owned()],
        "the gate's alert, and not the door's third sentence beside it"
    );
    assert_eq!(
        spy.asked_rights(),
        0,
        "the frame does not ask where the payload already carries an alert"
    );
    assert!(replies.is_empty(), "no branch ran, so no reply is owed");
    assert!(
        !any_branch_ran(&verdict) && estate.key_experiences.is_empty(),
        "an alert-only send changes no list, as the gate's own refusal does"
    );
    assert_eq!(spy.settled(), 1, "and it gives its place back");
}

/// **The place comes back on the path that runs**, which is the half of the
/// bound a discard cannot witness: the frame's arm releases it after the
/// branches and the reply, and a region that spent a place per posted request
/// would otherwise run out of them on ordinary traffic.
#[test]
fn a_request_that_passes_the_gate_still_gives_its_place_back() {
    let door = Door::new(&[OWNER]);
    let spy = SpyDoor::new(true, None);
    install_spy(&door.frame, &spy);

    let (verdict, queued, estate) =
        door.run(OWNER, experience_estate(), &key_send(true, false, ADDED));
    let (alerts, replies) = feed_parts(&queued);
    assert!(alerts.is_empty(), "the key add raises nothing (1407-1438)");
    assert_eq!(replies.len(), 1, "the flush's one `setexperience`");
    assert!(verdict.key_add, "1419: the fan-out loop would run");
    assert_eq!(estate.key_experiences, vec![ADDED], "the branch committed");
    assert_eq!(
        spy.asked_rights(),
        1,
        "the recheck is asked where the gate raised nothing, and answers none"
    );
    assert_eq!(
        spy.settled(),
        1,
        "every path out of the arm gives the place back"
    );
}

/// **The administrator flag is re-read at consumption** (Q720's third fix). The
/// fan-out facts the gate built where the packet was answered carry `is_admin`,
/// the verdict copies them and the region's worker filters every estate it walks
/// with the copy — `estate_fanout.rs`'s `walk_eligible`, which is 1400's
/// `if (!isadmin && !estateSettings.IsEstateManagerOrOwner(agentID)) continue;`.
/// The pin does not carry an ingress flag into its walk: it reads the flag at its
/// dequeue (1376) and filters with the value it read there. So a requester who
/// lost the flag inside the idle interval but still manages this estate — the
/// recheck at 1376–1382 passes on `IsEstateManager` — stops walking as an
/// administrator, and without the re-read it edits other estates of the owner's
/// it does not manage.
#[test]
fn a_demoted_requester_stops_walking_as_an_administrator() {
    let door = Door::new(&[OWNER]);
    let spy = SpyDoor::new(true, None);
    install_spy(&door.frame, &spy);
    // The recheck answers yes — `SpyDoor` carries no alert — and 1376 answers no.
    spy.demote();

    let send = EstateExperienceDeltaSend {
        fan_out: Some(crate::estate::EstateFanOut {
            agent: OWNER,
            target: ADDED,
            // What the gate computed at ingress, before the demotion.
            is_admin: true,
            manager_add: false,
            manager_remove: false,
        }),
        ..key_send(true, false, ADDED)
    };
    let (verdict, _, _) = door.run(OWNER, experience_estate(), &send);
    assert!(verdict.key_add, "the recheck passed, so the branch ran");
    let facts = verdict.fan_out.expect("the request carried the two bits");
    assert!(
        !facts.is_admin,
        "1376 re-read at consumption, and 1400's filter reads it off the verdict"
    );
    assert_eq!(
        spy.asked_admin(),
        1,
        "asked once, where the verdict is built and not where the packet arrived"
    );
}

/// The complement, without which the re-read above could be a blanket `false`:
/// a requester who still holds the flag keeps it, and the walk stays owner-wide.
#[test]
fn an_administrator_keeps_the_flag_the_walk_filters_with() {
    let door = Door::new(&[OWNER]);
    let spy = SpyDoor::new(true, None);
    install_spy(&door.frame, &spy);

    let send = EstateExperienceDeltaSend {
        fan_out: Some(crate::estate::EstateFanOut {
            agent: OWNER,
            target: ADDED,
            is_admin: true,
            manager_add: false,
            manager_remove: false,
        }),
        ..key_send(true, false, ADDED)
    };
    let (verdict, _, _) = door.run(OWNER, experience_estate(), &send);
    assert!(verdict.key_add, "the branch ran");
    assert!(
        verdict
            .fan_out
            .expect("the request carried the two bits")
            .is_admin,
        "1376 answered yes at consumption, as it did at ingress"
    );
    assert_eq!(spy.asked_admin(), 1, "and it was the frame that asked");
}

/// A frame with **no door installed** asks nobody and keeps the flag the gate
/// computed, which is the pre-Q720 shape `EstateExperienceDoor`'s own document
/// names: the bare scene's branch tests and the recorded-row replay run without a
/// door, and a re-read that defaulted to `false` there would narrow every
/// owner-wide row's walk against the recording.
#[test]
fn a_frame_with_no_door_keeps_the_ingress_administrator_flag() {
    let mut scene = experience_scene();
    let send = EstateExperienceDeltaSend {
        fan_out: Some(crate::estate::EstateFanOut {
            agent: OWNER,
            target: ADDED,
            is_admin: true,
            manager_add: false,
            manager_remove: false,
        }),
        ..key_send(true, false, ADDED)
    };
    let verdict = scene.estate_experience_delta(OWNER, CIRCUIT, &send);
    assert!(verdict.key_add, "the branch ran");
    assert!(
        verdict
            .fan_out
            .expect("the request carried the two bits")
            .is_admin,
        "nothing re-read it, so the ingress flag stands"
    );
}

/// One bracketed field of a recorded result: the entries between `[` and the
/// field's closing `]`, or nothing when it is empty. No recorded entry carries a
/// `]` - the two sentences the branches raise and the recheck's have none, and
/// neither does an id.
fn bracketed(field: &str, result: &str, line: &str) -> Vec<String> {
    let open = format!("{field}=[");
    let start = result
        .find(&open)
        .unwrap_or_else(|| panic!("{line}: the result carries no {field} field"))
        + open.len();
    let end = start
        + result[start..]
            .find(']')
            .unwrap_or_else(|| panic!("{line}: the {field} bracket never closes"));
    let body = &result[start..end];
    if body.is_empty() {
        Vec::new()
    } else {
        body.split('|').map(str::to_owned).collect()
    }
}

/// One space-separated `key=value` field of a recorded row or list entry, which
/// is how every run the oracle writes is spelled: a dashed uuid, or
/// `base=<12 hex>,count=<n>`. Neither carries a space, so the field after the
/// marker is the whole value.
fn token<'a>(fields: &'a [&'a str], prefix: &str, line: &str) -> &'a str {
    fields
        .iter()
        .copied()
        .find_map(|field| field.strip_prefix(prefix))
        .unwrap_or_else(|| panic!("{line}: the row names no {prefix}"))
}

/// One recorded run, in either of the two forms the oracle writes it: the
/// `base=`/`count=` pair `AccessListText` uses above four entries, and the
/// comma-separated dashed uuids it uses at four and below - an empty list is the
/// empty string, which is `string.Join` over nothing.
fn recorded_run(value: &str, line: &str) -> Vec<Uuid> {
    if value.is_empty() {
        return Vec::new();
    }
    let Some(rest) = value.strip_prefix("base=") else {
        return value
            .split(',')
            .map(|id| {
                Uuid::parse_str(id).unwrap_or_else(|error| panic!("{line}: {error} in {value}"))
            })
            .collect();
    };
    let (base, count) = rest
        .split_once(",count=")
        .unwrap_or_else(|| panic!("{line}: the base form in {value}"));
    let base =
        u128::from_str_radix(base, 16).unwrap_or_else(|error| panic!("{line}: {error} in {value}"));
    let count: usize = count
        .parse()
        .unwrap_or_else(|error| panic!("{line}: {error} in {value}"));
    (0..count)
        .map(|index| Uuid::from_u128(base + index as u128))
        .collect()
}

/// Every recorded `experience` row replayed through the request door: the alerts
/// the branch raised, the one `setexperience` packet's three runs, the three live
/// lists and this estate's stored entry, each compared against the recording and
/// not against Ferroan's own encoder. One frame and four viewers for all of
/// them, the model reinstalled per row, because the door is the only place an
/// alert can be seen.
///
/// Three rows do not compare. The two `enforce` rows the outer gate dropped
/// before the handler ran (`gate=false`, no fields at all), and the one
/// `bypass nil-actor-adds-key` row, where the region's gate answers the pin's
/// alert and routes no branch, so the door has nothing to run: `ferroan-region`
/// replays that row against the alert itself. The 35 left commit against a scene
/// seeded the way the oracle seeded its world.
///
/// The fan-out rows' walked estates are not this frame's: the frame runs no walk,
/// the region's fan-out worker does, and the stored entries the pin's flush
/// wrote for estates 1 and 2 are counted here and compared there.
#[test]
fn the_recorded_experience_rows_replay_through_the_request_door() {
    // Held for the whole test: the six full-list rows each refuse, and a cap
    // test's delta moving by two is what Q620's fixture caught.
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        include_str!("../../../../../fixtures/estate-delta/revision.txt").trim(),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
    );
    let text = include_str!("../../../../../fixtures/estate-delta/cases.txt");

    fn id(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap()
    }

    let owner = id("00000000-0000-0000-0000-00000000002a");
    let manager = id("00000000-0000-0000-0000-00000000002b");
    let stranger = id("00000000-0000-0000-0000-00000000002c");
    let added = id("00000000-0000-0000-0000-00000000002d");
    let invoice = id("00000000-0000-0000-0000-000000000077");
    // The four actors the replayed rows reach the frame as, the zero id among
    // them: the pin's nil actor is a client like any other with `AgentId` at
    // UUID.Zero, and `nomodule nil-actor-adds-key` (502) records its reply on its
    // own feed. The enforce world's stranger and nil rows are the outer gate's
    // drops and the bypass world's nil row is answered by the gate's alert, so
    // those two never reach a viewer.
    let door = Door::new(&[owner, manager, stranger, Uuid::nil()]);

    let mut replayed = 0;
    let mut skipped_gate = 0;
    let mut refused = 0;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("experience ") else {
            continue;
        };
        let (head, result) = rest
            .split_once(" -> ")
            .unwrap_or_else(|| panic!("{line} carries no result"));
        let fields: Vec<&str> = head.split(' ').collect();
        assert_eq!(
            fields.len(),
            9,
            "{line}: the world, the case name and seven fields"
        );
        let world = fields[0];
        assert!(
            matches!(world, "enforce" | "bypass" | "nomodule"),
            "{line}: the permissions world"
        );
        let bits: i32 = token(&fields, "bits=", line).parse().unwrap();
        let actor_word = token(&fields, "actor=", line);
        let actor = match actor_word {
            "owner" => owner,
            "manager" => manager,
            "stranger" => stranger,
            "nil" => Uuid::nil(),
            other => panic!("{line}: the row names no actor {other}"),
        };
        let target = match token(&fields, "user=", line) {
            "added" => added,
            "manager" => manager,
            "stranger" => stranger,
            "owner" => owner,
            "zero" => Uuid::nil(),
            "seeded-experience-next" => seeded_experience(7),
            "seeded-experience-first" => seeded_experience(0),
            other => panic!("{line}: the row names no target {other}"),
        };
        let seed = |word: &str| -> Vec<Uuid> {
            match word {
                "none" => Vec::new(),
                "stranger" => vec![stranger],
                "7" => experience_run(DELTA_SEED, 7),
                "8" => experience_run(DELTA_SEED, 8),
                other => panic!("{line}: the row names no experience seed {other}"),
            }
        };
        let seed_allowed = seed(token(&fields, "seed_allowed=", line));
        let seed_key = seed(token(&fields, "seed_key=", line));
        let seed_blocked = seed(token(&fields, "seed_blocked=", line));
        let estates = token(&fields, "estates=", line);
        assert!(
            matches!(estates, "none" | "two" | "seeded" | "full" | "mixed"),
            "{line}: the row names no estate seed {estates}"
        );

        if result.starts_with("gate=false") {
            // The outer gate refused: the handler never ran, the frame is never
            // asked, and the row carries no fields at all.
            skipped_gate += 1;
            continue;
        }
        if world == "bypass" && actor_word == "nil" {
            // The bypass world's outer gate answers true for nil, and the
            // handler's recheck (1376-1382) then refuses it: the alert and the
            // `continue`, no branch run. The door is past that recheck, so it
            // is never asked - `ferroan-region`'s replay of this row is what
            // compares the alert.
            refused += 1;
            continue;
        }

        // The alerts, transcribed from the pin's own rule and not from the
        // recording: each add branch tests its own list's count against 8
        // (1409, 1462, 1518) and, when the list is full, sends its sentence
        // unless `sentAllowedFull` (1323) is already set - one flag for all
        // three, in the branch order 1407, 1460, 1516. The key branch's sentence
        // is the allowed list's (TB459).
        let mut expected_alerts: Vec<String> = Vec::new();
        let mut sent_full = false;
        for (bit, count, sentence) in [
            (KEY_ADD, seed_key.len(), ALLOWED_FULL_SENTENCE),
            (ALLOWED_ADD, seed_allowed.len(), ALLOWED_FULL_SENTENCE),
            (BLOCKED_ADD, seed_blocked.len(), BLOCKED_FULL_SENTENCE),
        ] {
            if bits & bit != 0 && count >= ESTATE_EXPERIENCE_LIMIT && !sent_full {
                sent_full = true;
                expected_alerts.push(sentence.to_owned());
            }
        }
        let recorded_alerts = bracketed("alerts", result, line);
        assert_eq!(
            recorded_alerts, expected_alerts,
            "{line}: the recording's alerts against the rule 1411/1414, 1464/1467 and 1520/1523"
        );

        // The three lists after the flush, in the result's own trailing fields -
        // the last three `allowed=`/`key=`/`blocked=` on the line and not the
        // ones inside the two brackets above.
        let after_lists = result
            .rsplit_once(" blocked=")
            .unwrap_or_else(|| panic!("{line}: the result carries no blocked field"));
        let blocked_recorded = recorded_run(after_lists.1, line);
        let before_key = after_lists
            .0
            .rsplit_once(" key=")
            .unwrap_or_else(|| panic!("{line}: the result carries no key field"));
        let key_recorded = recorded_run(before_key.1, line);
        let allowed_recorded = recorded_run(
            before_key
                .0
                .rsplit_once(" allowed=")
                .unwrap_or_else(|| panic!("{line}: the result carries no allowed field"))
                .1,
            line,
        );

        // The delta the gate would have routed for these bits. The fan-out facts
        // are the region's, so the payload carries none: the frame runs no walk
        // and the verdict's `fan_out` is the gate's to fill.
        let need_reply = bits & NO_REPLY == 0;
        let payload = |add: i32, remove: i32| -> Option<EstateExperienceListDelta> {
            (bits & (add | remove) != 0).then_some(EstateExperienceListDelta {
                invoice,
                target,
                add: bits & add != 0,
                remove: bits & remove != 0,
                need_reply,
            })
        };
        let send = EstateExperienceDeltaSend {
            alert: None,
            key: payload(KEY_ADD, KEY_REMOVE),
            allowed: payload(ALLOWED_ADD, ALLOWED_REMOVE),
            blocked: payload(BLOCKED_ADD, BLOCKED_REMOVE),
            fan_out: None,
        };

        let mut estate = experience_estate();
        estate.allowed_experiences = seed_allowed.clone();
        estate.key_experiences = seed_key.clone();
        estate.blocked_experiences = seed_blocked.clone();
        let (verdict, queued, model) = door.run(actor, estate, &send);

        // What the three branches committed, against the row's own three runs -
        // read off the live model and not off the packet alone, so a branch that
        // moved the right list into the wrong run reddens here and there.
        assert_eq!(
            model.allowed_experiences, allowed_recorded,
            "{line}: the allowed list"
        );
        assert_eq!(
            model.key_experiences, key_recorded,
            "{line}: the trusted list"
        );
        assert_eq!(
            model.blocked_experiences, blocked_recorded,
            "{line}: the blocked list"
        );
        assert_eq!(verdict.estate_id, 0, "{line}: 1372");
        assert_eq!(verdict.owner, owner, "{line}: 1387");
        // Which branches ran: each flag is the pin's per-estate loop's own
        // precondition (1419, 1442, 1472, 1495, 1528, 1551), and the six
        // together are its `changed` entry.
        let ran = any_branch_ran(&verdict);
        assert_eq!(
            verdict.key_add,
            bits & KEY_ADD != 0 && seed_key.len() < ESTATE_EXPERIENCE_LIMIT,
            "{line}: the key add's loop precondition"
        );
        assert_eq!(
            verdict.key_remove,
            bits & KEY_REMOVE != 0,
            "{line}: the key remove has no cap"
        );
        assert_eq!(
            verdict.allowed_add,
            bits & ALLOWED_ADD != 0 && seed_allowed.len() < ESTATE_EXPERIENCE_LIMIT,
            "{line}: the allowed add's loop precondition"
        );
        assert_eq!(
            verdict.allowed_remove,
            bits & ALLOWED_REMOVE != 0,
            "{line}: the allowed remove has no cap"
        );
        assert_eq!(
            verdict.blocked_add,
            bits & BLOCKED_ADD != 0 && seed_blocked.len() < ESTATE_EXPERIENCE_LIMIT,
            "{line}: the blocked add's loop precondition"
        );
        assert_eq!(
            verdict.blocked_remove,
            bits & BLOCKED_REMOVE != 0,
            "{line}: the blocked remove has no cap"
        );

        // The alerts and the reply on the actor's own feed: the sentences the
        // rule above transcribed, then the flush's one `setexperience` carrying
        // all three lists, or none at all when a branch refused or bit 1024 was
        // set (1435, 1456, 1488, 1509, 1544, 1565).
        let (alerts, replies) = feed_parts(&queued);
        assert_eq!(alerts, recorded_alerts, "{line}: the alerts the frame sent");
        let lists_recorded = bracketed("lists", result, line);
        assert_eq!(
            replies.len(),
            lists_recorded.len(),
            "{line}: the reply count against the recording, the dictionary holding one client and one invoice (1319, 1435)"
        );
        for (reply, entry) in replies.iter().zip(&lists_recorded) {
            let entry_fields: Vec<&str> = entry.split(' ').collect();
            assert_eq!(
                token(&entry_fields, "invoice=", line),
                invoice.to_string(),
                "{line}: the invoice"
            );
            assert_eq!(
                token(&entry_fields, "estate=", line),
                "0",
                "{line}: the oracle scene's estate id"
            );
            assert_eq!(
                recorded_run(token(&entry_fields, "blocked=", line), line),
                blocked_recorded,
                "{line}: the entry's blocked run"
            );
            assert_eq!(
                recorded_run(token(&entry_fields, "key=", line), line),
                key_recorded,
                "{line}: the entry's trusted run"
            );
            assert_eq!(
                recorded_run(token(&entry_fields, "allowed=", line), line),
                allowed_recorded,
                "{line}: the entry's allowed run"
            );
            assert_eq!(
                reply.blocked,
                run_bytes(&blocked_recorded),
                "{line}: the packet's blocked run"
            );
            assert_eq!(
                reply.key,
                run_bytes(&key_recorded),
                "{line}: the packet's trusted run"
            );
            assert_eq!(
                reply.allowed,
                run_bytes(&allowed_recorded),
                "{line}: the packet's allowed run"
            );
        }

        // The pin's `changed` entry (1433, 1454, 1486, 1507, 1542, 1563) and its
        // flush's store (1339): this estate's stored row stands or falls with the
        // six flags. The frame has no estate base installed, so it admits nothing
        // and the comparison is the count the recording's own `estate=0` entry
        // makes; the walked estates' rows belong to the region's fan-out worker
        // and are counted there.
        let stored = bracketed("stored", result, line);
        let this_estate: Vec<&String> = stored
            .iter()
            .filter(|entry| entry.starts_with("estate=0 "))
            .collect();
        assert_eq!(
            this_estate.len(),
            usize::from(ran),
            "{line}: this estate's stored row against the six flags"
        );
        if let Some(entry) = this_estate.first() {
            let entry_fields: Vec<&str> = entry.split(' ').collect();
            assert_eq!(
                recorded_run(token(&entry_fields, "allowed=", line), line),
                allowed_recorded,
                "{line}: the stored allowed run"
            );
            assert_eq!(
                recorded_run(token(&entry_fields, "key=", line), line),
                key_recorded,
                "{line}: the stored trusted run"
            );
            assert_eq!(
                recorded_run(token(&entry_fields, "blocked=", line), line),
                blocked_recorded,
                "{line}: the stored blocked run"
            );
        }
        replayed += 1;
    }
    // The fixture's experience rows: thirty-eight cases in three worlds, less the
    // two the outer gate dropped and the one the handler's recheck refused.
    assert_eq!(
        replayed + skipped_gate + refused,
        38,
        "the fixture's experience rows"
    );
    assert_eq!(skipped_gate, 2, "the enforce world's two outer drops");
    assert_eq!(refused, 1, "the bypass world's nil-actor row");
    assert_eq!(replayed, 35, "the rows the frame replays");
}
