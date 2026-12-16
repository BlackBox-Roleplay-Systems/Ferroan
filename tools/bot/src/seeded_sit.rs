// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The seeded sit-target exchange on one C# region (Q198b).
//!
//! The rider sits on a seeded prim whose sit target is set — the state
//! `llSitTarget` leaves in the store (`fixtures/seeded-sit/sit.sql`). The
//! request carries an offset that is distinct from the seeded target on every
//! axis, so the answered `AvatarSitResponse` proves the explicit-target
//! branch took the prim's own target: `SendSitResponse` replaces the request's
//! offset and rotation with `part.SitTargetPosition` and
//! `part.SitTargetOrientation` (`ScenePresence.cs` 3503-3507) before it names
//! the group root (3557), and `HandleAgentSit` seats the avatar at the target
//! pose (3817-3910) inline in the same handling (3560-3561). The rider's own
//! `AgentSit` is the confirmation the pin's `IsSitting` guard ignores
//! (3800-3801), sent here exactly as a viewer sends it.
//!
//! One viewer is enough: `SendAvatarDataToAllAgents` (4455-4472) walks every
//! presence including the sitter, so the response and the seated block both
//! land on the requesting circuit, in that order — the order
//! `fixtures/seated-cross/rider-home.cap` records and this capture repeats
//! with a sit target.

use super::{HANDSHAKE, Harness, STEP, Session, enter, leave};
use ferroan_protocol::Msg;
use ferroan_protocol::msgs::{AgentRequestSit, AgentSit, AvatarSitResponse, ObjectUpdate};
use glam::Vec3;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The seeded sit-target prim of `fixtures/seeded-sit/sit.sql`.
const SIT_PRIM: Uuid = Uuid::from_u128(0x65000000_0000_4000_8000_00000000000d);
const SEAT_X: f32 = 142.0;
const SEAT_Y: f32 = 128.0;
/// The rider's arrival, two metres west of the seeded prim. The explicit
/// target branch has no distance check — the 10 m test at 3512-3515 belongs
/// to the engine fallback only — so the arrival is only the viewer's own
/// starting point.
const START: &str = "uri:Ferroan Test&140&128&35";
const SIT_WAIT: Duration = Duration::from_secs(20);
/// The request's offset: per-axis distinct from the seeded sit target
/// (0.75, -1.5, 2.25) and exact in f32, one of them negative, so a response
/// carrying the request's offset instead of the target reddens the check.
const REQUEST_OFFSET: [f32; 3] = [1.5, -2.25, 3.125];
/// The seeded sit target the answered response must carry, the same literals
/// `sit.sql` stores. The position crosses the wire raw (`LLVector3`), so the
/// check is exact.
const SEEDED_SIT_TARGET: [f32; 3] = [0.75, -1.5, 2.25];

fn sit_prim_seen(packet: &ferroan_protocol::IncomingPacket) -> Option<(u32, [f32; 3])> {
    super::world::objects_in(packet)
        .into_iter()
        .find(|part| part.full_id == SIT_PRIM)
        .map(|part| (part.local_id, part.position))
}

fn avatar_parent(packet: &ferroan_protocol::IncomingPacket, agent: Uuid) -> Option<u32> {
    if packet.id != ObjectUpdate::ID {
        return None;
    }
    let update = packet.decode::<ObjectUpdate>().ok()?;
    update.object_data.iter().find_map(|block| {
        if block.full_id == agent && block.p_code == super::world::PCODE_AVATAR {
            Some(block.parent_id)
        } else {
            None
        }
    })
}

/// Send the arrival camera update once the region is confirmed. This lives in
/// `run`'s result chain rather than in an arrival helper so a failed send still
/// ends in the shared logout instead of dropping the session.
async fn send_arrival(rider: &mut Session) -> Result<(), String> {
    let camera = Vec3::new(140.0, SEAT_Y, 35.0);
    rider
        .send(
            &super::world::agent_update(rider.agent(), camera, glam::Quat::IDENTITY, 0),
            true,
        )
        .await
        .map_err(|e| e.to_string())
}

/// Wait for the seeded prim's full update and read its local id and position.
async fn wait_for_prim(rider: &mut Session) -> Result<(u32, [f32; 3]), String> {
    let deadline = Instant::now() + HANDSHAKE;
    let mut seen = None;
    while seen.is_none() && Instant::now() < deadline {
        rider.drive(STEP).await.map_err(|e| e.to_string())?;
        while let Some(packet) = rider.poll_inbox() {
            if let Some(found) = sit_prim_seen(&packet) {
                seen = Some(found);
            }
        }
    }
    let (local, position) = seen.ok_or("the rider did not receive the seeded sit prim")?;
    if (position[0] - SEAT_X).abs() > 0.05 || (position[1] - SEAT_Y).abs() > 0.05 {
        return Err(format!(
            "the seeded sit prim arrived at {position:?}, not the stored site"
        ));
    }
    Ok((local, position))
}

/// The exchange itself: the request, the answered response, the confirmation
/// and the seated block on the rider's own circuit.
async fn exchange(rider: &mut Session, prim_local: u32) -> Result<(), String> {
    let agent = rider.agent().agent_id;
    let mut request = AgentRequestSit::default();
    request.agent_data.agent_id = agent;
    request.agent_data.session_id = rider.agent().session_id;
    request.target_object.target_id = SIT_PRIM;
    request.target_object.offset = Vec3::from(REQUEST_OFFSET);
    rider
        .send(&request, true)
        .await
        .map_err(|e| e.to_string())?;
    let deadline = Instant::now() + SIT_WAIT;
    let mut answered = false;
    let mut seated = false;
    while Instant::now() < deadline && !(answered && seated) {
        rider.drive(STEP).await.map_err(|e| e.to_string())?;
        while let Some(packet) = rider.poll_inbox() {
            if packet.id == AvatarSitResponse::ID {
                let response = packet
                    .decode::<AvatarSitResponse>()
                    .map_err(|e| e.to_string())?;
                // `SendSitResponse` names `part.ParentGroup.UUID` (3557); for
                // this single-root prim that is the seeded prim itself.
                if response.sit_object.id != SIT_PRIM {
                    return Err("the sit response named a different object".into());
                }
                // The explicit-target branch (3503-3507): the response
                // carries the prim's sit target, not the request's offset.
                let position = response.sit_transform.sit_position.to_array();
                for (value, expected) in position.iter().zip(SEEDED_SIT_TARGET) {
                    if (value - expected).abs() > 1.0e-6 {
                        return Err(format!(
                            "the sit response carries {position:?}, not the seeded sit target {SEEDED_SIT_TARGET:?}"
                        ));
                    }
                }
                if !answered {
                    answered = true;
                    let mut confirm = AgentSit::default();
                    confirm.agent_data.agent_id = agent;
                    confirm.agent_data.session_id = rider.agent().session_id;
                    rider
                        .send(&confirm, true)
                        .await
                        .map_err(|e| e.to_string())?;
                }
            }
            if avatar_parent(&packet, agent).is_some_and(|parent| parent == prim_local) {
                seated = true;
            }
        }
    }
    if answered && seated {
        Ok(())
    } else {
        Err(format!(
            "the region did not seat the rider on the seeded sit target (answered {answered}, seated {seated})"
        ))
    }
}

pub(super) async fn run(http: &reqwest::Client, h: &Harness) -> Result<String, String> {
    let (mut rider, _) = enter(http, h, &h.owner, START).await?;
    // The region check, the arrival camera update and the exchange all land in
    // `result`, so the logout below releases the rider even when an early step
    // fails — an early return here would drop the session without logging out,
    // the very leak the shared logout exists to prevent.
    let result = if rider.region_id() != Some(h.region_id) {
        Err("the seeded sit viewer arrived on the wrong region".to_string())
    } else if let Err(error) = send_arrival(&mut rider).await {
        Err(error)
    } else {
        match wait_for_prim(&mut rider).await {
            Ok((prim_local, _)) => exchange(&mut rider, prim_local).await,
            Err(error) => Err(error),
        }
    };
    // Log out even when the exchange failed, so an interrupted run still
    // releases the account for the next one.
    let logged_out = leave(h, &mut rider, &h.owner).await;
    result?;
    logged_out?;
    Ok(
        "seeded sit: the rider seated on the seeded sit target and the exchange was answered"
            .to_string(),
    )
}
