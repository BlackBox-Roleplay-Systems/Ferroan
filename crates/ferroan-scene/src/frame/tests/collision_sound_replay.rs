// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q611 (P5.72a): the recorded `case collision-sound` probes replayed through
//! the ported chain, from `Scene::collision_sound` (the dispatcher half of
//! `SceneObjectPart.PhysicsCollision`, 2982-3129) through
//! `crate::collision_sounds::part_collision_sound` and the send window into
//! the `TriggeredSound` packet.
//!
//! Every probe builds the same scene the recording built: the struck part and
//! its partners admit in the recording's order, the frozen clock holds the two
//! windows at recorded ages, one viewer watches at a pose inside the max
//! distance, and each strike re-ages the stamp columns the line names. The
//! assertions are the recording's own: the play count, the per-strike stamp
//! flags (read back off the part state and the group stamps after the strike),
//! and every argument each `send` line carries — the four uuids, the region
//! handle, the gain's `f64` bits and the position's `f32` bits.
//!
//! The age columns follow the oracle's `StrikeRec`: an integer age sets the
//! stamp, `-` is the pin's default the column names (a group stamp of `0.0`,
//! which the frozen clock ages past every window), and `keep` carries whatever
//! the previous strike left — the two-strike probes exist to be read that way.
//! The partner ages ride the `part other` rows and apply once per probe, as
//! the oracle's single `Age` call does.
//!
//! Q842b3 (P4.20d2c) added a second `case` to the same recording:
//! `case avatar-collision-sound`, which replays the *other* door,
//! `Scene::avatar_collision_update` (`ScenePresence.PhysicsCollisionUpdate`,
//! 5705-5796) over `RaiseCollisionScriptEvents`' sound list (7261-7311) and
//! `CollisionSounds.AvatarCollisionSound` (254-338). It has no struck part — the
//! avatar is the collider's audience, not a surface — so the scene holds only
//! the partners, the delivery names the avatar's local id, and the verdicts are
//! per strike: the sends it produced and the pair it committed to
//! `m_lastColliders` and `m_lastLandCollide` (7364-7365). Everything else about
//! the rig is the prim case's, and the sends are compared argument by argument
//! by the same [`send_row`] and [`assert_send`].

use super::*;

use crate::collision_sounds::{PART_PART, TERRAIN_PART, tick_mask};

/// The recording: `cargo xtask jolt file` runs the pinned C# (Pin9's tree, the
/// cited regions byte-identical at Pin10 — docs/found/Q611.md) and writes the
/// `case collision-sound` block this file replays.
const FIXTURE: &str = include_str!("../../../../../fixtures/jolt-file/collision/replay.txt");

/// The frozen clock every probe reads: `T0_MS` past the epoch, so a recorded
/// age is the stamp's distance to it and the tick mask never wraps (the mask
/// keeps the low thirty bits, and 1,000,000 is below 2^30).
const T0_MS: i64 = 1_000_000;

/// `RegionInfo.RegionHandle` at the recording's `WorldLocX = 1024`,
/// `WorldLocY = 2048`: `(1024 << 32) | 2048` (RegionInfo.cs 427-430).
const HANDLE: u64 = 4_398_046_513_152;

/// The recording's fixed identities, so every send argument is observable.
const SOUND_OWNER: u128 = 0x6111_1111_1111_1111_1111_1111_1111_1111;
const SOUND_PART: u128 = 0x6111_1111_1111_1111_1111_1111_1111_1112;
const SOUND_PARTNER: u128 = 0x6111_1111_1111_1111_1111_1111_1111_1113;
const SOUND_PARTNER_THREE: u128 = 0x6111_1111_1111_1111_1111_1111_1111_1115;

/// The watcher's pose: inside 100 m of both contact points the recording uses
/// (`objectPos` (4, 5, 6) and `terrainPos` (1, 2, 3)), so every send the pin
/// made reaches this feed.
const WATCHER_POSE: [f32; 3] = [2.0, 3.0, 4.0];

/// One age column: `keep`, the pin's default `-`, or a recorded age.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AgeCol {
    /// The field carries the previous strike's value; the replay applies
    /// nothing. Only a strike after the first carries it.
    Keep,
    /// `-`: a group stamp of `0.0` (the pin's `ownGroupAge < 0 ? 0d`), a tick
    /// of `tick + 1` (the pin's `tick - tickAge` at `tickAge = -1`).
    Dash,
    /// A recorded age, in milliseconds for the stamps.
    Aged(i64),
}

fn parse_age(token: &str, line: &str) -> AgeCol {
    match token {
        "keep" => AgeCol::Keep,
        "-" => AgeCol::Dash,
        other => AgeCol::Aged(
            other
                .parse()
                .unwrap_or_else(|e| panic!("age {other:?} in {line:?}: {e}")),
        ),
    }
}

fn parse_hex(token: &str, line: &str) -> u64 {
    u64::from_str_radix(token, 16).unwrap_or_else(|e| panic!("hex {token:?} in {line:?}: {e}"))
}

fn parse_uuid(token: &str, line: &str) -> Uuid {
    Uuid::parse_str(token).unwrap_or_else(|e| panic!("uuid {token:?} in {line:?}: {e}"))
}

fn parse_flag(token: &str, line: &str) -> bool {
    match token {
        "1" => true,
        "0" => false,
        other => panic!("flag {other:?} in {line:?}"),
    }
}

/// The `part struck` and `part other` rows: the sound fields the strike reads,
/// read back off the configured part, and the fixture flag bits (bit 0 physics,
/// bit 1 volume detect, bit 2 the group in transit).
#[derive(Clone, Debug)]
struct PartRow {
    material: i64,
    sound_type: i8,
    sound: Option<Uuid>,
    volume_bits: u32,
    flags: i64,
}

#[derive(Clone, Debug)]
struct OtherRow {
    local_id: u32,
    part: PartRow,
    tick_age: AgeCol,
    group_age: AgeCol,
}

#[derive(Clone, Debug)]
struct StrikeRow {
    tick_age: AgeCol,
    own_group_age: AgeCol,
    own_stamp: bool,
    part_stamp: bool,
    /// Per partner, in row order: the other group's stamp flag and the
    /// partner part's tick flag.
    stamps: Vec<(bool, bool)>,
    /// (collider id, speed bits, x, y, z bits), in the recording's order.
    colliders: Vec<(u32, u32, u32, u32, u32)>,
}

#[derive(Clone, Debug)]
struct SendRow {
    sound_id: Uuid,
    owner_id: Uuid,
    object_id: Uuid,
    parent_id: Uuid,
    handle: u64,
    gain_bits: u64,
    position_bits: [u32; 3],
}

/// One `send` line, shared by both cases of this recording: the nine arguments
/// `LLClientView.SendTriggeredSound` (3327–3339) writes into the packet.
fn send_row(tokens: &[&str], line: &str) -> SendRow {
    assert_eq!(tokens.len(), 10, "the send line: {line:?}");
    SendRow {
        sound_id: parse_uuid(tokens[1], line),
        owner_id: parse_uuid(tokens[2], line),
        object_id: parse_uuid(tokens[3], line),
        parent_id: parse_uuid(tokens[4], line),
        handle: tokens[5]
            .parse()
            .unwrap_or_else(|e| panic!("handle in {line:?}: {e}")),
        gain_bits: parse_hex(tokens[6], line),
        position_bits: [
            parse_hex(tokens[7], line) as u32,
            parse_hex(tokens[8], line) as u32,
            parse_hex(tokens[9], line) as u32,
        ],
    }
}

/// One recorded send against the packet the frame put on the feed. Every
/// argument is compared by its own bits: the gain is the `f64` the pin stored
/// and the position the three `f32` it passed, so a port that widened, clamped
/// or reordered either is caught here and not by a count.
fn assert_send(name: &str, send: &SendRow, packet: &crate::avatars::TriggeredSound) {
    assert_eq!(packet.sound_id, send.sound_id, "{name}: the sound id");
    assert_eq!(packet.owner_id, send.owner_id, "{name}: the owner");
    assert_eq!(packet.object_id, send.object_id, "{name}: the object");
    assert_eq!(packet.parent_id, send.parent_id, "{name}: the parent");
    assert_eq!(packet.handle, send.handle, "{name}: the handle");
    assert_eq!(
        f64::from(packet.gain).to_bits(),
        send.gain_bits,
        "{name}: the gain's bits"
    );
    assert_eq!(
        packet.position[0].to_bits(),
        send.position_bits[0],
        "{name}: the x bits"
    );
    assert_eq!(
        packet.position[1].to_bits(),
        send.position_bits[1],
        "{name}: the y bits"
    );
    assert_eq!(
        packet.position[2].to_bits(),
        send.position_bits[2],
        "{name}: the z bits"
    );
}

#[derive(Clone, Debug)]
struct Probe {
    name: String,
    plays: usize,
    struck: PartRow,
    others: Vec<OtherRow>,
    strikes: Vec<StrikeRow>,
    sends: Vec<SendRow>,
}

#[derive(Clone, Debug)]
struct Case {
    part_part: Vec<Uuid>,
    terrain: Vec<Uuid>,
    probes: Vec<Probe>,
}

/// The `csound` line opens a probe; the rows that follow fill it in until the
/// next header. The counts the header carries are checked against the rows, so
/// a truncated block cannot replay quietly.
struct Draft {
    name: String,
    plays: usize,
    nstrikes: usize,
    nparts: usize,
    struck: Option<PartRow>,
    others: Vec<OtherRow>,
    strikes: Vec<StrikeRow>,
    sends: Vec<SendRow>,
}

fn finish(draft: Draft, probes: &mut Vec<Probe>) {
    let struck = draft
        .struck
        .unwrap_or_else(|| panic!("{}: the probe has no struck row", draft.name));
    assert_eq!(
        draft.others.len() + 1,
        draft.nparts,
        "{}: the partner rows and the header disagree",
        draft.name
    );
    assert_eq!(
        draft.strikes.len(),
        draft.nstrikes,
        "{}: the strike rows and the header disagree",
        draft.name
    );
    assert_eq!(
        draft.sends.len(),
        draft.plays,
        "{}: the send rows and the play count disagree",
        draft.name
    );
    assert!(!draft.strikes.is_empty(), "{}: no strikes", draft.name);
    probes.push(Probe {
        name: draft.name,
        plays: draft.plays,
        struck,
        others: draft.others,
        strikes: draft.strikes,
        sends: draft.sends,
    });
}

fn parse_case() -> Case {
    let lines: Vec<&str> = FIXTURE.lines().collect();
    let start = lines
        .iter()
        .position(|line| *line == "case collision-sound")
        .expect("the fixture carries the collision-sound case");
    let mut part_part = Vec::new();
    let mut terrain = Vec::new();
    let mut probes = Vec::new();
    let mut draft: Option<Draft> = None;
    for line in &lines[start + 1..] {
        if let Some(rest) = line.strip_prefix("case ") {
            assert!(!rest.is_empty(), "an empty case name: {line:?}");
            break;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(first) = tokens.first() else {
            continue;
        };
        match *first {
            "source" => {}
            "table" => {
                assert!(draft.is_none(), "a table inside a probe: {line:?}");
                let uuids: Vec<Uuid> = tokens[2..]
                    .iter()
                    .map(|token| parse_uuid(token, line))
                    .collect();
                match tokens[1] {
                    "part_part" => {
                        assert_eq!(uuids.len(), 49, "the pair table: {line:?}");
                        part_part = uuids;
                    }
                    "terrain" => {
                        assert_eq!(uuids.len(), 7, "the terrain table: {line:?}");
                        terrain = uuids;
                    }
                    other => panic!("unknown table {other:?}"),
                }
            }
            "csound" => {
                assert_eq!(tokens.len(), 5, "the csound line: {line:?}");
                if let Some(done) = draft.take() {
                    finish(done, &mut probes);
                }
                draft = Some(Draft {
                    name: tokens[1].to_owned(),
                    plays: tokens[2]
                        .parse()
                        .unwrap_or_else(|e| panic!("plays in {line:?}: {e}")),
                    nstrikes: tokens[3]
                        .parse()
                        .unwrap_or_else(|e| panic!("strikes in {line:?}: {e}")),
                    nparts: tokens[4]
                        .parse()
                        .unwrap_or_else(|e| panic!("parts in {line:?}: {e}")),
                    struck: None,
                    others: Vec::new(),
                    strikes: Vec::new(),
                    sends: Vec::new(),
                });
            }
            "part" => {
                let current = draft.as_mut().expect("a part row outside a probe");
                match tokens[1] {
                    "struck" => {
                        assert_eq!(tokens.len(), 7, "the struck line: {line:?}");
                        assert!(
                            current.struck.is_none(),
                            "two struck rows in {}: {line:?}",
                            current.name
                        );
                        current.struck = Some(PartRow {
                            material: tokens[2]
                                .parse()
                                .unwrap_or_else(|e| panic!("material in {line:?}: {e}")),
                            sound_type: tokens[3]
                                .parse()
                                .unwrap_or_else(|e| panic!("sound type in {line:?}: {e}")),
                            sound: (tokens[4] != "-").then(|| parse_uuid(tokens[4], line)),
                            volume_bits: parse_hex(tokens[5], line) as u32,
                            flags: tokens[6]
                                .parse()
                                .unwrap_or_else(|e| panic!("flags in {line:?}: {e}")),
                        });
                    }
                    "other" => {
                        assert_eq!(tokens.len(), 10, "the other line: {line:?}");
                        current.others.push(OtherRow {
                            local_id: tokens[2]
                                .parse()
                                .unwrap_or_else(|e| panic!("local id in {line:?}: {e}")),
                            part: PartRow {
                                material: tokens[3]
                                    .parse()
                                    .unwrap_or_else(|e| panic!("material in {line:?}: {e}")),
                                sound_type: tokens[4]
                                    .parse()
                                    .unwrap_or_else(|e| panic!("sound type in {line:?}: {e}")),
                                sound: (tokens[5] != "-").then(|| parse_uuid(tokens[5], line)),
                                volume_bits: parse_hex(tokens[6], line) as u32,
                                flags: tokens[7]
                                    .parse()
                                    .unwrap_or_else(|e| panic!("flags in {line:?}: {e}")),
                            },
                            tick_age: parse_age(tokens[8], line),
                            group_age: parse_age(tokens[9], line),
                        });
                    }
                    other => panic!("unknown part row {other:?}"),
                }
            }
            "strike" => {
                let current = draft.as_mut().expect("a strike outside a probe");
                let partners = current.nparts.saturating_sub(1);
                // The two own flags, then the partner pair per partner, then
                // the collider count and five tokens per collider.
                let flags_end = 3 + 2 + 2 * partners;
                assert!(
                    tokens.len() > flags_end,
                    "{}: the strike line has no collider count: {line:?}",
                    current.name
                );
                let own_stamp = parse_flag(tokens[3], line);
                let part_stamp = parse_flag(tokens[4], line);
                let mut stamps = Vec::new();
                for partner in 0..partners {
                    stamps.push((
                        parse_flag(tokens[5 + 2 * partner], line),
                        parse_flag(tokens[6 + 2 * partner], line),
                    ));
                }
                let ncolliders: usize = tokens[flags_end]
                    .parse()
                    .unwrap_or_else(|e| panic!("collider count in {line:?}: {e}"));
                let end = flags_end + 1 + 5 * ncolliders;
                assert_eq!(
                    tokens.len(),
                    end,
                    "{}: the strike line has trailing or missing tokens: {line:?}",
                    current.name
                );
                let mut colliders = Vec::new();
                for collider in 0..ncolliders {
                    let base = flags_end + 1 + 5 * collider;
                    colliders.push((
                        tokens[base]
                            .parse()
                            .unwrap_or_else(|e| panic!("collider id in {line:?}: {e}")),
                        parse_hex(tokens[base + 1], line) as u32,
                        parse_hex(tokens[base + 2], line) as u32,
                        parse_hex(tokens[base + 3], line) as u32,
                        parse_hex(tokens[base + 4], line) as u32,
                    ));
                }
                current.strikes.push(StrikeRow {
                    tick_age: parse_age(tokens[1], line),
                    own_group_age: parse_age(tokens[2], line),
                    own_stamp,
                    part_stamp,
                    stamps,
                    colliders,
                });
            }
            "send" => {
                let current = draft.as_mut().expect("a send outside a probe");
                current.sends.push(send_row(&tokens, line));
            }
            other => panic!("unparsed fixture line {other:?}: {line:?}"),
        }
    }
    if let Some(done) = draft {
        finish(done, &mut probes);
    }
    assert!(!part_part.is_empty(), "the fixture carries no pair table");
    assert!(!terrain.is_empty(), "the fixture carries no terrain table");
    Case {
        part_part,
        terrain,
        probes,
    }
}

/// The sound fields onto a fresh blank part, the recording's identity and the
/// fixture flag bits. The group position and shape only need to admit: the
/// contact positions the strikes carry are what the sends report.
fn build_part(row: &PartRow, uuid: Uuid) -> crate::objects::ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.owner_id = Uuid::from_u128(SOUND_OWNER);
    part.material = row.material as u8;
    part.collision_sound = row.sound.unwrap_or(Uuid::nil());
    part.collision_sound_type = row.sound_type;
    part.collision_sound_volume = f32::from_bits(row.volume_bits);
    let mut flags = 0u32;
    if row.flags & 1 != 0 {
        flags |= crate::prim_flags::PHYSICS;
    }
    if row.flags & 2 != 0 {
        flags |= crate::stored_scene::VOLUME_DETECT;
    }
    part.flags = flags;
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part
}

fn set_clock(scene: &Scene, now_ms: Option<i64>) {
    *scene
        .collision_clock
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = now_ms;
}

fn set_part_tick(scene: &Scene, local_id: u32, tick: i32) {
    let mut state = scene.objects.part_sound_state(local_id);
    state.last_col_sound_sent_time = Some(tick);
    scene.objects.set_part_sound_state(local_id, state);
}

/// The pin's `Age`: the part tick is `tick - tickAge` and the group stamp is
/// `0.0` or `now - age`. `Keep` applies nothing, and only a strike after the
/// first may carry it (the guard in `replay_probe`).
fn apply_tick_age(scene: &Scene, local_id: u32, age: AgeCol) {
    let tick = match age {
        AgeCol::Keep => return,
        AgeCol::Dash => tick_mask(T0_MS).wrapping_sub(-1),
        AgeCol::Aged(millis) => tick_mask(T0_MS).wrapping_sub(millis as i32),
    };
    set_part_tick(scene, local_id, tick);
}

fn apply_group_age(scene: &Scene, root: u32, age: AgeCol) {
    let stamp = match age {
        AgeCol::Keep => return,
        AgeCol::Dash => 0.0,
        AgeCol::Aged(millis) => T0_MS as f64 - millis as f64,
    };
    scene.objects.set_group_collision_stamp(root, stamp);
}

fn replay_probe(probe: &Probe) {
    let name = &probe.name;
    // The groups in the recording's order: the struck part first, then the
    // partners by their recorded local ids.
    let mut groups = vec![crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![build_part(&probe.struck, Uuid::from_u128(SOUND_PART))],
    }];
    for other in &probe.others {
        let uuid = match other.local_id {
            2 => SOUND_PARTNER,
            3 => SOUND_PARTNER_THREE,
            recorded => panic!("{name}: the fixture names an unmodelled partner {recorded}"),
        };
        groups.push(crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![build_part(&other.part, Uuid::from_u128(uuid))],
        });
    }
    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    scene.region_handle = HANDLE;
    set_clock(&scene, Some(T0_MS));

    // The recorded local ids against the admitted ones: `admit` assigns in the
    // group order, so the map is the identity — asserted, not assumed.
    let struck = scene.objects.groups[0].parts[0].local_id;
    assert_eq!(struck, 1, "{name}: the struck group admits first");
    let mut partner_ids = Vec::new();
    for (index, other) in probe.others.iter().enumerate() {
        let group = &scene.objects.groups[1 + index];
        let expected = match other.local_id {
            2 => SOUND_PARTNER,
            3 => SOUND_PARTNER_THREE,
            recorded => panic!("{name}: partner {recorded} is not modelled"),
        };
        assert_eq!(
            group.parts[0].uuid,
            Uuid::from_u128(expected),
            "{name}: partner {index} is not the recorded one"
        );
        let assigned = group.parts[0].local_id;
        assert_eq!(
            assigned, other.local_id,
            "{name}: partner {index} admits at its recorded id"
        );
        partner_ids.push(assigned);
    }
    assert!(
        scene.objects.parts_of(struck).is_some(),
        "{name}: the struck part resolves"
    );

    // The in-transit bit: the crossing mark the recording's `group.inTransit`
    // carried. A single-part group roots itself, so the crossing starts.
    if probe.struck.flags & 4 != 0 {
        assert!(
            scene.objects.begin_crossing(struck).is_some(),
            "{name}: the struck crossing starts"
        );
    }
    for (index, other) in probe.others.iter().enumerate() {
        if other.part.flags & 4 != 0 {
            assert!(
                scene.objects.begin_crossing(partner_ids[index]).is_some(),
                "{name}: partner {index} crosses"
            );
        }
    }

    let agent = Uuid::from_u128(0x6111_0001);
    let feed = open_stored_viewer(&mut scene, agent);
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at(WATCHER_POSE), false, serials()),
    );

    for (si, strike) in probe.strikes.iter().enumerate() {
        let prefix = format!("{name} strike {si}");
        if si == 0 {
            // The first strike applies the oracle's one `Age` call: no column
            // may be `keep`, which would read a stamp the pin never left unset.
            assert!(
                !matches!(strike.tick_age, AgeCol::Keep),
                "{prefix}: the first strike cannot keep a tick"
            );
            assert!(
                !matches!(strike.own_group_age, AgeCol::Keep),
                "{prefix}: the first strike cannot keep a group stamp"
            );
        }
        apply_tick_age(&scene, struck, strike.tick_age);
        apply_group_age(&scene, struck, strike.own_group_age);
        if si == 0 {
            for (index, other) in probe.others.iter().enumerate() {
                assert!(
                    !matches!(other.tick_age, AgeCol::Keep),
                    "{prefix}: the first strike cannot keep a partner tick"
                );
                assert!(
                    !matches!(other.group_age, AgeCol::Keep),
                    "{prefix}: the first strike cannot keep a partner group stamp"
                );
                apply_tick_age(&scene, partner_ids[index], other.tick_age);
                apply_group_age(&scene, partner_ids[index], other.group_age);
            }
        }

        // The pre-stamps the flag columns compare against.
        let pre_group = scene.objects.group_collision_stamp(struck);
        let pre_tick = scene
            .objects
            .part_sound_state(struck)
            .last_col_sound_sent_time;
        let pre_partner_groups: Vec<Option<f64>> = partner_ids
            .iter()
            .map(|id| scene.objects.group_collision_stamp(*id))
            .collect();
        let pre_partner_ticks: Vec<Option<i32>> = partner_ids
            .iter()
            .map(|id| scene.objects.part_sound_state(*id).last_col_sound_sent_time)
            .collect();

        let colliders: Vec<(u32, ferroan_physics::KeptContact)> = strike
            .colliders
            .iter()
            .map(|(id, speed, x, y, z)| {
                (
                    *id,
                    ferroan_physics::KeptContact {
                        position: [f32::from_bits(*x), f32::from_bits(*y), f32::from_bits(*z)],
                        normal: [0.0, 0.0, 1.0],
                        relative_speed: f32::from_bits(*speed),
                        feet: true,
                    },
                )
            })
            .collect();
        scene.collision_sound(
            &ferroan_physics::Delivery {
                prim: struck,
                colliders,
                avatar: false,
            },
            None,
        );

        // The stamp flags: the field changed during the strike, read back the
        // same way the oracle read its pre-captures.
        assert_eq!(
            scene.objects.group_collision_stamp(struck) != pre_group,
            strike.own_stamp,
            "{prefix}: the struck group's stamp flag"
        );
        assert_eq!(
            scene
                .objects
                .part_sound_state(struck)
                .last_col_sound_sent_time
                != pre_tick,
            strike.part_stamp,
            "{prefix}: the struck part's tick flag"
        );
        assert_eq!(
            strike.stamps.len(),
            partner_ids.len(),
            "{prefix}: the partner flag pairs and the partners disagree"
        );
        for (index, (other_group, partner_tick)) in strike.stamps.iter().enumerate() {
            assert_eq!(
                scene.objects.group_collision_stamp(partner_ids[index])
                    != pre_partner_groups[index],
                *other_group,
                "{prefix}: partner {index}'s group stamp flag"
            );
            assert_eq!(
                scene
                    .objects
                    .part_sound_state(partner_ids[index])
                    .last_col_sound_sent_time
                    != pre_partner_ticks[index],
                *partner_tick,
                "{prefix}: partner {index}'s tick flag"
            );
        }
    }

    let sounds = sounds_in(&feed);
    assert_eq!(
        sounds.len(),
        probe.plays,
        "{name}: the recorded play count, got {sounds:?}"
    );
    assert_eq!(
        sounds.len(),
        probe.sends.len(),
        "{name}: the recorded send rows"
    );
    for (send, packet) in probe.sends.iter().zip(&sounds) {
        assert_send(name, send, packet);
    }
}

#[test]
fn the_recorded_tables_are_the_ported_tables() {
    let case = parse_case();
    let flat: Vec<Uuid> = PART_PART.iter().flatten().copied().collect();
    assert_eq!(
        flat, case.part_part,
        "the 49 pair ids, row-major, are the pin's literals"
    );
    assert_eq!(
        TERRAIN_PART.to_vec(),
        case.terrain,
        "the seven terrain ids are the pin's literals"
    );
}

#[test]
fn every_recorded_collision_sound_probe_replays() {
    let case = parse_case();
    assert!(
        case.probes.len() >= 63,
        "the recording carries {} probes",
        case.probes.len()
    );
    for probe in &case.probes {
        replay_probe(probe);
    }
}

// ---------------------------------------------------------------------------
// Q842b3 (P4.20d2c): the second `case` of the same recording
// ---------------------------------------------------------------------------

/// The avatar's own local id, which no row of the recording names. The oracle
/// calls `PhysicsCollisionUpdate` on the presence directly, and
/// `NewPresence` builds it with `RuntimeHelpers.GetUninitializedObject`, so
/// `ScenePresence.LocalId` never ran its initializer and carries no recorded
/// value. [`Scene::avatar_collision_update`] reads `Delivery.prim` only to find
/// the seat, and no probe's collider names 1, so the replay gives it that and
/// asserts the seat resolves rather than assuming it. Shared with
/// [`super::collision_sound_behaviors`], whose parcel-gate rig seats its avatar
/// the same way: the two rigs must not name a part with the id they give the
/// avatar, and a change to the worker's numbering should break both at once
/// rather than only one.
pub(super) const AVATAR_LOCAL_ID: u32 = 1;

/// The avatar the recording's presence stands for, distinct from the prim case's
/// watcher: no feed can be shared between the two cases by accident, and a send
/// this case records cannot have come from that one.
const AVATAR_AGENT: u128 = 0x6111_0002;

/// Where the avatar door's row starts in the flattened [`PART_PART`].
/// `CollisionSounds.AvatarCollisionSound` fixes `thisMaterial` at Flesh (4) and
/// indexes `m_PartPart[thisMatScaled + otherMaterial]` with
/// `thisMatScaled = AVATAR_MATERIAL * MaxMaterials` (262, 264, 320), so the seven
/// ids it can send at all are this row and no other. [`PART_PART`] holds the
/// same table nested 7×7, so the flat offset is the row index times the table's
/// width, and the width comes from the table itself rather than from the private
/// `MaxMaterials`. The test below checks the slice against the row the oracle
/// read back off the pinned `m_PartPart` by reflection, which is flat.
fn flesh_row() -> usize {
    usize::from(crate::collision_sounds::AVATAR_MATERIAL) * PART_PART[0].len()
}

/// The uuid the recording gives a partner by its local id. `CAvatarSoundCase.Partner`
/// hands `CSoundCase.NewPart` the id it wants and registers the part under it,
/// so the ids the rows name are the ids the scene resolves.
fn partner_uuid(local_id: u32, name: &str) -> Uuid {
    match local_id {
        2 => Uuid::from_u128(SOUND_PARTNER),
        3 => Uuid::from_u128(SOUND_PARTNER_THREE),
        recorded => panic!("{name}: the fixture names an unmodelled partner {recorded}"),
    }
}

/// One `part other` row of the avatar case: the prim case's five sound columns
/// plus the `fresh` flag, and without its two age columns, which the avatar
/// door's list never reads. `CSoundCase.NewPart` gives every part it builds the
/// physics flag and the recording's owner, so those are fixed and the row
/// carries no column for them.
#[derive(Clone, Debug)]
struct AvatarOtherRow {
    local_id: u32,
    part: PartRow,
    /// The group's collision-sound stamp the recording installed: now when
    /// fresh, the prim case's `0.0` otherwise (`CollisionOracle.cs` 1968-1975).
    /// Nothing on the avatar path reads it, which is what makes `no-group-throttle`
    /// a witness on this side too — a port that borrowed the prim door's
    /// `CollisionSoundThrottled` would refuse that probe and move nothing else.
    fresh: bool,
}

/// A `last` or `state` row: the pair the pin commits at 7364-7365 (7354-7355 at
/// Pin9), read back off the presence.
#[derive(Clone, Debug, PartialEq)]
struct StateRow {
    land: bool,
    colliders: Vec<u32>,
}

/// One strike: the age the recording applied to every partner's tick, the
/// contact set it delivered, the sends it produced and the pair it committed.
/// The recording emits them in that order and closes every strike with a
/// `state` row, so a truncated block cannot leave a strike half-recorded.
#[derive(Clone, Debug)]
struct AvatarStrike {
    tick_age: AgeCol,
    /// (collider id, speed bits, x, y, z bits), in the recording's order.
    colliders: Vec<(u32, u32, u32, u32, u32)>,
    sends: Vec<SendRow>,
    state: StateRow,
}

#[derive(Clone, Debug)]
struct AvatarProbe {
    name: String,
    plays: usize,
    last: StateRow,
    others: Vec<AvatarOtherRow>,
    strikes: Vec<AvatarStrike>,
}

#[derive(Clone, Debug)]
struct AvatarCase {
    part_part: Vec<Uuid>,
    flesh: Vec<Uuid>,
    probes: Vec<AvatarProbe>,
}

/// The header's counts against the rows, as [`finish`] does for the prim case.
/// `state_rows` counts the `state` lines seen, so the next `strike` can require
/// that every strike already read was closed and the header can require that
/// none was left open.
struct AvatarDraft {
    name: String,
    plays: usize,
    nstrikes: usize,
    nparts: usize,
    last: StateRow,
    others: Vec<AvatarOtherRow>,
    strikes: Vec<AvatarStrike>,
    state_rows: usize,
}

fn finish_avatar(draft: AvatarDraft, probes: &mut Vec<AvatarProbe>) {
    let name = &draft.name;
    assert_eq!(
        draft.others.len(),
        draft.nparts,
        "{name}: the partner rows and the header disagree"
    );
    assert_eq!(
        draft.strikes.len(),
        draft.nstrikes,
        "{name}: the strike rows and the header disagree"
    );
    assert_eq!(
        draft.state_rows, draft.nstrikes,
        "{name}: a strike was left without its state row"
    );
    assert!(!draft.strikes.is_empty(), "{name}: no strikes");
    let sends: usize = draft.strikes.iter().map(|strike| strike.sends.len()).sum();
    assert_eq!(
        sends, draft.plays,
        "{name}: the send rows and the play count disagree"
    );
    probes.push(AvatarProbe {
        name: draft.name,
        plays: draft.plays,
        last: draft.last,
        others: draft.others,
        strikes: draft.strikes,
    });
}

fn parse_state(tokens: &[&str], line: &str) -> StateRow {
    let count: usize = tokens[2]
        .parse()
        .unwrap_or_else(|e| panic!("state count in {line:?}: {e}"));
    assert_eq!(
        tokens.len(),
        3 + count,
        "the state line has trailing or missing tokens: {line:?}"
    );
    StateRow {
        land: parse_flag(tokens[1], line),
        colliders: tokens[3..]
            .iter()
            .map(|token| {
                token
                    .parse()
                    .unwrap_or_else(|e| panic!("collider id in {line:?}: {e}"))
            })
            .collect(),
    }
}

fn parse_avatar_case() -> AvatarCase {
    let lines: Vec<&str> = FIXTURE.lines().collect();
    let start = lines
        .iter()
        .position(|line| *line == "case avatar-collision-sound")
        .expect("the fixture carries the avatar-collision-sound case");
    let mut part_part = Vec::new();
    let mut flesh = Vec::new();
    let mut probes = Vec::new();
    let mut draft: Option<AvatarDraft> = None;
    for line in &lines[start + 1..] {
        if let Some(rest) = line.strip_prefix("case ") {
            assert!(!rest.is_empty(), "an empty case name: {line:?}");
            break;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(first) = tokens.first() else {
            continue;
        };
        match *first {
            "source" => {}
            "table" => {
                assert!(draft.is_none(), "a table inside a probe: {line:?}");
                let uuids: Vec<Uuid> = tokens[2..]
                    .iter()
                    .map(|token| parse_uuid(token, line))
                    .collect();
                match tokens[1] {
                    "part_part" => {
                        assert_eq!(uuids.len(), 49, "the pair table: {line:?}");
                        part_part = uuids;
                    }
                    "flesh" => {
                        assert_eq!(uuids.len(), 7, "the flesh row: {line:?}");
                        flesh = uuids;
                    }
                    other => panic!("unknown table {other:?}"),
                }
            }
            "csound" => {
                assert_eq!(tokens.len(), 5, "the csound line: {line:?}");
                if let Some(done) = draft.take() {
                    finish_avatar(done, &mut probes);
                }
                draft = Some(AvatarDraft {
                    name: tokens[1].to_owned(),
                    plays: tokens[2]
                        .parse()
                        .unwrap_or_else(|e| panic!("plays in {line:?}: {e}")),
                    nstrikes: tokens[3]
                        .parse()
                        .unwrap_or_else(|e| panic!("strikes in {line:?}: {e}")),
                    nparts: tokens[4]
                        .parse()
                        .unwrap_or_else(|e| panic!("parts in {line:?}: {e}")),
                    last: StateRow {
                        land: false,
                        colliders: Vec::new(),
                    },
                    others: Vec::new(),
                    strikes: Vec::new(),
                    state_rows: 0,
                });
            }
            "last" => {
                let current = draft.as_mut().expect("a last row outside a probe");
                // `CAvatarSoundCase.Last` installs the pair before the first
                // strike and records what it installed, so the row comes first.
                assert!(
                    current.others.is_empty() && current.strikes.is_empty(),
                    "{}: the last row installs before anything else: {line:?}",
                    current.name
                );
                current.last = parse_state(&tokens, line);
            }
            "part" => {
                let current = draft.as_mut().expect("a part row outside a probe");
                assert_eq!(
                    tokens[1], "other",
                    "the avatar case has no struck part: {line:?}"
                );
                assert_eq!(tokens.len(), 8, "the part other line: {line:?}");
                current.others.push(AvatarOtherRow {
                    local_id: tokens[2]
                        .parse()
                        .unwrap_or_else(|e| panic!("local id in {line:?}: {e}")),
                    part: PartRow {
                        material: tokens[3]
                            .parse()
                            .unwrap_or_else(|e| panic!("material in {line:?}: {e}")),
                        sound_type: tokens[4]
                            .parse()
                            .unwrap_or_else(|e| panic!("sound type in {line:?}: {e}")),
                        sound: (tokens[5] != "-").then(|| parse_uuid(tokens[5], line)),
                        volume_bits: parse_hex(tokens[6], line) as u32,
                        // `CSoundCase.NewPart` sets `PrimFlags.Physics` on every
                        // part it builds and the row carries no flag column, so
                        // bit 0 is the only one set.
                        flags: 1,
                    },
                    fresh: parse_flag(tokens[7], line),
                });
            }
            "strike" => {
                let current = draft.as_mut().expect("a strike outside a probe");
                let name = current.name.clone();
                assert!(
                    current.state_rows == current.strikes.len(),
                    "{name}: two strikes before the first one's state row: {line:?}"
                );
                let tick_age = parse_age(tokens[1], line);
                if current.strikes.is_empty() {
                    // The first strike applies the oracle's one `Age` call
                    // (`CollisionOracle.cs` 1993-1998), so a `keep` there reads
                    // the stamp the part was born with: the pin stamps every part
                    // at `Util.EnvironmentTickCount()` (465) and drops a
                    // collision inside 200 ms of that, while Ferroan's
                    // `PartSoundState.last_col_sound_sent_time` is `None` and
                    // plays — a difference Q611 recorded and the probes never
                    // observe. `empty-update-clears` is the one probe that keeps
                    // on its first strike, and it delivers no collider, so the
                    // tick is never read and the difference stays unobserved.
                    let ncolliders: usize = tokens[2]
                        .parse()
                        .unwrap_or_else(|e| panic!("collider count in {line:?}: {e}"));
                    assert!(
                        !matches!(tick_age, AgeCol::Keep) || ncolliders == 0,
                        "{name}: a first strike that keeps a tick must deliver nothing: {line:?}"
                    );
                }
                let ncolliders: usize = tokens[2]
                    .parse()
                    .unwrap_or_else(|e| panic!("collider count in {line:?}: {e}"));
                let end = 2 + 1 + 5 * ncolliders;
                assert_eq!(
                    tokens.len(),
                    end,
                    "{name}: the strike line has trailing or missing tokens: {line:?}"
                );
                let mut colliders = Vec::new();
                for collider in 0..ncolliders {
                    let base = 3 + 5 * collider;
                    colliders.push((
                        tokens[base]
                            .parse()
                            .unwrap_or_else(|e| panic!("collider id in {line:?}: {e}")),
                        parse_hex(tokens[base + 1], line) as u32,
                        parse_hex(tokens[base + 2], line) as u32,
                        parse_hex(tokens[base + 3], line) as u32,
                        parse_hex(tokens[base + 4], line) as u32,
                    ));
                }
                current.strikes.push(AvatarStrike {
                    tick_age,
                    colliders,
                    sends: Vec::new(),
                    state: StateRow {
                        land: false,
                        colliders: Vec::new(),
                    },
                });
            }
            "send" => {
                let strike = draft
                    .as_mut()
                    .expect("a send row outside a probe")
                    .strikes
                    .last_mut()
                    .expect("a send row before any strike");
                strike.sends.push(send_row(&tokens, line));
            }
            "state" => {
                let current = draft.as_mut().expect("a state row outside a probe");
                assert!(
                    current.state_rows < current.strikes.len(),
                    "{}: two state rows for one strike: {line:?}",
                    current.name
                );
                current.state_rows += 1;
                let state = parse_state(&tokens, line);
                current
                    .strikes
                    .last_mut()
                    .expect("a state row before any strike")
                    .state = state;
            }
            other => panic!("unparsed fixture line {other:?}: {line:?}"),
        }
    }
    if let Some(done) = draft {
        finish_avatar(done, &mut probes);
    }
    assert!(!part_part.is_empty(), "the fixture carries no pair table");
    assert!(!flesh.is_empty(), "the fixture carries no flesh row");
    AvatarCase {
        part_part,
        flesh,
        probes,
    }
}

/// The pair the recording read back off the presence after a strike.
fn avatar_state(scene: &Scene, agent: Uuid) -> StateRow {
    let avatar = scene.presences.get(&agent).expect("the presence");
    StateRow {
        land: avatar.last_land_collide,
        colliders: avatar.last_colliders.clone(),
    }
}

fn replay_avatar_probe(probe: &AvatarProbe) {
    let name = &probe.name;
    let expected: Vec<u32> = probe.others.iter().map(|other| other.local_id).collect();
    let mut groups = Vec::new();
    for other in &probe.others {
        groups.push(crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![build_part(&other.part, partner_uuid(other.local_id, name))],
        });
    }
    // The recorded local ids, handed out by the caller's allocator. The avatar is
    // not a part, so no group takes the id the prim case gives its struck part,
    // and the ids the recording names are the ids the scene must resolve.
    let mut next = 0usize;
    let mut scene = object_scene_with(
        groups,
        crate::culling::settings(false, false, 5000.0, 32.0),
        || {
            let id = expected[next];
            next += 1;
            id
        },
    );
    assert_eq!(
        next,
        expected.len(),
        "{name}: the allocator ran out or over-ran the partner rows"
    );
    scene.region_handle = HANDLE;
    set_clock(&scene, Some(T0_MS));
    for (index, other) in probe.others.iter().enumerate() {
        let group = &scene.objects.groups[index];
        assert_eq!(
            group.parts[0].uuid,
            partner_uuid(other.local_id, name),
            "{name}: partner {index} is not the recorded one"
        );
        assert_eq!(
            group.parts[0].local_id, other.local_id,
            "{name}: partner {index} admits at its recorded id"
        );
        assert!(
            scene.objects.parts_of(other.local_id).is_some(),
            "{name}: partner {index} resolves"
        );
        // `CollisionOracle.cs` 1973: the group's collision-sound stamp, installed
        // once per probe. `fresh` puts it at now, which is the state a part that
        // had just played would be in.
        scene.objects.set_group_collision_stamp(
            other.local_id,
            if other.fresh { T0_MS as f64 } else { 0.0 },
        );
    }

    let agent = Uuid::from_u128(AVATAR_AGENT);
    let feed = open_stored_viewer(&mut scene, agent);
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at(WATCHER_POSE), false, serials()),
    );
    // The seat the delivery is looked up through: the frame thread's half of
    // `JoltScene._avatars`, keyed by the presence that owns it.
    scene.characters.insert(
        agent,
        crate::frame::character::CharacterSeat::asked(AVATAR_LOCAL_ID, WATCHER_POSE, 0),
    );
    assert!(
        scene
            .characters
            .values()
            .any(|seat| seat.local_id == AVATAR_LOCAL_ID),
        "{name}: the seat the delivery names resolves"
    );
    assert!(
        scene.objects.parts_of(AVATAR_LOCAL_ID).is_none(),
        "{name}: the avatar is not a part, so the seat cannot resolve one"
    );
    // The pair the recording installed before the first strike
    // (`CollisionOracle.cs` 1956-1962).
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .last_colliders = probe.last.colliders.clone();
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .last_land_collide = probe.last.land;

    // The header's play count against everything the rig heard across the probe.
    let mut heard = 0usize;
    for (si, strike) in probe.strikes.iter().enumerate() {
        let prefix = format!("{name} strike {si}");
        // The oracle ages every partner's tick once per strike
        // (`CollisionOracle.cs` 1993-1998); `keep` carries the stamp the previous
        // strike left, which is what makes the 200 ms part window observable
        // across strikes rather than only within one.
        for other in &probe.others {
            apply_tick_age(&scene, other.local_id, strike.tick_age);
        }
        let colliders: Vec<(u32, ferroan_physics::KeptContact)> = strike
            .colliders
            .iter()
            .map(|(id, speed, x, y, z)| {
                (
                    *id,
                    ferroan_physics::KeptContact {
                        position: [f32::from_bits(*x), f32::from_bits(*y), f32::from_bits(*z)],
                        normal: [0.0, 0.0, 1.0],
                        relative_speed: f32::from_bits(*speed),
                        feet: true,
                    },
                )
            })
            .collect();
        // An id the scene does not resolve is the probe's point, not a mistake:
        // asserted here so a typo in the fixture cannot pass as one.
        for (id, _) in &colliders {
            if !expected.contains(id) {
                assert!(
                    scene.objects.parts_of(*id).is_none(),
                    "{prefix}: collider {id} is not a recorded partner"
                );
            }
        }
        scene.avatar_collision_update(&ferroan_physics::Delivery {
            prim: AVATAR_LOCAL_ID,
            colliders,
            avatar: true,
        });

        // The sends this strike produced, which is how the oracle captures them
        // too (`CollisionOracle.cs` 1999 and 2015-2018).
        let sounds = sounds_in(&feed);
        heard += sounds.len();
        assert_eq!(
            sounds.len(),
            strike.sends.len(),
            "{prefix}: the sends this strike produced"
        );
        for (send, packet) in strike.sends.iter().zip(&sounds) {
            assert_send(name, send, packet);
        }
        assert_eq!(
            avatar_state(&scene, agent),
            strike.state,
            "{prefix}: the pair the strike committed"
        );
    }
    assert_eq!(heard, probe.plays, "{name}: the recorded play count");
}

#[test]
fn the_recorded_flesh_row_is_the_ported_one() {
    let case = parse_avatar_case();
    let flat: Vec<Uuid> = PART_PART.iter().flatten().copied().collect();
    assert_eq!(
        flat, case.part_part,
        "the 49 pair ids, row-major, are the pin's literals"
    );
    let row = flesh_row();
    assert_eq!(
        flat[row..row + PART_PART[0].len()],
        case.flesh,
        "the avatar door reads the flesh row of the same table, and the oracle \
         read it back off the pinned m_PartPart by reflection"
    );
}

#[test]
fn every_recorded_avatar_collision_sound_probe_replays() {
    let case = parse_avatar_case();
    assert!(
        case.probes.len() >= 38,
        "the recording carries {} probes",
        case.probes.len()
    );
    for probe in &case.probes {
        replay_avatar_probe(probe);
    }
}
