// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q511b (P4.G14.1b): the local teleport's velocity against the pin's
//! `ScenePresence.LocalTeleport` (`ScenePresence.cs` 1909-2000 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) — its boundary clamp 1914-1938
//! and its momentum gate 1993-1997 — and the two bodies the handler writes it
//! to.
//!
//! The figures the pin wrote — the position and the velocity a call left the
//! presence with, over one case per region edge, one for each corner and one for
//! each kind of non-finite or very large velocity — are the recording
//! `fixtures/local-teleport/local-teleport.txt`, written by
//! `tools/local-teleport-oracle` from a real TestScene presence at Pin10
//! (`cargo xtask local-teleport generate|verify`).
//! [`every_recorded_velocity_clamp_matches_the_pin`] holds all sixteen against
//! [`clamp_teleport_velocity`] at bit equality, which is the D150 compare: the
//! handler tests below read what the arm wrote off live state, so on their own
//! they would prove the two bodies agree with each other and nothing else. What
//! they add is the write itself — that the arm reaches the pose's velocity, the
//! stand-in's step velocity and the character's carry, and in what order.
//!
//! The rig the recording runs on holds no physics actor, and
//! [`the_recorded_rig_holds_no_physics_actor`] witnesses that on every row. It
//! is not a shortcut: `BasicPhysicsActor.SetMomentum` (220-222) is an empty
//! body and `ScenePresence.Velocity`'s getter reads through
//! `PhysicsActor.Velocity` (875-889), so with an actor held the getter answers
//! the actor's own velocity — which `SetMomentum` never wrote — and the
//! `m_velocity` the gate stored at 1996 is shadowed on every read.
//! `RemoveFromPhysicalScene` (1821-1836) takes the actor away. The clamp reads
//! no actor, so what the rows record is the pin's clamp on the real path; only
//! the actor's own momentum is absent, and that momentum is a no-op on
//! BasicPhysics. The Jolt character's `SetMomentum`
//! (`JoltCharacter.cs` 378-382) needs native Jolt, which BasicPhysics does not
//! load, so
//! [`the_handler_writes_the_recorded_velocity_to_the_characters_carry`] holds
//! that leg here instead, on a real worker, against the carry the worker's own
//! read-back answers.

use super::*;

use crate::frame::character::{PoseOwner, region_extent};
use ferroan_physics::{DEFAULT_AVATAR_SIZE, stand_half_for};

/// The agent every case here lands on. A block no other test on this row uses.
const AGENT: u128 = 0x511B_0001;

/// The region the recording ran in, on both axes, and the same extent the
/// frame's own region is. `SceneHelpers.cs` 124 hands `Constants.RegionSize`
/// (`Constants.cs` 46) to `SetupScene`, which sets `RegionInfo.RegionSizeX` and
/// `RegionSizeY` at 149-150, and 1920, 1922, 1933 and 1935 read those two. The rows'
/// positions are absolute in that region, so a clamp handed another extent
/// answers a different edge - which is why the extent is derived from the
/// frame's own constant rather than written a second time.
const REGION_EXTENT: f32 = REGION_SIZE[0] as f32;

/// One recorded row of `fixtures/local-teleport/local-teleport.txt`: the
/// position and velocity a case handed `LocalTeleport`, and the position and
/// velocity the call left the presence with.
struct Row {
    name: String,
    /// `newpos` as the case handed it (1909), before the clamp narrowed it.
    position: [f32; 3],
    /// `newvel` as the case handed it (1909).
    velocity: [f32; 3],
    /// `Velocity` (`m_velocity` through the actor-free getter, 875-889) after
    /// the call — what the gate at 1996 stored, which is the clamp's answer.
    stored: [f32; 3],
    /// `PhysicsActor != null`, zero on every row.
    actor: bool,
}

impl Row {
    /// Whether the pin's answer is a velocity Ferroan's handler writes. The arm
    /// refuses a non-finite one to `[0.0; 3]` rather than store it, because the
    /// stand-in integrates it and `walk::fail_border` in `walk.rs` doubles it,
    /// so an infinity left in one leaves an infinite position behind. The test
    /// is finiteness and not magnitude, so the `max-finite` row is written like
    /// an ordinary one, which is what the pin's own clamp does with it; the
    /// recording keeps the pin's `NaN` and infinity, which is the divergence
    /// `docs/found/Q511b.md` records.
    fn writable(&self) -> bool {
        self.stored.iter().all(|component| component.is_finite())
    }

    /// The request the handler takes for this row, on the arm's own defaults:
    /// the landing figures [`local`] gives and the pin's `flags` 1, the bit the
    /// momentum gate tests. [`a_request_with_no_flag_still_writes_its_velocity`]
    /// carries the other flag value.
    fn request(&self) -> LocalTeleport {
        LocalTeleport {
            position: self.position,
            velocity: self.velocity,
            look_at: [1.0, 0.0, 0.0],
            half_height: 0.95,
            default_landing: [128.0, 128.0, 30.0],
            size_x: REGION_EXTENT,
            size_y: REGION_EXTENT,
            flags: 1,
        }
    }
}

fn take<T: std::str::FromStr>(token: &str, name: &str, what: &str) -> T {
    token.parse().unwrap_or_else(|_| {
        panic!("the {what} column {token:?} of the {name} row is not a number",)
    })
}

fn flag(token: &str, name: &str, what: &str) -> bool {
    match take::<i64>(token, name, what) {
        0 => false,
        1 => true,
        other => panic!("the {name} row's {what} flag is {other}"),
    }
}

fn rows() -> Vec<Row> {
    let fixture = include_str!("../../../../../fixtures/local-teleport/local-teleport.txt");
    let mut rows = Vec::new();
    for line in fixture.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let columns: Vec<&str> = line.split(' ').collect();
        assert_eq!(columns.len(), 14, "the row carries 14 columns: {line:?}");
        let name = columns[0];
        let f = |i: usize| -> f32 { take(columns[i], name, "figure") };
        let vec3 = |base: usize| -> [f32; 3] { [f(base), f(base + 1), f(base + 2)] };
        // Columns 7-9 are the pin's landing, `OffsetPosition` after the call -
        // the `else` branch's `AbsolutePosition = newpos` at 1991, since every
        // row carries `flags` 1 and so does not take the branch at 1955 whose
        // write is at 1987. Nothing here keeps them: Ferroan's landing is
        // [`place_teleport`], a different rule the tests beside it pin, and this
        // row's subject is the velocity. They are parsed all the same, so a row
        // whose landing is not three numbers fails here rather than passing as a
        // short row, and `cargo xtask local-teleport verify` holds their figures
        // against a fresh run at the pin.
        let _ = vec3(7);
        rows.push(Row {
            name: name.to_owned(),
            position: vec3(1),
            velocity: vec3(4),
            stored: vec3(10),
            actor: flag(columns[13], name, "actor"),
        });
    }
    assert_eq!(
        rows.len(),
        16,
        "the recording carries sixteen cases: one interior, one per edge, one \
         per corner, the inward-kept pair, two NaN, three infinity and two very \
         large"
    );
    rows
}

/// Two arrays of three floats are equal when every pair agrees **in its bits**,
/// which is what makes a recorded `NaN` comparable: `NaN != NaN`, so an `f32`
/// equality would fail every row that carries one and the clamp's answer for a
/// `NaN` would go unheld. A `-0.0` against a `+0.0` also differs here, which is
/// the right reading — 1918 and 1924 write a plain `0`, and so does the clamp.
fn same_bits(found: [f32; 3], recorded: [f32; 3]) -> bool {
    found
        .iter()
        .zip(recorded)
        .all(|(found, recorded)| found.to_bits() == recorded.to_bits())
}

/// The D150 compare. Every row's recorded `out_v*` is what the pin's clamp left
/// and its momentum gate stored, and [`clamp_teleport_velocity`] must answer the
/// same three components in the same bits.
///
/// The rows that tell a wrong clamp apart, and what each one separates:
///
/// - `x-low-edge`, `y-low-edge`, `corner-low` against `x-high-edge`,
///   `y-high-edge`, `corner-high`: at an edge only the **outward** component is
///   zeroed, so `x-low-edge` keeps its `+3` on Y and `x-high-edge` keeps its
///   `-3`. A clamp that zeroed a whole axis at an edge answers zero on the
///   component it should have kept.
/// - `inward-kept-low-x` and `inward-kept-high-x`: a position at an edge with a
///   velocity pointing **inward** keeps it whole. Together with the pair above
///   these are what separate "zero the outward component" from "zero the axis"
///   and from "zero the velocity wherever the position was clamped".
/// - The six rows that carry an outward velocity at a clamped edge also separate
///   a clamp that keys on the request's position from one that keys on the
///   clamped one. 1920 tests `newpos.X >= RegionSizeX` and 1922 then reassigns it
///   to `RegionSizeX - 0.1f`, so a host that tested after reassigning finds
///   `255.9 < 256` and keeps a `+2` the pin zeroed; 1914 tests `newpos.X <= 0`
///   and 1916 reassigns it to `0.1f`, so the same host finds `0.1 > 0` and keeps
///   a `-2` the pin zeroed. The same pair of tests runs on Y at 1927 and 1933.
/// - `nan-x-interior` and `nan-x-high-edge`: 1917 and 1923 test `newvel.X < 0`
///   and `newvel.X > 0`, and both are false for a `NaN`, so the pin stores it.
///   The high-edge row is the one that tells a clamp that dropped the `NaN`
///   apart from one that kept it.
/// - `inf-interior`, `inf-pos-high-edge` and `inf-neg-low-edge`: an infinity is
///   an ordinary value to those two comparisons, so it is zeroed outward at an
///   edge and kept inside.
/// - `large` and `max-finite`: the pin sets no bound on the momentum, so a
///   `1e6` and `f32::MAX` both reach `m_velocity` whole.
/// - `interior`: no axis is clamped, and its `+5` on Z is the one row whose
///   third component is not zero — 1914-1938 never touches Z, and neither does
///   the clamp.
#[test]
fn every_recorded_velocity_clamp_matches_the_pin() {
    for row in &rows() {
        let clamped =
            clamp_teleport_velocity(row.velocity, row.position, REGION_EXTENT, REGION_EXTENT);
        assert!(
            same_bits(clamped, row.stored),
            "the {} row's velocity: the pin recorded {:?} and Ferroan's clamp \
             answered {:?}",
            row.name,
            row.stored,
            clamped
        );
    }
}

/// The rig witness. Every row ran on a presence with no physics actor, so every
/// row's recorded velocity is the `m_velocity` the gate at 1996 stored and not
/// the actor's own. A row that answered `1` would mean the getter read through
/// `PhysicsActor.Velocity` (881) and the figure beside it proved nothing.
#[test]
fn the_recorded_rig_holds_no_physics_actor() {
    for row in &rows() {
        assert!(
            !row.actor,
            "the {} row's presence held a physics actor, so its recorded velocity \
             is the actor's and not the gate's",
            row.name
        );
    }
}

/// The handler's write, over every recorded row and through the arm's own door.
///
/// A row whose recorded velocity is finite must reach both bodies whole: the
/// pose's velocity, which is the `m_velocity` the pin's gate writes at 1996 and
/// the terse feed packs in `terse.rs`, and the stand-in's step velocity, which
/// is what its next step walks from (`Body::step_physics` in `motion.rs`) and so
/// the move 1995's `SetMomentum` gives the actor. A row whose recorded velocity
/// is not finite reaches neither: the arm refuses it to `[0.0; 3]` rather than
/// store it, and the reason it does is the stand-in's next step and not the
/// packet - `walk::fail_border` in `walk.rs` doubles the velocity, so an
/// infinity left in one leaves an infinite position behind. The guard is a
/// finiteness test and not a bound on the magnitude, so
/// `max-finite` is among the thirteen written and the doubling overflows on its
/// own. That divergence is what `docs/found/Q511b.md` records.
///
/// The expectation is the recording's own `out_v*` and not a figure worked out
/// here, so this test cannot pass by agreeing with the clamp twice.
#[test]
fn the_handler_writes_the_recorded_velocity_to_the_pose_and_the_stand_in() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(AGENT);
    arrive_in(&mut scene, agent, [128.0, 128.0, 40.0]);
    let mut written = 0;
    let mut refused = 0;
    for row in &rows() {
        let (reply, _answer) = oneshot::channel();
        assert!(
            answer(
                Request::Teleport {
                    agent,
                    request: row.request(),
                    reply,
                },
                &mut scene,
                None,
                &[],
                0,
                no_physics(),
                None,
            ),
            "the {} row's teleport was not answered",
            row.name
        );
        let avatar = scene.presences.get(&agent).expect("the presence");
        let expected = if row.writable() {
            written += 1;
            row.stored
        } else {
            refused += 1;
            [0.0; 3]
        };
        assert!(
            same_bits(avatar.pose.velocity, expected),
            "the {} row's pose velocity: the handler wrote {:?}, the recording \
             says {:?}",
            row.name,
            avatar.pose.velocity,
            expected
        );
        assert!(
            same_bits(avatar.body.step_velocity(), expected),
            "the {} row's stand-in step velocity: the handler wrote {:?}, the \
             recording says {:?}",
            row.name,
            avatar.body.step_velocity(),
            expected
        );
    }
    assert_eq!(
        (written, refused),
        (13, 3),
        "the sixteen rows divide into thirteen the handler writes and three whose \
         recorded velocity is not finite - two NaN and one infinity. The two edge \
         infinities are zeroed by the clamp, so their recorded velocity is finite \
         and they are written like the rest"
    );
}

/// The arm applies the velocity without the pin's `flags & 1` gate (1993), and
/// that is the door it models rather than an oversight.
///
/// Ferroan's local-teleport request stands in for
/// `EntityTransferModule.TeleportAgentWithinRegion` (`EntityTransferModule.cs`
/// 703-776), which zeroes the velocity at 764 and reaches
/// `TeleportWithMomentum(pos, Vector3.Zero)` (`ScenePresence.cs` 1838-1841),
/// whose momentum write at 1889 is ungated. The gate belongs to
/// `ScenePresence.LocalTeleport`, whose one caller in the pin is
/// `Scene.RequestLocalTeleport` (`Scene.cs` 5365-5369) and which Ferroan has not
/// bound. So the flag a request carries cannot turn the write off here: the only
/// caller today passes zero, which the gate would have written as zero too, and
/// the two doors agree on it. `docs/found/Q511b.md` records the pair and the
/// binding row's decision.
#[test]
fn a_request_with_no_flag_still_writes_its_velocity() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(AGENT + 1);
    arrive_in(&mut scene, agent, [128.0, 128.0, 40.0]);
    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::Teleport {
            agent,
            request: LocalTeleport {
                flags: 0,
                ..rows()[0].request()
            },
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let avatar = scene.presences.get(&agent).expect("the presence");
    assert_eq!(
        avatar.pose.velocity,
        rows()[0].stored,
        "the interior row's velocity with no flag set"
    );
    assert_eq!(
        avatar.body.step_velocity(),
        rows()[0].stored,
        "the interior row's velocity with no flag set, on the stand-in"
    );
}

/// The Jolt character's carry, off a real worker, over every recorded row.
///
/// The pin's `PhysicsActor?.SetMomentum` (1995) reaches `JoltCharacter.SetMomentum`
/// (`JoltCharacter.cs` 378-382), which refuses a non-finite momentum at 380 and
/// otherwise calls `CarryOn(momentum, holdSeconds: 0f)` at 381 - 390-400, which
/// stores the actor's own `_velocity` at 392 and forwards the same momentum to
/// the backend at 398, only when the actor's character is valid. That 398 leg is
/// `SetCharacterCarry` (`JoltPhysicsBackend.cs` 3963-3975 at Pin10), and it
/// refuses a non-finite velocity at 3965 and stores the horizontal part only at
/// 3970. `set_scene_character_carry` had no caller in the workspace before this
/// row.
///
/// The rig is the one `frame/tests/character.rs` proves: a real worker on
/// `PhysicsStepRate = 0`, the region's ini naming Jolt so the reconcile runs, one
/// arrival, one post, and the seat placed by the worker's own handle. No viewer
/// walks and no step runs, because a step is what fades the carry
/// (`RelaxArrivalCarry`, 3989-4009) and this reads it back before any.
///
/// The expectation is the recording's own `out_v*` again, so the two bodies
/// cannot agree with each other and nothing else. A row whose recorded velocity
/// is finite must arrive at the carry with its Z dropped, as 3970 drops it. A row
/// whose recorded velocity is not finite must leave the carry the last finite row
/// put there, and the refusal is the worker's and not this arm's: the arm passes
/// the raw clamped value on, so the worker's own guard - the one `native.rs`'s
/// carry test holds - is what counts it, as the pin's `NonFiniteGuard` counts a
/// rejected momentum at 380. `docs/found/Q511b.md` records that split.
#[test]
fn the_handler_writes_the_recorded_velocity_to_the_characters_carry() {
    const TERRAIN: f32 = 25.0;

    let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
        .expect("the region's ini parses");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    physics
        .set_scene_terrain(&vec![TERRAIN; (REGION_SIZE[0] * REGION_SIZE[1]) as usize])
        .expect("the terrain");

    let mut scene = object_scene(
        Vec::new(),
        crate::culling::CullSettings {
            enabled: false,
            interval_ms: 5000.0,
            distance: 32.0,
            region_x: 256,
            region_y: 256,
            viewer_cache: true,
        },
    );
    scene.pose_owner = PoseOwner::Characters;
    let agent = Uuid::from_u128(AGENT + 2);
    let stand_half = stand_half_for(DEFAULT_AVATAR_SIZE);
    arrive_in(
        &mut scene,
        agent,
        [104.0, 128.0, TERRAIN + stand_half + 0.01],
    );
    let map = Some(flat_map(256, TERRAIN));
    scene.character_extent = region_extent(map.as_ref());
    sync_prim_bodies(&physics, &mut scene, true);
    hand_to_physics(&physics, &mut scene);

    // One post, which carries the create the reconcile asks for for the arriving
    // presence and answers the handle that places it.
    take_physics_heartbeat(&physics, &mut scene, map.as_ref())
        .expect("the create's post reaches the worker");
    let seat = scene.characters[&agent];
    assert!(seat.placed(), "the worker placed the character");

    // What the worker holds before the first call, and what each call leaves it
    // holding. A fresh record carries nothing, so the first row's expectation is
    // its own and this start value is never asserted.
    let mut carried = [0.0; 3];
    for row in &rows() {
        let (reply, _answer) = oneshot::channel();
        assert!(
            answer(
                Request::Teleport {
                    agent,
                    request: row.request(),
                    reply,
                },
                &mut scene,
                None,
                &[],
                0,
                no_physics(),
                Some(&physics),
            ),
            "the {} row's teleport was not answered",
            row.name
        );
        if row.writable() {
            // 3970's store: the horizontal part, and nothing of the vertical.
            carried = [row.stored[0], row.stored[1], 0.0];
        }
        let found = physics
            .scene_character_carry(seat.handle)
            .expect("the carry read-back");
        assert_eq!(
            found,
            Some(carried),
            "the {} row's carry: the worker holds {:?}, the recording says the \
             call left the presence with {:?}, and a row whose recorded velocity \
             is not finite leaves the carry the last finite row put there",
            row.name,
            found,
            row.stored
        );
    }
}
