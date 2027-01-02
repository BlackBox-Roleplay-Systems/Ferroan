// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q658b's (P5.9b) set-home request through the frame's own dispatch:
//! `Inbound::SetHome`, the post the region's `SceneCall` arm queues for packet
//! 324 (`SetStartLocationRequest Low`), onto a scene carrying a parcel cover
//! and an opened viewer, with the alerts read back off the viewer's feed and
//! the admitted job read back off the queue handle the frame thread would hand
//! the region's set-home worker.
//!
//! `parcels::set_home`'s tests carry the decision and the seventeen outcomes
//! `fixtures/set-home/observations.json` recorded at the pin, and
//! `region::set_home_drive`'s carry the worker's half and its composition;
//! neither reaches the wiring between them — the 255.5 substitution at the
//! presence the scene holds and not at none, the two parcel reads that refuse
//! before the queue is touched, the telehub test and the install that fills
//! the field it reads, the reservation and its two queue-send arms — so this
//! does.
//!
//! The scene is the hand-built one the object tests build on, with its queue
//! receiver held by the test: keeping it is the admitted case, filling it
//! without reading is the full one, and dropping it is the closed one. That is
//! the whole of the region's worker as far as these guards care, and it needs
//! no runtime, because every answer is read with `try_recv`. A scene is
//! therefore drained exactly once, and [`drain`] says so rather than reporting
//! an empty queue for a handle already taken.
//!
//! One test runs on a real [`TerrainFrame`] instead, because the telehub's
//! install path has no hand-built entry point: a setter posts to the frame
//! thread and only the frame's answer arm writes the field.

use super::*;

use crate::avatars::AvatarPacket;
use crate::parcels::set_home::{SET_HOME_FAILED, START_LOCATION_SENTRY};
use crate::set_home::{SetHomeInbox, SetHomeJob};
use tokio::sync::mpsc::error::TryRecvError;

const AGENT: u128 = 0x6581;
const OWNER: u128 = 0x6582;
const TELEHUB: u128 = 0x6583;
/// A uuid the object store holds nothing for.
const LOST: u128 = 0x6584;
/// The region's own id, which `LandObject.RegionUUID` (`LandObject.cs`
/// 136-139) answers and the write at 2684 names as the home. Both scene
/// builders start on the nil uuid, so a test installs one and the job's region
/// is read against it rather than against the field it was copied from.
const REGION: u128 = 0x6585;
/// A group the region's parcel is tagged to without being deeded to: the
/// shape the fixture's `allow-group-power` case builds, where `GroupID` is
/// set and `IsGroupOwned` stays false.
const TAGGED: u128 = 0x6586;
/// Inside the 256 m cover, so `at_metres` answers the one parcel.
const AT: [f32; 3] = [128.0, 128.0, 22.0];
/// Beyond the cover, so `at_metres` answers nothing and 2649's second null.
const OFF: [f32; 3] = [1000.0, 1000.0, 22.0];
const LOOK: [f32; 3] = [64.0, 72.0, 1.57];
/// Where the agent stands, which is what the two sentinel axes are replaced
/// with (`LLClientView.cs` 9583, 9587), and where the telehub group's root
/// stands.
const STANDING: [f32; 3] = [100.0, 200.0, 22.0];

/// The refusal counter is process-global and monotonic, so the three tests
/// that read it take this lock in turn, as the script-rez bound test does,
/// and each compares a **delta** and not the count: the cap test below raises
/// it by one, and libtest does not order the three, so an absolute zero would
/// pass or fail on which ran first. The lock is what keeps the cap test from
/// raising it between one test's capture and its own assertion.
static SET_HOME_METRICS: Mutex<()> = Mutex::new(());

/// `ferroan_limit_hits_total{limit="<id>",action="refuse"}`.
fn refusals(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    for line in ferroan_diag::metrics().lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            return rest.parse().expect("the counter is a number");
        }
    }
    0
}

/// The plain alerts a viewer's feed carries since the last read. Every
/// set-home answer is one (`AvatarPacket::AgentAlert`), so anything else on
/// the feed is a packet this handler has no business sending.
fn alerts(feed: &crate::terse::ViewerFeed) -> Vec<String> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .map(|packet| match packet {
            AvatarPacket::AgentAlert(text) => text,
            _ => panic!("a set-home answer is a plain alert and nothing else"),
        })
        .collect()
}

/// The region's one parcel and its own id, as a live region holds them.
fn carry_the_parcels(scene: &mut Scene) {
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(
        Uuid::from_u128(OWNER),
        0,
    )));
    scene.im_region_id = Uuid::from_u128(REGION);
}

/// The region's one parcel swapped for a copy tagged to `group` but not
/// deeded to it: `group_owned` stays false while `group` is non-nil, the shape
/// the store loads `OwnerUUID` and `GroupUUID` separately (`parcels.rs` 1892
/// and 1898) and the fixture's `allow-group-power` case builds.
fn carry_the_tagged_parcel(scene: &mut Scene, group: Uuid) {
    let map = crate::parcels::test_parcel_cover(Uuid::from_u128(OWNER), 0);
    let mut parcel = map.parcels()[0].clone();
    parcel.group = group;
    let mut tagged = map
        .replaced(parcel.local_id, parcel)
        .expect("the seeded parcel");
    tagged.update_geometry(None);
    scene.parcels = Some(Arc::new(tagged));
}

/// Open the agent's viewer and clear whatever the attach queued, so the alerts
/// read back are the request's own.
fn open_agent(scene: &mut Scene) -> Arc<crate::terse::ViewerFeed> {
    let (feed, _) = open_viewer_flags(scene, Uuid::from_u128(AGENT), true, 1 << 7);
    feed.take_avatar_packets(usize::MAX);
    feed
}

/// Seat the agent, so `TryGetScenePresence` (9579) answers true for it.
fn seat_the_agent(scene: &mut Scene) {
    scene.presences.insert(
        Uuid::from_u128(AGENT),
        Avatar::new(Uuid::from_u128(AGENT), pose_at(STANDING), false, serials()),
    );
}

/// A scene carrying the region's one parcel, the region's own id, an opened
/// viewer and the queue the frame thread admits into.
fn set_home_scene() -> (Scene, Arc<crate::terse::ViewerFeed>) {
    let mut scene = bare_scene();
    carry_the_parcels(&mut scene);
    let feed = open_agent(&mut scene);
    (scene, feed)
}

/// One request through the frame loop's own dispatcher, the way
/// `TerrainFrame::set_home`'s inbound post drives it (frame/inbound.rs 1061).
fn request(scene: &mut Scene, position: [f32; 3]) {
    apply(
        Inbound::SetHome {
            agent: Uuid::from_u128(AGENT),
            position,
            look_at: LOOK,
        },
        scene,
    );
}

/// The queue drained the way the region's worker drains it: an inbox over the
/// handle the scene holds, so each job it takes frees its slot as the worker's
/// receipt does.
fn drain(scene: &mut Scene) -> Vec<SetHomeJob> {
    let Some(receiver) = scene._set_home_hold.take() else {
        panic!("this scene's queue handle was already taken");
    };
    let mut inbox = SetHomeInbox::new(receiver, Arc::clone(&scene.set_home_waiting));
    let mut jobs = Vec::new();
    loop {
        match inbox.try_recv() {
            Ok(job) => jobs.push(job),
            Err(TryRecvError::Empty) => return jobs,
            Err(TryRecvError::Disconnected) => panic!("the queue closed under the drain"),
        }
    }
}

/// The one admitted job and nothing else, with the viewer's feed named in the
/// failure so a request the frame refused says what it was answered.
fn one_job(scene: &mut Scene, feed: &crate::terse::ViewerFeed) -> SetHomeJob {
    let mut jobs = drain(scene);
    assert_eq!(
        jobs.len(),
        1,
        "exactly one request was admitted; the viewer was answered {}",
        alerts(feed).join(" ")
    );
    jobs.pop().expect("the job")
}

/// 2649's first null: a region holding no land list at all answers nothing,
/// the request's own position included, and 2652 speaks the bare failure. The
/// reservation is taken after every read that can refuse, so the refusal
/// spends no slot and reports no bound — the pin turns this request away
/// without a queue to bound.
#[test]
fn a_scene_with_no_parcel_map_answers_the_bare_failure() {
    let _guard = SET_HOME_METRICS.lock().unwrap();
    let before = refusals(REGION_SET_HOME_JOBS);
    let (mut scene, feed) = set_home_scene();
    scene.parcels = None;

    request(&mut scene, AT);

    assert_eq!(alerts(&feed), [SET_HOME_FAILED]);
    assert!(
        drain(&mut scene).is_empty(),
        "a refused request must not reach the worker"
    );
    assert_eq!(
        scene.set_home_waiting.load(Ordering::Acquire),
        0,
        "a refusal spends no slot"
    );
    assert_eq!(
        refusals(REGION_SET_HOME_JOBS),
        before,
        "the pin's own refusal is not a Ferroan bound"
    );
}

/// 2649's second null: the position is beyond the region, so the map's own
/// lookup answers nothing. Same refusal, same string, same untouched slot.
#[test]
fn a_position_the_map_holds_no_parcel_for_answers_the_bare_failure() {
    let _guard = SET_HOME_METRICS.lock().unwrap();
    let before = refusals(REGION_SET_HOME_JOBS);
    let (mut scene, feed) = set_home_scene();

    request(&mut scene, OFF);

    assert_eq!(alerts(&feed), [SET_HOME_FAILED]);
    assert!(drain(&mut scene).is_empty());
    assert_eq!(scene.set_home_waiting.load(Ordering::Acquire), 0);
    assert_eq!(
        refusals(REGION_SET_HOME_JOBS),
        before,
        "the pin's own refusal is not a Ferroan bound"
    );
}

/// An admitted request: nothing is answered until the worker runs, and the job
/// carries what the frame read and froze. The parcel is the pin's 2669 owner
/// and 2657 group, read off the parcel the position named rather than off the
/// agent; the region is `LandObject.RegionUUID`'s; and the position and the
/// look-at are the packet's own, carried unchanged.
#[test]
fn an_admitted_request_queues_the_facts_the_frame_froze() {
    let (mut scene, feed) = set_home_scene();

    request(&mut scene, AT);

    assert!(
        alerts(&feed).is_empty(),
        "an admitted request is silent until the worker answers it"
    );
    let job = one_job(&mut scene, &feed);
    assert_eq!(job.agent, Uuid::from_u128(AGENT), "2664's actor");
    assert_eq!(job.land.owner, Uuid::from_u128(OWNER), "2669's owner");
    assert_eq!(
        job.land.group, None,
        "a parcel no group owns carries the pin's UUID.Zero (2657)"
    );
    assert_eq!(
        job.land.region,
        Uuid::from_u128(REGION),
        "LandObject.RegionUUID, not the parcel's own id"
    );
    assert!(
        !job.telehub_here,
        "no telehub is installed, which is the pin's IsNotZero refusal"
    );
    assert_eq!(job.position, AT, "2684's position");
    assert_eq!(job.look_at, LOOK, "2684's look-at");
    assert_eq!(
        scene.set_home_waiting.load(Ordering::Acquire),
        0,
        "the inbox freed the slot the job took"
    );
}

/// 2657 reads `land.LandData.GroupID` whether or not the parcel is deeded —
/// `GroupID` (`LandData.cs` 350) and `IsGroupOwned` (365) are separate fields —
/// and the fixture's `allow-group-power` case tags a parcel to a group with
/// `IsGroupOwned` left at its default false and the pin answers `Home position
/// set.` for a member holding 268435456. So the frame freezes a tagged
/// parcel's group whatever the deed flag says, and the worker's membership read
/// then has a group to ask about. The admitted test above reads the other
/// half: a nil group id — a parcel no group owns — still freezes `None`.
#[test]
fn a_group_tagged_parcel_freezes_its_group_whatever_the_deed_flag() {
    let (mut scene, feed) = set_home_scene();
    carry_the_tagged_parcel(&mut scene, Uuid::from_u128(TAGGED));

    request(&mut scene, AT);

    let job = one_job(&mut scene, &feed);
    assert_eq!(
        job.land.group,
        Some(Uuid::from_u128(TAGGED)),
        "2657 reads GroupID, not IsGroupOwned: a tagged parcel freezes its group"
    );
    assert_eq!(job.land.owner, Uuid::from_u128(OWNER), "2669's owner");
}

/// `LLClientView.HandleSetStartLocationRequest` (9570-9594) runs before the
/// handler and is the packet's own workaround for a viewer limitation: an axis
/// carrying [`START_LOCATION_SENTRY`] means "where I stand", so the pin
/// substitutes the presence's absolute position for that axis and leaves Z
/// alone. `substitute_start_location` is tested on its own in
/// `parcels::set_home`; what only the frame can witness is the presence it
/// reads — the one the scene holds, or the `None` it answers when it holds
/// none. Each half gets its own scene, because the queue is drained once.
#[test]
fn a_request_with_no_presence_keeps_the_packet_it_was_sent() {
    let (mut scene, feed) = set_home_scene();
    let sentinel = [START_LOCATION_SENTRY, START_LOCATION_SENTRY, 7.0];

    request(&mut scene, sentinel);

    // 9579 false: the sentinel survives and the request is admitted where it
    // asked, 255.5 m being inside the cover rather than past it.
    assert_eq!(one_job(&mut scene, &feed).position, sentinel);
}

/// The other half of the same substitution, on a scene that holds the
/// presence.
#[test]
fn a_sentinel_axis_takes_the_presence_the_scene_holds() {
    let (mut scene, feed) = set_home_scene();
    seat_the_agent(&mut scene);
    let sentinel = [START_LOCATION_SENTRY, START_LOCATION_SENTRY, 7.0];

    request(&mut scene, sentinel);

    let job = one_job(&mut scene, &feed);
    // 9579 true with both axes on the sentinel: 9583 and 9587 each fire, and
    // 9577's test is exact equality on the float, so Z rides through at 7.
    assert_eq!(job.position, [STANDING[0], STANDING[1], 7.0]);
    assert!(
        alerts(&feed).is_empty(),
        "the substitution changes where the job goes and not whether it is admitted"
    );
}

/// One telehub state: a scene whose object store holds the group at `TELEHUB`,
/// the installed uuid set to `telehub`, and the `telehub_here` the job froze.
fn telehub_at(telehub: u128) -> bool {
    let mut scene = object_scene(
        vec![cube(TELEHUB, STANDING)],
        crate::culling::settings(true, false, 5000.0, 32.0),
    );
    carry_the_parcels(&mut scene);
    scene.telehub_object = Uuid::from_u128(telehub);
    let feed = open_agent(&mut scene);

    request(&mut scene, AT);

    assert!(
        alerts(&feed).is_empty(),
        "the telehub state decides the group arm and not the admission"
    );
    one_job(&mut scene, &feed).telehub_here
}

/// 2659-2660 and 2673: the region's telehub group, and whether it stands on
/// the parcel the request named. The read is here and not in the worker, so a
/// telehub moved or deleted before the job runs cannot change what the viewer
/// is told about the request that was admitted. Three states of one installed
/// uuid: nothing installed, which is the pin's `IsNotZero` refusal; a uuid the
/// store holds nothing for, which is its null; and the group's own root, which
/// is the arm firing.
#[test]
fn the_telehub_test_reads_the_object_the_region_installed() {
    assert!(
        !telehub_at(Uuid::nil().as_u128()),
        "nothing installed is the pin's IsNotZero refusal"
    );
    assert!(
        !telehub_at(LOST),
        "a uuid the object store holds nothing for is its null"
    );
    assert!(
        telehub_at(TELEHUB),
        "the installed group's root stands at [100, 200], inside the cover's one parcel"
    );
}

/// The job the frame thread admits next, polled to a deadline the way
/// `frames_at_first_terse` waits for a terse update: the frame drains the
/// inbound on its own tick, so a single `try_recv` could read the queue before
/// the tick that fills it.
fn admitted(inbox: &mut SetHomeInbox) -> SetHomeJob {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match inbox.try_recv() {
            Ok(job) => return job,
            Err(TryRecvError::Empty) => {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the frame admitted no job"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(TryRecvError::Disconnected) => panic!("the queue closed under the test"),
        }
    }
}

/// The install the region's startup runs, end to end through the frame's own
/// two posts. `stage_estate` in `ferroan-region`'s startup calls
/// [`TerrainFrame::set_telehub_object`] once before logins, as it does the
/// water height; that queues `Request::TelehubObject`, whose answer arm writes
/// the scene's field; and [`TerrainFrame::set_home`] queues the
/// `Inbound::SetHome` whose handler freezes `telehub_here` from it. The tests
/// above write that field directly, so a setter that posted nothing or an
/// answer arm that wrote nothing would leave every one of them green while
/// `telehub_here` read false forever and the group allow at 2673 never fired.
/// This drives those two posts and reads back the job the worker would be
/// handed: the same request on the same scene answers no while nothing is
/// installed — the pin's `IsNotZero` refusal, 2659-2660 — and the installed
/// group's root inside the cover once it is. The startup's own call is not one
/// of them and stays unwitnessed: it lives in `ferroan-region`, and no test in
/// this crate reddens if `stage_estate` stops making it.
#[test]
fn the_frames_own_posts_install_the_telehub_the_job_reads() {
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .unwrap();
    let frame = TerrainFrame::with_object_settings(
        None,
        Some(crate::parcels::test_parcel_cover(Uuid::from_u128(OWNER), 0)),
        Arc::new(vec![cube(TELEHUB, STANDING)]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .unwrap();
    let (_local_id, _feed, _seeds) = attach(&frame, Uuid::from_u128(AGENT));
    let mut inbox = frame
        .set_home_inbox()
        .expect("the region takes the queue once");

    // Nothing installed yet: the scene opens on the nil uuid, which is the
    // state a region with no telehub row stays in.
    frame.set_home(Uuid::from_u128(AGENT), AT, LOOK).unwrap();
    assert!(
        !admitted(&mut inbox).telehub_here,
        "a frame that has installed no telehub answers the pin's refusal"
    );

    // The install itself, awaited the way the startup awaits it.
    frame
        .set_telehub_object(Uuid::from_u128(TELEHUB))
        .unwrap()
        .blocking_wait()
        .unwrap();

    frame.set_home(Uuid::from_u128(AGENT), AT, LOOK).unwrap();
    let job = admitted(&mut inbox);
    assert!(
        job.telehub_here,
        "the post reached the frame thread and the answer arm wrote the field"
    );
    assert_eq!(job.agent, Uuid::from_u128(AGENT), "the request's own actor");
    assert_eq!(job.position, AT, "and the packet's own position");
}

/// The queue's cap. `SET_HOME_JOBS` requests are in flight and the
/// seventeenth is refused with the string the pin answers when a request it
/// admitted cannot be honoured (2691), which is the one refusal in this
/// handler the pin never has to decide because it has no queue. The bound
/// counts jobs in flight and not jobs buffered, so the sixteen go in and stay,
/// and the refused one spends no slot.
#[test]
fn the_queue_caps_at_sixteen_jobs_and_reports_the_bound() {
    let _guard = SET_HOME_METRICS.lock().unwrap();
    let (mut scene, feed) = set_home_scene();
    let before = refusals(REGION_SET_HOME_JOBS);
    // The documented value, so moving the constant leaves this red rather
    // than green: `docs/limits/region.set-home-jobs.md` says 16 jobs, and the
    // fill loop and the readback below are both written against it.
    assert_eq!(SET_HOME_JOBS, 16);

    for _ in 0..SET_HOME_JOBS {
        request(&mut scene, AT);
    }
    assert_eq!(
        scene.set_home_waiting.load(Ordering::Acquire),
        SET_HOME_JOBS,
        "the sixteen are in flight"
    );
    assert!(
        alerts(&feed).is_empty(),
        "an admitted request is silent until the worker answers it"
    );

    // The seventeenth. The reservation refuses first, so the report is the
    // slot guard's and the viewer still hears the pin's own failure string.
    request(&mut scene, AT);
    assert_eq!(
        alerts(&feed),
        [SET_HOME_FAILED],
        "a refused request is answered and not left waiting"
    );
    assert_eq!(
        refusals(REGION_SET_HOME_JOBS),
        before + 1,
        "the bound reports"
    );
    assert_eq!(
        scene.set_home_waiting.load(Ordering::Acquire),
        SET_HOME_JOBS,
        "the refused request spends no slot"
    );

    assert_eq!(
        drain(&mut scene).len(),
        SET_HOME_JOBS,
        "the bound is jobs in flight, not jobs refused"
    );
    assert_eq!(
        scene.set_home_waiting.load(Ordering::Acquire),
        0,
        "draining frees every slot"
    );
}

/// A closed queue — the region's set-home worker gone — drops the admitted job
/// and logs its own line, and answers the viewer nothing: the bound above is
/// the one refusal this handler has that the pin never has, and a missing
/// worker is a deployment fault the frame cannot answer for. What it must not
/// do is hang, leak a slot, or invent an alert.
#[test]
fn a_closed_queue_drops_the_job_and_frees_the_slot() {
    let (mut scene, feed) = set_home_scene();
    scene._set_home_hold = None;

    request(&mut scene, AT);

    assert!(
        alerts(&feed).is_empty(),
        "a closed queue has no worker to answer through"
    );
    assert_eq!(
        scene.set_home_waiting.load(Ordering::Acquire),
        0,
        "the dropped job freed its slot"
    );
}
