// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate owner rezzes a default box, then moves, rotates and scales it.
//! An observer sees each result. The follow-up full update leaves the queue
//! before the move, so the move is an improved terse update.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use glam::Vec3;
use uuid::Uuid;

use super::{Harness, leave};
use crate::session::Session;
use crate::world::{self, SeenObject};

const STEP: Duration = Duration::from_millis(100);
pub(super) const PLACE: Vec3 = Vec3::new(128.0, 130.0, 22.0);
pub(super) const SCALE: Vec3 = Vec3::new(0.5, 0.5, 0.5);
/// `AddNewPrim` adds half of its hard-coded 0.5 m scale to `RayEnd.Z`.
pub(super) const PLACED: [f32; 3] = [128.0, 130.0, 22.25];
pub(super) const MOVED: [f32; 3] = [140.0, 130.0, 22.25];
const SCALED: [f32; 3] = [1.5, 0.5, 2.0];

pub async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut owner, _) = super::enter(http, harness, &harness.owner, "last").await?;
    let (mut other, _) = super::enter(http, harness, &harness.chat, "last").await?;
    let result = capture(&mut owner, &mut other).await;
    let owner_out = leave(harness, &mut owner, &harness.owner).await;
    let other_out = leave(harness, &mut other, &harness.chat).await;
    result.and(owner_out).and(other_out)?;
    Ok("edit-transform: move, rotate and scale\nlive: run passed".into())
}

async fn capture(owner: &mut Session, other: &mut Session) -> Result<(), String> {
    stand(owner).await?;
    stand(other).await?;
    let known = collect_known(owner, other).await?;
    let prim = world::box_at(owner.agent(), PLACE, SCALE);
    owner
        .send(&prim, true)
        .await
        .map_err(|error| error.to_string())?;
    let seen = wait_box(owner, other, &known).await?;
    // The rez follow-up is a full update. Drain it before the move.
    drain(owner, other, Duration::from_millis(500)).await?;
    let deselect = world::deselect_objects(owner.agent(), &[seen.local_id]);
    owner
        .send(&deselect, true)
        .await
        .map_err(|error| error.to_string())?;
    send_transform(
        owner,
        seen.local_id,
        world::UPDATE_POSITION,
        Vec3::from_array(MOVED),
    )
    .await?;
    wait_terse(owner, other, seen.local_id, MOVED).await?;
    let yaw_z = std::f32::consts::FRAC_PI_4.sin();
    send_transform(
        owner,
        seen.local_id,
        world::UPDATE_ROTATION,
        Vec3::new(0.0, 0.0, yaw_z),
    )
    .await?;
    let expected_w = (1.0 - yaw_z * yaw_z).sqrt();
    wait_full(owner, other, seen.full_id, |object| {
        near(object.scale, [0.5, 0.5, 0.5], 0.02)
            && near4(object.rotation, [0.0, 0.0, yaw_z, expected_w], 1.0e-5)
    })
    .await?;
    send_transform(
        owner,
        seen.local_id,
        world::UPDATE_SCALE,
        Vec3::from_array(SCALED),
    )
    .await?;
    wait_full(owner, other, seen.full_id, |object| {
        near(object.scale, SCALED, 0.02)
    })
    .await?;
    Ok(())
}

async fn send_transform(
    owner: &mut Session,
    local_id: u32,
    kind: u8,
    value: Vec3,
) -> Result<(), String> {
    let message = world::transform(owner.agent(), local_id, kind, value);
    owner
        .send(&message, true)
        .await
        .map_err(|error| error.to_string())
}

pub(super) async fn stand(session: &mut Session) -> Result<(), String> {
    let update = world::agent_update(
        session.agent(),
        Vec3::new(128.0, 128.0, 24.0),
        glam::Quat::IDENTITY,
        0,
    );
    session
        .send(&update, true)
        .await
        .map_err(|error| error.to_string())
}

/// Distinct prim UUIDs the one drain may retain, counted over its two circuits
/// together and not per circuit.
///
/// [`collect_known`] fills a single set from both sessions, so the bound is on
/// their union. That is the honest shape and not a looser one: the two circuits
/// are connected to the same region and are sent the same object list, so a prim
/// either saw alone still counts once and the union cannot exceed what the region
/// holds. Reading it as two sets of this size would double the memory the bound
/// buys and would still be counted against the same region cap.
///
/// The set is built entirely from what the region sends, so a bound on one
/// packet's inbox does not cap it: eight seconds of full updates accumulate.
/// The number is the region's own prim cap (`region.objects`, 100,000 prims),
/// so a set past it means the region sent more distinct prims than it is
/// allowed to hold, and the drain refuses rather than keeps growing.
pub(super) const KNOWN_PRIMS: u64 = 100_000;

/// Prim full ids already on the wire before `ObjectAdd`. The standard region
/// store is not empty, so the new box is the id that appears afterwards.
///
/// One implementation for every rez scenario, because the bound below is the
/// point: `rez-prim`, `rez-ray` and `physics-course` each used to keep their
/// own unbounded copy of this loop.
pub(super) async fn collect_known(
    owner: &mut Session,
    other: &mut Session,
) -> Result<BTreeSet<Uuid>, String> {
    let mut known = BTreeSet::new();
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut quiet = Instant::now();
    while Instant::now() < deadline {
        drive(owner, other).await?;
        let added = note_prims(owner, &mut known)? + note_prims(other, &mut known)?;
        if added > 0 {
            quiet = Instant::now();
        } else if quiet.elapsed() >= Duration::from_secs(2) {
            break;
        }
    }
    Ok(known)
}

fn note_prims(session: &mut Session, known: &mut BTreeSet<Uuid>) -> Result<usize, String> {
    let mut added = 0;
    while let Some(packet) = session.poll_inbox() {
        added += note_objects(known, &world::objects_in(&packet))?;
    }
    Ok(added)
}

/// Note every prim in `objects` the set does not already hold, refusing once it
/// reaches [`KNOWN_PRIMS`].
///
/// Split out from the drain so the bound is provable without a circuit, and so
/// every scenario that keeps such a set shares it: `rez-prim`, `rez-ray` and
/// `physics-course` each used to keep their own unbounded copy of this loop, and
/// the first-hour walk's [`super::first_hour::note_known`] is a fourth caller --
/// one bound on one quantity, reached from two scenarios, so a second id for the
/// same 100,000 prim UUIDs would only let the two drift apart.
pub(super) fn note_objects(
    known: &mut BTreeSet<Uuid>,
    objects: &[SeenObject],
) -> Result<usize, String> {
    let mut added = 0;
    for object in objects {
        if object.pcode != world::PCODE_PRIM || known.contains(&object.full_id) {
            continue;
        }
        // Checked before the insert, so the set never holds more than the bound
        // and the refusal leaves a readout under its own id.
        let held = u64::try_from(known.len()).unwrap_or(u64::MAX);
        if held >= KNOWN_PRIMS {
            ferroan_diag::refuse(
                ferroan_diag::BOT_KNOWN_PRIMS,
                ferroan_diag::Kind::Hard,
                KNOWN_PRIMS,
                held + 1,
                "bot",
            );
            return Err(format!(
                "the region sent more than {KNOWN_PRIMS} distinct prims across both circuits"
            ));
        }
        known.insert(object.full_id);
        added += 1;
    }
    Ok(added)
}

pub(super) async fn wait_box(
    owner: &mut Session,
    other: &mut Session,
    known: &BTreeSet<Uuid>,
) -> Result<SeenObject, String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut from_owner = None;
    let mut from_other = None;
    while Instant::now() < deadline {
        drive(owner, other).await?;
        consider(owner, known, &mut from_owner);
        consider(other, known, &mut from_other);
        if let (Some(left), Some(right)) = (from_owner, from_other)
            && left.full_id == right.full_id
        {
            return Ok(left);
        }
    }
    Err(format!(
        "the new box was not at {PLACED:?} scale 0.5 on both circuits"
    ))
}

fn consider(session: &mut Session, known: &BTreeSet<Uuid>, slot: &mut Option<SeenObject>) {
    while let Some(packet) = session.poll_inbox() {
        for object in world::objects_in(&packet) {
            if object.pcode != world::PCODE_PRIM || known.contains(&object.full_id) {
                continue;
            }
            if near(object.position, PLACED, 0.05) && near(object.scale, [0.5, 0.5, 0.5], 0.02) {
                *slot = Some(object);
            }
        }
    }
}

/// Waits for a terse update at `position` on both circuits and returns the
/// position each circuit actually received, so a trace records observed
/// packets rather than what was sent.
pub(super) async fn wait_terse(
    owner: &mut Session,
    other: &mut Session,
    local_id: u32,
    position: [f32; 3],
) -> Result<([f32; 3], [f32; 3]), String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut owner_at: Option<[f32; 3]> = None;
    let mut other_at: Option<[f32; 3]> = None;
    while Instant::now() < deadline {
        drive(owner, other).await?;
        if owner_at.is_none() {
            owner_at = terse_seen_at(owner, local_id, position);
        }
        if other_at.is_none() {
            other_at = terse_seen_at(other, local_id, position);
        }
        if let (Some(owner_at), Some(other_at)) = (owner_at, other_at) {
            return Ok((owner_at, other_at));
        }
    }
    Err(format!(
        "the moved box was not a terse update at {position:?} on both circuits; owner {}, observer {}",
        owner_at.is_some(),
        other_at.is_some()
    ))
}

/// The first terse of `local_id` at `position` the inbox carries, draining
/// it like the wait before this function did.
pub(super) fn terse_seen_at(
    session: &mut Session,
    local_id: u32,
    position: [f32; 3],
) -> Option<[f32; 3]> {
    let mut seen = None;
    while let Some(packet) = session.poll_inbox() {
        for (id, avatar, place) in world::terse_in(&packet) {
            if seen.is_none() && !avatar && id == local_id && near(place.to_array(), position, 0.05)
            {
                seen = Some(place.to_array());
            }
        }
    }
    seen
}

async fn wait_full(
    owner: &mut Session,
    other: &mut Session,
    full_id: Uuid,
    ready: impl Fn(&SeenObject) -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut owner_seen = false;
    let mut other_seen = false;
    while Instant::now() < deadline {
        drive(owner, other).await?;
        owner_seen |= full_at(owner, full_id, &ready);
        other_seen |= full_at(other, full_id, &ready);
        if owner_seen && other_seen {
            return Ok(());
        }
    }
    Err("the edited box was not a full update on both circuits".into())
}

fn full_at(session: &mut Session, full_id: Uuid, ready: &impl Fn(&SeenObject) -> bool) -> bool {
    let mut found = false;
    while let Some(packet) = session.poll_inbox() {
        for object in world::objects_in(&packet) {
            if object.full_id == full_id && ready(&object) {
                found = true;
            }
        }
    }
    found
}

pub(super) async fn drain(
    owner: &mut Session,
    other: &mut Session,
    span: Duration,
) -> Result<(), String> {
    let deadline = Instant::now() + span;
    while Instant::now() < deadline {
        drive(owner, other).await?;
        while owner.poll_inbox().is_some() {}
        while other.poll_inbox().is_some() {}
    }
    Ok(())
}

pub(super) async fn drive(owner: &mut Session, other: &mut Session) -> Result<(), String> {
    owner.drive(STEP).await.map_err(|error| error.to_string())?;
    other.drive(STEP).await.map_err(|error| error.to_string())
}

pub(super) fn near(left: [f32; 3], right: [f32; 3], epsilon: f32) -> bool {
    left.iter()
        .zip(right)
        .all(|(a, b)| (a - b).abs() <= epsilon)
}

fn near4(left: [f32; 4], right: [f32; 4], epsilon: f32) -> bool {
    left.iter()
        .zip(right)
        .all(|(a, b)| (a - b).abs() <= epsilon)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bound counts distinct prims, so the test fills the set to just under
    /// it and hands over prims the region has not sent before.
    fn held(count: u64) -> BTreeSet<Uuid> {
        (0..count)
            .map(|index| Uuid::from_u128(u128::from(index)))
            .collect()
    }

    fn fresh(index: u64) -> SeenObject {
        SeenObject {
            local_id: 0,
            full_id: Uuid::from_u128(u128::from(KNOWN_PRIMS) + u128::from(index)),
            position: [0.0; 3],
            scale: [0.0; 3],
            pcode: world::PCODE_PRIM,
            rotation: [0.0, 0.0, 0.0, 1.0],
        }
    }

    fn refusals() -> u64 {
        crate::scenario::limit_hits(ferroan_diag::BOT_KNOWN_PRIMS, "refuse")
    }

    fn bound() -> usize {
        usize::try_from(KNOWN_PRIMS).expect("the bound fits a usize")
    }

    /// The drain retains every distinct prim the two circuits send for eight
    /// seconds, and an inbox bound on one packet does not cap that. The bound is a
    /// count of prims and not of packets, so filling the shared set to it is not a
    /// refusal and a repeat is not counted twice, while one distinct prim past it
    /// is - and that leaves a readout under its own id and never grows the set.
    ///
    /// One test and not two, for the reason the pose sampler's own test gives: the
    /// counter is process-global and libtest runs a crate's tests on several
    /// threads, so two tests reading deltas of the same id would each measure the
    /// other's refusals inside their own bracket. That keeps two **readers** apart
    /// and not a reader from a driver, which is what `scenario::bound_guard` is
    /// for: two tests in `first_hour` drive this id's refusal without reading it,
    /// and either landing in this bracket reddens the delta below with a refusal it
    /// did not cause. Measured and not reasoned -- the guard's own note carries the
    /// figures.
    #[test]
    fn the_known_prim_drain_counts_prims_and_refuses_past_its_bound() {
        let _bound = crate::scenario::bound_guard();
        let mut known = held(KNOWN_PRIMS - 2);
        let before = refusals();

        // Two distinct prims among four packets fill the set to the bound.
        let batch = [fresh(0), fresh(0), fresh(1), fresh(1)];
        assert_eq!(
            note_objects(&mut known, &batch).expect("two distinct prims fill it"),
            2
        );
        assert_eq!(known.len(), bound());
        assert_eq!(
            note_objects(&mut known, &[fresh(1)]).expect("already held"),
            0,
            "a prim the drain already knows is not added again"
        );
        assert_eq!(
            refusals(),
            before,
            "filling the shared set to its bound is not a refusal"
        );

        // The next distinct prim is one past the bound, and the refusal it draws
        // names that bound and is counted once.
        let error =
            note_objects(&mut known, &[fresh(2)]).expect_err("one distinct prim past the bound");
        assert!(
            error.contains(&KNOWN_PRIMS.to_string()),
            "the refusal names the bound it hit: {error}"
        );
        assert_eq!(
            known.len(),
            bound(),
            "the set never holds more than the bound"
        );
        assert_eq!(
            refusals() - before,
            1,
            "one readout under {} for one refusal",
            ferroan_diag::BOT_KNOWN_PRIMS
        );
    }

    /// A non-prim object on the wire is not a prim the drain has to remember, so
    /// it neither counts against the bound nor enters the set.
    #[test]
    fn the_known_prim_drain_ignores_what_is_not_a_prim() {
        let mut known = BTreeSet::new();
        let mut avatar = fresh(0);
        avatar.pcode = world::PCODE_AVATAR;
        assert_eq!(
            note_objects(&mut known, &[avatar]).expect("no prim on the wire"),
            0
        );
        assert!(known.is_empty());
    }

    /// The bound is on the one set the drain fills from both circuits, so a prim
    /// the two saw together is remembered once and the two circuits add to the
    /// same total and not to two totals of this size each.
    ///
    /// What it witnesses is the set's arithmetic: two batches into one `&mut` set
    /// count their union, which is what [`KNOWN_PRIMS`] is charged against. What it
    /// cannot witness is the wiring - [`collect_known`] needs two live circuits, so
    /// replacing that one set with a pair of them reddens nothing here, and the
    /// bound's own file says so rather than leaving a test to imply it.
    ///
    /// It reads no counter, so the process-global counter the test above brackets
    /// does not apply here; nothing it offers can reach the bound.
    #[test]
    fn the_known_prim_bound_counts_the_union_of_the_two_circuits_once() {
        let mut known = BTreeSet::new();
        let shared = fresh(0);
        let owner_only = fresh(1);
        let watcher_only = fresh(2);

        // One circuit's updates, then the other's, the first prim in both.
        assert_eq!(
            note_objects(&mut known, &[shared, owner_only]).expect("two distinct prims"),
            2
        );
        assert_eq!(
            note_objects(&mut known, &[shared, watcher_only]).expect("one of them is new"),
            1,
            "a prim both circuits sent is one prim the drain remembers"
        );
        assert_eq!(
            known.len(),
            3,
            "the set holds the union of the two circuits and not their sum"
        );
    }
}
