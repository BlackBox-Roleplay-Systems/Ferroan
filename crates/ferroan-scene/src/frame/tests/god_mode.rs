// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q858 (P5.105): the four gates [`Scene::apply_request_godlike_powers`]
//! stands in front of, and the two answers it can give past them.
//!
//! The level arithmetic itself is `crate::god_mode`'s own tests, the pinned
//! C# datagram is `circuit_tests`' and the production conversion is
//! `ferroan-region`'s `main.rs`; what is here is the handler's own refusals,
//! each read off the feeds it leaves empty or full. `GodsModule.cs` 157-171
//! reaches `ScenePresence.GrantGodlikePowers` (5122-5131) only past a
//! `GetScenePresence` that returns null for a stranger, an `IsDeleted` test,
//! and an `IsNPC` test the presence repeats at 5124-5125; the viewer's own
//! controller then answers with `GodController.RequestGodMode` (213-222).
//!
//! The scene is hand-built the way Q653's ban cases build one
//! (`ban_enforcement.rs` 263-292): `open_viewer_god` attaches with the rights
//! level and the automatic-gods key both on, `open_viewer_flags` attaches
//! with neither, and `arrive_in` seats the presence the pin's
//! `GetScenePresence` would have found. Nothing here runs a frame thread;
//! `answer` is the frame's own dispatch and the feeds are read once the call
//! returns.

use super::*;
use crate::npc::PresenceType;
use std::sync::Arc;

/// `GodsModule.cs` 170's text, which the denial alert carries and which
/// `DialogModule.SendAlertToUser` (94-98) hands to
/// `LLClientView.SendAgentAlertMessage` (3237-3238) with its "/" prefix.
const DENIED: &str = "Request for god powers denied";

/// One drain of a feed, split into the two answers this row sends. Taking the
/// two apart with two calls would empty the feed on the first and leave the
/// second assertion true whatever the handler did.
fn answers(feed: &ViewerFeed) -> (Vec<i32>, Vec<String>) {
    let mut levels = Vec::new();
    let mut alerts = Vec::new();
    for packet in feed.take_avatar_packets(usize::MAX) {
        match packet {
            AvatarPacket::GrantGodlikePowers { level } => levels.push(level),
            AvatarPacket::AgentAlert(text) => alerts.push(text),
            _ => {}
        }
    }
    (levels, alerts)
}

/// A viewer attached with the rights level and `automatic_gods` on, landed and
/// its feed emptied of the arrival's own packets.
fn god_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    let (feed, _) = open_viewer_god(scene, agent, true);
    arrive_in(scene, agent, [128.0, 128.0, 100.0]);
    feed.take_avatar_packets(usize::MAX);
    feed
}

/// A viewer attached with no rights level and neither key, landed the same
/// way: the shape the pin's shipped `[Permissions]` defaults leave.
fn mortal_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    let (feed, _) = open_viewer_flags(scene, agent, true, 1 << 7);
    arrive_in(scene, agent, [128.0, 128.0, 100.0]);
    feed.take_avatar_packets(usize::MAX);
    feed
}

/// 5128's controller answers the level it settled on, and 217's guard makes a
/// second request that lands where the viewer already is silent. The viewer
/// here starts as a god — `automatic_gods` filled `m_viewergodlevel` at the
/// constructor (121-125) but `m_lastLevelToViewer` is still zero, so the
/// first "on" is a level the pin reports and the second is not.
#[test]
fn the_toggle_answers_each_level_once_and_is_silent_after() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0001);
    let feed = god_viewer(&mut scene, agent);

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert_eq!(levels, vec![crate::god_mode::GOD_LEVEL], "the first on");
    assert!(
        alerts.is_empty(),
        "a viewer who became a god is not told no"
    );

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert!(
        levels.is_empty(),
        "217: already at the level it was told, and nothing else either"
    );
    assert!(alerts.is_empty());

    scene.apply_request_godlike_powers(agent, false);
    let (levels, alerts) = answers(&feed);
    assert_eq!(levels, vec![0], "the off step answers zero");
    assert!(alerts.is_empty(), "and is not a denial");

    scene.apply_request_godlike_powers(agent, false);
    let (levels, alerts) = answers(&feed);
    assert!(levels.is_empty(), "and is silent again");
    assert!(alerts.is_empty());
}

/// `GodsModule.cs` 169-170: a request for god mode from a viewer whose rights
/// level is below the threshold gets no level — `UpdateGodLevels` 163-170
/// zeroes both and `RequestGodMode` 217 finds nothing moved — and hears why.
/// The alert is the only answer, so a handler that sent the level anyway, or
/// that skipped the alert, reads differently here.
#[test]
fn a_viewer_who_cannot_be_god_hears_the_denial_and_no_level() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0002);
    let feed = mortal_viewer(&mut scene, agent);

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert!(levels.is_empty(), "163-170: nothing moved");
    assert_eq!(alerts, vec![DENIED.to_owned()], "GodsModule.cs 169-170");

    // Asking to leave is not a request for god mode, so the second arm's
    // `godlike` test leaves it silent even though the viewer is not a god.
    scene.apply_request_godlike_powers(agent, false);
    let (levels, alerts) = answers(&feed);
    assert!(levels.is_empty(), "and asking off answers nothing");
    assert!(alerts.is_empty(), "and is not denied");
}

/// 160-162: `GetScenePresence` returns null for an agent the region holds no
/// presence for, and the method returns before the controller is reached. A
/// stranger's packet therefore leaves the feed empty rather than answering a
/// level to nobody.
#[test]
fn an_agent_with_no_presence_is_answered_nothing() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0003);
    let (feed, _) = open_viewer_flags(&mut scene, agent, true, 1 << 7);

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert!(levels.is_empty(), "no presence, no answer");
    assert!(alerts.is_empty(), "and no denial either");
}

/// 5124-5125: `GrantGodlikePowers` tests `IsNPC` and returns before moving the
/// controller, so an NPC that somehow sent the packet is refused. The viewer
/// here is attached with the rights level, which is the state that would
/// answer 200 if the gate were gone — so the empty feed below is the gate and
/// not the level.
#[test]
fn an_npc_is_refused_before_the_controller_moves() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0004);
    let feed = god_viewer(&mut scene, agent);
    scene.presences.get_mut(&agent).unwrap().presence = PresenceType::Npc;
    feed.take_avatar_packets(usize::MAX);

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert!(
        levels.is_empty(),
        "5124: an NPC's controller never moves, so nothing answers"
    );
    assert!(
        alerts.is_empty(),
        "and 169's arm needs the toggle to have run"
    );
}
