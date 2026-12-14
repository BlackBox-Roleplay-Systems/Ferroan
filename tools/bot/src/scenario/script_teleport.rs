// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `script-teleport` scenario (Q482c): a server-initiated teleport the
//! bot rides without asking for one.
//!
//! The run's shape is the same on both sides. The bot seeds the owner's home
//! to the neighbour (`sethome` — `GridUserService.SetHome` creates the row,
//! and the login's `SetLastPosition` preserves the `Home*` fields), logs in,
//! and waits for the scene to settle. The three legs then fire region-side:
//!
//! 1. home — the C# region's probe module mirrors `llTeleportAgentHome`
//!    (`LSLSystemAPI.cs` 4452-4473 at Pin10 `7dbaf74dd6`); the Ferroan
//!    region's console `teleport home` calls the frame's internal rule.
//!    Either way the agent crosses to the neighbour's seeded home.
//! 2. within — the neighbour's probe mirrors `llTeleportAgent`'s
//!    empty-landmark leg (4599-4611): `RequestTeleportLocation` with the
//!    region's own handle and `ViaLocation`, and no pre-start.
//! 3. cross back — the neighbour's probe mirrors
//!    `llTeleportAgentGlobalCoords` (4638-4652): the `DisableCancel`
//!    pre-start plus `RequestTeleportLocation` with the home handle.
//!
//! The bot rides each leg exactly as it rides a viewer-initiated one: the
//! event-queue `CrossedRegion` hint, the destination circuit and the root
//! resume are the region's own transfer (`cross_arrival`), and the
//! within-leg landing is the `TeleportLocal` on the open circuit. The
//! `DisableCancel` pre-starts belong to the LSL bodies; the Ferroan internal
//! call does not carry them until Q482b binds the bodies, and the fixture
//! compare documents that difference.

use std::time::{Duration, Instant};

use glam::Vec3;

use crate::session::Session;
use crate::world;
use ferroan_protocol::msgs::AgentMovementComplete;
use ferroan_protocol::Msg;

use super::{Harness, Neighbour, RegionConsole, cross_arrival, enter, leave, region_handle, STEP};

/// The seeded home and its look, the neighbour scenario's arrival position.
const HOME_SEED: &str = "<128, 128, 30>";
const HOME_LOOK: &str = "<1, 0, 0>";

/// The within and cross-back legs' target, the teleport scenario's landing:
/// the harness seeds the neighbour's landing floor for this scenario
/// (`neighbour_terrain`, as it does for the neighbour scenario), and the
/// pin's raise-only ground clamp tops out at floor + 0.95 + 0.1 — 29.95 m,
/// below the 30 m request — so the clamp never moves it and both sides send
/// the same bytes. The default island terrain peaks at 25 m, which clamps
/// the same way.
const LEG_TARGET: Vec3 = Vec3::new(40.0, 200.0, 30.0);

/// The within leg's landing slack, the teleport scenario's.
const LANDING_SLACK: f32 = 5.0;

/// The scene settles when the spawn movement completes, the gate the
/// teleport scenario waits on before its first request.
const SETTLE: Duration = Duration::from_secs(15);

/// The within leg's wait: the probe's own settle gate (two stable seconds)
/// plus the transfer, with room for a loaded host.
const LANDING: Duration = Duration::from_secs(30);

pub(super) async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let neighbour = harness
        .neighbour
        .as_ref()
        .ok_or("script teleport needs a grid-mode harness")?;
    // The seed goes in before the login: `SetHome` creates the GridUser row
    // and the login's `SetLastPosition` preserves the `Home*` fields, so no
    // leg can fire before the home exists.
    seed_home(http, harness, neighbour).await?;
    let (mut session, _) = enter(http, harness, &harness.owner, "last").await?;
    let deadline = Instant::now() + SETTLE;
    let mut settled = false;
    while !settled && Instant::now() < deadline {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if packet.id == AgentMovementComplete::ID {
                settled = true;
            }
        }
    }
    if !settled {
        let _ = leave(harness, &mut session, &harness.owner).await;
        return Err("no AgentMovementComplete after the login".to_string());
    }
    let mut parked: Vec<Session> = Vec::new();
    // Leg 1, home. The Ferroan side triggers the region's console command;
    // the C# side's probe module fires the same body on its own settle, and
    // the wait below covers whenever it happens.
    if let Some(console) = &harness.home_console {
        let command = format!("teleport home {}", harness.owner.principal_id);
        let answer = console_command(http, console, &command).await?;
        if !answer.contains("queued") {
            return Err(format!(
                "the console did not queue the home leg: {answer}"
            ));
        }
    }
    let (mut away, _seed) = cross_arrival(
        http,
        session,
        region_handle(neighbour.x, neighbour.y),
        &mut parked,
        None,
    )
    .await?;
    if away.region_id() != Some(neighbour.region_id) {
        return Err(format!(
            "the home leg landed in {:?}, expected {}",
            away.region_id(),
            neighbour.region_id
        ));
    }
    // Leg 2, within the neighbour: the probe fires it on both sides; the
    // landing is the `TeleportLocal` on the open circuit.
    let landed = wait_landed(&mut away).await?;
    let horizontal = (landed.x - LEG_TARGET.x).hypot(landed.y - LEG_TARGET.y);
    if horizontal > LANDING_SLACK {
        return Err(format!(
            "the within leg landed at {:.1},{:.1},{:.1}, target {:.1},{:.1},{:.1}",
            landed.x,
            landed.y,
            landed.z,
            LEG_TARGET.x,
            LEG_TARGET.y,
            LEG_TARGET.z
        ));
    }
    // Leg 3, cross back home: the probe fires it; the bot rides the arrival.
    let (mut home, _seed) = cross_arrival(
        http,
        away,
        region_handle(neighbour.home_x, neighbour.home_y),
        &mut parked,
        None,
    )
    .await?;
    if home.region_id() != Some(harness.region_id) {
        return Err(format!(
            "the cross leg landed in {:?}, expected {}",
            home.region_id(),
            harness.region_id
        ));
    }
    let logged_out = leave(harness, &mut home, &harness.owner).await;
    // Child circuits stay open until the regions are stopped. LogoutRequest
    // on them would close an agent that is no longer root there.
    drop(parked);
    logged_out?;
    Ok(format!(
        "script teleport: pass (home to {}, within to {:.0},{:.0},{:.0}, cross back)",
        neighbour.region_id, landed.x, landed.y, landed.z
    ))
}

/// Seeds the owner's home to the neighbour and reads the row back. The
/// readback catches a silently misparsed `Position`: the handler defaults it
/// to (128, 128, 70) and the leg would fire off the wrong landing.
async fn seed_home(
    http: &reqwest::Client,
    harness: &Harness,
    neighbour: &Neighbour,
) -> Result<(), String> {
    let base = harness.service_probe.trim_end_matches('/');
    let region = neighbour.region_id.to_string();
    let agent = harness.owner.principal_id.to_string();
    let form = [
        ("METHOD", "sethome"),
        ("VERSIONMIN", "1"),
        ("VERSIONMAX", "1"),
        ("UserID", agent.as_str()),
        ("RegionID", region.as_str()),
        ("Position", HOME_SEED),
        ("LookAt", HOME_LOOK),
    ];
    let response = http
        .post(format!("{base}/griduser"))
        .form(&form)
        .send()
        .await
        .map_err(|error| format!("the sethome post failed: {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("the sethome reply could not be read: {error}"))?;
    if !status.is_success() || !body.contains("Success") {
        return Err(format!("sethome was refused: {}", head(&body)));
    }
    let readback = [
        ("METHOD", "getgriduserinfo"),
        ("VERSIONMIN", "1"),
        ("VERSIONMAX", "1"),
        ("UserID", agent.as_str()),
    ];
    let response = http
        .post(format!("{base}/griduser"))
        .form(&readback)
        .send()
        .await
        .map_err(|error| format!("the readback post failed: {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("the readback could not be read: {error}"))?;
    if !status.is_success() || !body.contains(&region) || !body.contains("128, 128, 30") {
        return Err(format!(
            "the home row did not read back: {}",
            head(&body)
        ));
    }
    Ok(())
}

/// One remote-console round trip: open the session, run the command, read
/// the served lines, close. The command's answer carries the frame's rule —
/// queued, or the refusal the bot reports verbatim.
async fn console_command(
    http: &reqwest::Client,
    console: &RegionConsole,
    command: &str,
) -> Result<String, String> {
    let base = console.url.trim_end_matches('/');
    let start = http
        .post(format!("{base}/StartSession/"))
        .form(&[("USER", console.user.as_str()), ("PASS", console.pass.as_str())])
        .send()
        .await
        .map_err(|error| format!("the console session failed: {error}"))?;
    if !start.status().is_success() {
        return Err(format!("the console refused the session: {}", start.status()));
    }
    let text = start
        .text()
        .await
        .map_err(|error| format!("the console session reply could not be read: {error}"))?;
    let id = text
        .split("<SessionID>")
        .nth(1)
        .and_then(|rest| rest.split("</SessionID>").next())
        .ok_or("the console session carried no id")?
        .to_string();
    let run = http
        .post(format!("{base}/SessionCommand/"))
        .form(&[("ID", id.as_str()), ("COMMAND", command)])
        .send()
        .await
        .map_err(|error| format!("the console command failed: {error}"))?;
    if !run.status().is_success() {
        return Err(format!("the console refused the command: {}", run.status()));
    }
    // `SessionCommand` answers only after the handler ran, so one read
    // carries the answer line (and the session's prompt lines).
    let read = http
        .post(format!("{base}/ReadResponses/{id}/"))
        .send()
        .await
        .map_err(|error| format!("the console read failed: {error}"))?;
    let body = read
        .text()
        .await
        .map_err(|error| format!("the console read could not be read: {error}"))?;
    let lines = console_lines(&body);
    let close = http
        .post(format!("{base}/CloseSession/"))
        .form(&[("ID", id.as_str())])
        .send()
        .await
        .map_err(|error| format!("the console close failed: {error}"))?;
    if !close.status().is_success() {
        return Err(format!("the console refused the close: {}", close.status()));
    }
    Ok(lines.join(" | "))
}

/// The `<Line>` texts of a `/ReadResponses` body, in order.
fn console_lines(body: &str) -> Vec<String> {
    body.split("<Line ")
        .skip(1)
        .filter_map(|part| {
            let (_, rest) = part.split_once('>')?;
            let (text, _) = rest.split_once("</Line>")?;
            Some(text.to_string())
        })
        .collect()
}

/// The within leg's landing: the `TeleportLocal` on the open circuit, or
/// the region's `TeleportFailed` sentence, or the deadline.
async fn wait_landed(session: &mut Session) -> Result<Vec3, String> {
    let deadline = Instant::now() + LANDING;
    let mut landed = None;
    let mut failed = None;
    while landed.is_none() && failed.is_none() && Instant::now() < deadline {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if let Some(position) = world::teleport_landed(&packet) {
                landed = Some(position);
            }
            if let Some(reason) = world::teleport_failure(&packet) {
                failed = Some(reason);
            }
        }
    }
    if let Some(reason) = failed {
        return Err(format!("the within leg failed: {reason}"));
    }
    landed.ok_or_else(|| "no TeleportLocal for the within leg".to_string())
}

/// The head of a reply body for an error line: 160 characters, which is
/// enough of the GridUser XML to name the refusal.
fn head(body: &str) -> String {
    body.chars().take(160).collect()
}