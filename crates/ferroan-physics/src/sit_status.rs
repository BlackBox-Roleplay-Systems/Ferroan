// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs
//   (LogHeader, line 54; the shared console dispatch, lines 665-687; the
//    sitstatus arm, lines 762-766; SitStatus, lines 921-954)
//   and
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs
//   (IsSupported and IsSliding, lines 80-81; the LocalID the constructor
//    stores, line 100; the drain that writes Position, Velocity and the two
//    ground flags, lines 180-194; the Position getter, lines 281-283)
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// The six presence reads of 933-937 are JoltScene.cs's own call sites. The
// properties they answer are ScenePresence.cs's (PhysicsActor 563-585,
// AbsolutePosition 784-822, IsChildAgent 1001, ParentID 1006, IsSatOnObject
// 1019, ParentPart 1027) and this port copies none of that code: it takes the
// reads through `ScenePresence`, which already carries them, so that file's
// BSD notice is not restated here, as in `sensor_query` and `avatar_status`.
// This port remains available under MPL-2.0 and forms part of Ferroan's
// MIT-licensed work.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0

//! `jolt sitstatus` — the seated-versus-physics-presence diagnostic.
//!
//! `SitStatus` (`JoltScene.cs` 921–954) answers the one invariant the sit
//! transition rests on — a seated avatar has no physics body — by printing
//! both halves of it side by side. It answers the missing-scene line (923),
//! builds `byId` from `_avatars.Values` keyed by the character's `LocalID`
//! (925–927), prints the header with the step and the raw live-character
//! count (930), walks `GetScenePresences` skipping child agents and counting
//! roots (931–934), and prints one block per root: the identity line (945),
//! the character line when the root has one (946–947), and the verdict
//! (948). The two closing arms (950–953) are the no-root line when the walk
//! counted nothing and the SEATED legend otherwise.
//!
//! The two counts in the text are the pin's raw ones and they are not the
//! same number. The header carries `byId.Count`, the count of **distinct
//! LocalIDs** over the characters (925–927, 930), so a character whose id
//! matches no presence raises it and a second character carrying an id
//! already in the map raises it once. The closer keys off `roots`, the
//! presences the walk counted (934, 950), which a child agent never raises
//! (933). A region holding only a child agent therefore prints a header
//! counting one character and the no-root line; [the fixture] pins that.
//!
//! `seated` is `IsSatOnObject`, the parent comparison (935,
//! `ScenePresence.cs` 1019), and `pos=` is `AbsolutePosition` (937). The
//! verdict is the four-way choice of 939–943 and is the pin's own wording,
//! including the FAIL arm that names the bug the diagnostic exists to catch.
//!
//! The name is interpolated raw (945 escapes nothing) and the single argument
//! `Output` is `Console.WriteLine(format)` and not `string.Format`
//! (`ConsoleBase.cs` 82–85), so a brace or an apostrophe in a name stays
//! literal. The pin filters no control character either; the fixture's
//! odd-name case carries the printable odd characters and the capture
//! refuses a name carrying a control character rather than record one the
//! capturing console would have folded.
//!
//! Every number prints through [`fmt_fixed`], the .NET `"0.N"` formatter the
//! terrain probes measured against the pinned runtime, and every flag through
//! [`yes_no`]. The dispatch lines are the shared ones (665–687): the
//! missing-backend line before the stamp (674–675), the region stamp at the
//! root prompt (686–687), and the `no scene.` line after the stamp, which is
//! the handler's own (923). The region refusal (`WrongConsoleScene`,
//! 669–670) belongs to P3.27 and is not modelled here.
//!
//! `SitStatus` takes no backend parameter and makes no backend call: it reads
//! the two tables and the characters' stored state and nothing else, so
//! `backend_present` is the dispatch's own check and the report touches no
//! body. No wall-clock field is in the text, so none is masked. The step,
//! the presence order and the character order arrive in one call, so the
//! header's count and every row below it belong to one frame; a caller that
//! read them at two instants would print a count that matches no walk.
//!
//! The pin caps neither table. Ferroan bounds both at
//! [`MAX_REPORTED_SIT_AVATARS`], the region's avatar population and the same
//! figure `avatar_status` already carries for the character table,
//! and refuses a caller past it with `physics.sit-status-avatars`
//! (docs/LIMITS.md). No command is added to the Ferroan console: the name is
//! registered (Q175) and the console wiring for the body queries is a later
//! row, as `vehicle_status` is.
//!
//! [the fixture]: ../../../fixtures/jolt-file/sit-status/result.txt

use std::collections::HashMap;

use ferroan_diag::{Kind as LimitKind, PHYSICS_SIT_STATUS_AVATARS, refuse};

use crate::console_cmds::SCENE;
use crate::sensor_query::{ScenePresence, yes_no};
use crate::terrain_probe::fmt_fixed;

/// Avatars one `jolt sitstatus` report may hold.
///
/// The pin reads two tables and caps neither: `_avatars.Values` (925–927) and
/// `GetScenePresences()` (931). Both are the region's avatar population, so
/// one bound covers both, at the depth `avatar_status` already
/// carries for the same character table.
pub const MAX_REPORTED_SIT_AVATARS: usize = 256;

/// One live physics character as `SitStatus` reads it: the identity the
/// `byId` map is keyed by (925–927, 936) and the four values the character
/// line prints (947) — `Position.Z`, the two drained ground flags and
/// `Velocity.Z` (`JoltCharacter.cs` 281–283, 80–81, and the drain at
/// 180–194). The name is the presence's, not the character's: 947 prints
/// nothing of the character's own name.
#[derive(Clone, Debug)]
pub struct SitCharacter {
    /// `jc.LocalID` (925–927): the key `byId` is built under, so a second
    /// character carrying one already in the map overwrites it.
    pub local_id: u32,
    /// `jc.Position.Z` (947): the drain writes `_position` directly
    /// (`JoltCharacter.cs` 180–194) and the getter answers it (281–283).
    pub position_z: f32,
    /// `jc.IsSupported` (947): `JoltCharacter.cs` 80, written by the drain.
    pub supported: bool,
    /// `jc.IsSliding` (947): `JoltCharacter.cs` 81, written by the drain.
    pub sliding: bool,
    /// `jc.Velocity.Z` (947): written by the drain at `JoltCharacter.cs`
    /// 180–194.
    pub velocity_z: f32,
}

/// `SitStatus` (`JoltScene.cs` 921–954) over one frame's step, presence order
/// and character order.
///
/// `scene` is `None` for the JoltScene with no OpenSim scene attached (923),
/// which answers after the dispatch's stamp and reads neither table.
/// `root_prompt` is the console's scope (686–687), `backend_present` the
/// dispatch's own read of `_backend` (674–675), and `presences` the order
/// `Scene.GetScenePresences()` yields (`Scene.cs` 5659). A caller past
/// [`MAX_REPORTED_SIT_AVATARS`] in either table is refused with
/// `physics.sit-status-avatars` and answers no line.
#[must_use]
pub fn sit_status(
    region: &str,
    root_prompt: bool,
    backend_present: bool,
    scene: Option<&[ScenePresence]>,
    step: i64,
    characters: &[SitCharacter],
) -> Option<String> {
    // 674-675: read once, before the stamp.
    if !backend_present {
        return Some(format!("{SCENE} no backend."));
    }
    let Some(presences) = scene else {
        // 686-687 then 923: the stamp is the dispatch's and the no-scene line
        // the handler's, and the handler reads neither table before answering.
        let mut lines: Vec<String> = Vec::new();
        if root_prompt {
            lines.push(format!("{SCENE} --- region '{region}' ---"));
        }
        lines.push(format!("{SCENE} no scene."));
        return Some(lines.join("\n"));
    };

    // The pin caps neither table; Ferroan bounds both before it copies either.
    // A refusal answers no line, so the stamp above it never reaches the
    // console either.
    if presences.len() > MAX_REPORTED_SIT_AVATARS {
        refuse(
            PHYSICS_SIT_STATUS_AVATARS,
            LimitKind::Hard,
            MAX_REPORTED_SIT_AVATARS as u64,
            u64::try_from(presences.len()).unwrap_or(u64::MAX),
            "physics.sit-status",
        );
        return None;
    }
    if characters.len() > MAX_REPORTED_SIT_AVATARS {
        refuse(
            PHYSICS_SIT_STATUS_AVATARS,
            LimitKind::Hard,
            MAX_REPORTED_SIT_AVATARS as u64,
            u64::try_from(characters.len()).unwrap_or(u64::MAX),
            "physics.sit-status",
        );
        return None;
    }

    // 925-927: keyed by the character's LocalID, so the last of a repeated id
    // wins and the header counts distinct ids rather than characters. The pin
    // enumerates `_avatars.Values`, so the order the caller hands the
    // characters decides which one that is.
    let mut by_id: HashMap<u32, &SitCharacter> = HashMap::new();
    for character in characters {
        by_id.insert(character.local_id, character);
    }

    let mut roots = 0usize;
    let mut lines: Vec<String> = Vec::new();
    if root_prompt {
        lines.push(format!("{SCENE} --- region '{region}' ---"));
    }
    // 930: the step and the raw distinct-id count.
    lines.push(format!(
        "{SCENE} sit status (step {step}, {} physics character(s) live):",
        by_id.len(),
    ));
    for presence in presences {
        // 933: a child agent is not a root and is not counted.
        if presence.is_child {
            continue;
        }
        // 934-937.
        roots += 1;
        let seated = presence.parent_id != 0;
        let found = by_id.get(&presence.local_id);
        let has_character = found.is_some();
        // 939-943: the pin's own four wordings, in the pin's own order.
        let verdict = match (seated, has_character) {
            (true, true) => {
                "FAIL: SEATED but a physics character is still alive (suspend did not take)"
            }
            (true, false) => {
                "PASS: SEATED -> character removed (no gravity / ground-detection / movement)"
            }
            (false, true) => "PASS: WALKING -> character present (walking model live)",
            (false, false) => {
                "note: not seated and no character (not yet physical / mid-transition)"
            }
        };
        // 945: the LocalID left-aligned at six, the name interpolated raw.
        lines.push(format!(
            "  id={:<6} '{}' seated={} parentId={} pos=({},{},{}) hasCharacter={}",
            presence.local_id,
            presence.name,
            yes_no(seated),
            presence.parent_id,
            fmt_fixed(presence.position[0], 2),
            fmt_fixed(presence.position[1], 2),
            fmt_fixed(presence.position[2], 3),
            yes_no(has_character),
        ));
        if let Some(character) = found {
            // 946-947.
            lines.push(format!(
                "        character: Z={} supported={} sliding={} vZ={}",
                fmt_fixed(character.position_z, 3),
                yes_no(character.supported),
                yes_no(character.sliding),
                fmt_fixed(character.velocity_z, 3),
            ));
        }
        // 948.
        lines.push(format!("        [{verdict}]"));
    }
    // 950-953.
    if roots == 0 {
        lines.push("  no root avatars in the region - log in first.".to_string());
    } else {
        lines.push(
            "  SEATED avatars have no physics body, so they CANNOT fall/slide - position is driven by the prim (scene-graph). Stand -> character re-created at release pos."
                .to_string(),
        );
    }
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    /// The step the fixture's header carries, read back out of it rather than
    /// hardcoded here: the header prints whatever the frame's step is, and a
    /// port that hardcoded one would still replay a fixture whose header
    /// recorded the other.
    const FALLBACK_STEP: i64 = -1;

    struct CaseRecord {
        console: String,
        scene: String,
        backend_present: bool,
        characters: Vec<CharacterRecord>,
        presences: Vec<PresenceRecord>,
    }

    /// One scripted character and the four values the pin's own members
    /// answered after it, as `calls.txt` records them.
    struct CharacterRecord {
        name: String,
        local_id: u32,
        position: [f32; 3],
        velocity: [f32; 3],
        supported: bool,
        sliding: bool,
        reported_local_id: u32,
        reported_position_z_bits: u32,
        reported_velocity_z_bits: u32,
        reported_supported: bool,
        reported_sliding: bool,
    }

    /// One scripted presence and the fields the pin's own members answered
    /// after it, including `AbsolutePosition` and `IsSatOnObject`.
    struct PresenceRecord {
        name: String,
        local_id: u32,
        position: [f32; 3],
        child: bool,
        parent_id: u32,
        reported_local_id: u32,
        reported_name: String,
        reported_position: [f32; 3],
        reported_child: bool,
        reported_parent_id: u32,
        reported_seated: bool,
    }

    /// The recorded fixture, replayed through the ported handler.
    #[test]
    fn sit_status_fixture_matches_the_pinned_handler() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/jolt-file");
        let manifest = std::fs::read_to_string(root.join("manifest.txt")).expect("manifest");
        assert!(
            manifest.lines().any(|line| line == "sit-status"),
            "the manifest does not name the sit-status fixture"
        );

        let calls = std::fs::read_to_string(root.join("sit-status/calls.txt")).expect("calls");
        let payload = std::fs::read_to_string(root.join("sit-status/result.txt")).expect("result");

        // The digest covers every byte before the digest line, so a hand edit
        // of any recorded body fails here rather than in one case.
        let Some(split) = payload.rfind("\ndigest ") else {
            panic!("the fixture carries no digest line");
        };
        let body = &payload[..split + 1];
        let recorded = payload[split + 1..]
            .strip_prefix("digest ")
            .and_then(|rest| rest.strip_suffix('\n'))
            .expect("a digest line");
        let digest = Sha256::digest(body.as_bytes());
        let spelled: String = digest.iter().map(|byte| format!("{byte:02X}")).collect();
        assert_eq!(
            spelled, recorded,
            "the fixture body is not the digest it carries"
        );
        // The header the oracle states about its own capture. The step is
        // read back out of it rather than repeated here, so a fixture edited
        // by hand fails here before it fails somewhere else.
        let head: Vec<&str> = body
            .lines()
            .take_while(|line| !line.starts_with("case "))
            .collect();
        assert_eq!(
            head.len(),
            10,
            "the header is not the ten lines the oracle states"
        );
        assert_eq!(
            head[..6],
            [
                "format 1",
                "source JoltScene.cs 921-954",
                "dispatch JoltScene.cs 665-687",
                "dispatch JoltScene.cs 762-766",
                "source ScenePresence.cs 563-585 784-822 1001 1006 1019 1027",
                "source JoltCharacter.cs 93-110 180-194",
            ],
            "the fixture does not open with its pinned structure"
        );
        let step: i64 = head[6]
            .strip_prefix("step ")
            .and_then(|rest| rest.parse().ok())
            .unwrap_or(FALLBACK_STEP);
        assert_ne!(step, FALLBACK_STEP, "the fixture carries no step");
        assert!(
            head[7].starts_with("region "),
            "the header's eighth line is not the region"
        );
        let region = header(&payload, "region ").expect("the fixture carries no region");
        assert_eq!(
            head[8], "native not_called",
            "the handler made a native call"
        );
        assert_eq!(
            head[9], "clock none",
            "the header states a clock it does not have"
        );

        let records = parse_cases(&payload);
        let inputs = parse_calls(&calls);
        assert_eq!(
            records.len(),
            inputs.len(),
            "the recorded text and the recorded setup do not cover the same cases"
        );
        assert_eq!(records.len(), 15, "the sit-status case count moved");

        for ((name, expected), (input, record)) in records.into_iter().zip(inputs) {
            assert_eq!(name, input, "the two fixtures disagree on a case name");
            assert!(
                !expected.contains('#'),
                "case {name} carries a masked figure, so the capture masked it"
            );

            // The pin's own read-backs are the scripted values bit for bit. A
            // character the constructor moved, a flag the drain did not leave
            // set, or a presence the scene replaced fails here instead of
            // recording a text the replay cannot rebuild.
            for character in &record.characters {
                assert_eq!(
                    character.reported_local_id, character.local_id,
                    "{}",
                    character.name
                );
                assert_eq!(
                    f32::from_bits(character.reported_position_z_bits),
                    character.position[2],
                    "{}",
                    character.name
                );
                assert_eq!(
                    f32::from_bits(character.reported_velocity_z_bits),
                    character.velocity[2],
                    "{}",
                    character.name
                );
                assert_eq!(
                    character.reported_supported, character.supported,
                    "{}",
                    character.name
                );
                assert_eq!(
                    character.reported_sliding, character.sliding,
                    "{}",
                    character.name
                );
            }
            for presence in &record.presences {
                assert_eq!(
                    presence.reported_local_id, presence.local_id,
                    "{}",
                    presence.name
                );
                assert_eq!(presence.reported_name, presence.name, "{}", presence.name);
                assert_eq!(
                    presence.reported_position, presence.position,
                    "{}",
                    presence.name
                );
                assert_eq!(presence.reported_child, presence.child, "{}", presence.name);
                assert_eq!(
                    presence.reported_parent_id, presence.parent_id,
                    "{}",
                    presence.name
                );
                assert_eq!(
                    presence.reported_seated,
                    presence.parent_id != 0,
                    "{}",
                    presence.name
                );
            }

            let scene: Option<Vec<ScenePresence>> = (record.scene != "null").then(|| {
                record
                    .presences
                    .iter()
                    .map(|presence| ScenePresence {
                        is_child: presence.child,
                        parent_id: presence.parent_id,
                        name: presence.name.clone(),
                        local_id: presence.local_id,
                        position: presence.position,
                    })
                    .collect()
            });
            // The read-backs are what the handler printed, so the replay feeds
            // them rather than the script; the assertions above are what make
            // the two the same.
            let characters: Vec<SitCharacter> = record
                .characters
                .iter()
                .map(|character| SitCharacter {
                    local_id: character.reported_local_id,
                    position_z: f32::from_bits(character.reported_position_z_bits),
                    supported: character.reported_supported,
                    sliding: character.reported_sliding,
                    velocity_z: f32::from_bits(character.reported_velocity_z_bits),
                })
                .collect();

            let report = sit_status(
                &region,
                record.console == "root",
                record.backend_present,
                scene.as_deref(),
                step,
                &characters,
            );
            let report = report.unwrap_or_else(|| panic!("case {name} answered no report"));
            assert_eq!(report, expected, "case {name}");
        }
    }

    /// The bound the pin does not have: a caller past the avatar admission is
    /// refused with the id and answers no line, for either table.
    #[test]
    fn the_report_refuses_past_the_avatar_admission() {
        let presence = ScenePresence {
            is_child: false,
            parent_id: 0,
            name: "Root".to_string(),
            local_id: 1,
            position: [0.0, 0.0, 0.0],
        };
        let character = SitCharacter {
            local_id: 1,
            position_z: 0.0,
            supported: true,
            sliding: false,
            velocity_z: 0.0,
        };
        let too_many_presences: Vec<ScenePresence> = (0..=MAX_REPORTED_SIT_AVATARS)
            .map(|_| presence.clone())
            .collect();
        let too_many_characters: Vec<SitCharacter> = (0..=MAX_REPORTED_SIT_AVATARS)
            .map(|_| character.clone())
            .collect();

        assert!(sit_status("North", true, true, Some(&too_many_presences), 1, &[]).is_none());
        assert!(
            sit_status(
                "North",
                true,
                true,
                Some(std::slice::from_ref(&presence)),
                1,
                &too_many_characters
            )
            .is_none()
        );
        // The admission itself is still reported, on both tables.
        let at_the_bound_presences: Vec<ScenePresence> = (0..MAX_REPORTED_SIT_AVATARS)
            .map(|index| ScenePresence {
                local_id: index as u32,
                ..presence.clone()
            })
            .collect();
        let at_the_bound_characters: Vec<SitCharacter> = (0..MAX_REPORTED_SIT_AVATARS)
            .map(|index| SitCharacter {
                local_id: index as u32,
                ..character.clone()
            })
            .collect();
        let at_bound = sit_status(
            "North",
            false,
            true,
            Some(&at_the_bound_presences),
            1,
            &at_the_bound_characters,
        )
        .expect("a report at the admission answers");
        assert!(at_bound.contains("(step 1, 256 physics character(s) live):"));
    }

    /// The two counts in the text are the pin's raw ones and they are not the
    /// same number: a character whose id matches no presence raises the
    /// header and nothing else, and a child agent raises neither.
    #[test]
    fn the_two_counts_are_the_pins_own_raw_ones() {
        let standing = ScenePresence {
            is_child: false,
            parent_id: 0,
            name: "Root".to_string(),
            local_id: 7,
            position: [0.0, 0.0, 30.0],
        };
        // The fixture's mixed case carries both divergences at once: a
        // character no presence carries, and presences no character carries.
        let mut alone = standing.clone();
        alone.name = "AloneRoot".to_string();
        alone.local_id = 99;
        let child = ScenePresence {
            is_child: true,
            parent_id: 0,
            name: "Child".to_string(),
            local_id: 12,
            position: [0.0, 0.0, 5.0],
        };
        let character = SitCharacter {
            local_id: 7,
            position_z: 29.0,
            supported: true,
            sliding: false,
            velocity_z: 0.0,
        };
        // LocalID 100 is carried by no presence in this test, so this is the
        // pin's GhostChar: it raises the header's count and prints no line.
        let ghost = SitCharacter {
            local_id: 100,
            position_z: 3.0,
            supported: false,
            sliding: false,
            velocity_z: 0.0,
        };

        // A child agent only: the header counts its character and the walk
        // counts no root.
        let child_only = sit_status(
            "North",
            false,
            true,
            Some(&[child]),
            4,
            std::slice::from_ref(&ghost),
        )
        .expect("a report");
        assert!(child_only.contains("sit status (step 4, 1 physics character(s) live):"));
        assert!(child_only.contains("  no root avatars in the region - log in first."));
        assert!(!child_only.contains("  id="));

        // Two characters sharing one id count once, and the last of them is
        // the one the line prints.
        let mut overwritten = character.clone();
        overwritten.position_z = 11.5;
        overwritten.supported = false;
        overwritten.sliding = true;
        let duplicate = sit_status(
            "North",
            false,
            true,
            Some(std::slice::from_ref(&standing)),
            4,
            &[character.clone(), overwritten],
        )
        .expect("a report");
        assert!(duplicate.contains("1 physics character(s) live"));
        assert!(duplicate.contains("character: Z=11.500 supported=N sliding=Y"));
        assert!(!duplicate.contains("Z=29.000"));

        // A character whose id matches no presence raises the header and
        // prints no line, and a presence whose id matches no character answers
        // hasCharacter=N and takes the pin's fourth verdict.
        let mixed = sit_status(
            "North",
            false,
            true,
            Some(&[standing, alone]),
            4,
            &[character, ghost],
        )
        .expect("a report");
        // The header's two is the distinct-id count and not the number of
        // characters that matched a presence: exactly one root has one.
        assert!(mixed.contains("2 physics character(s) live"));
        assert_eq!(mixed.matches("hasCharacter=Y").count(), 1, "{mixed}");
        assert_eq!(mixed.matches("hasCharacter=N").count(), 1, "{mixed}");
        assert_eq!(
            mixed
                .lines()
                .filter(|line| line.starts_with("  id="))
                .count(),
            2
        );
        // The unmatched character is counted and printed nowhere, and the
        // unmatched presence is printed with no character behind it.
        assert!(!mixed.contains("id=100"), "{mixed}");
        assert!(
            mixed.contains("[note: not seated and no character"),
            "{mixed}"
        );
    }

    /// The name is interpolated raw and the single argument `Output` is
    /// `Console.WriteLine`, not `string.Format`: a brace, an apostrophe and a
    /// non-ASCII letter all stay literal, and nothing is escaped or stripped.
    #[test]
    fn the_name_is_interpolated_raw() {
        let odd = ScenePresence {
            is_child: false,
            parent_id: 0,
            name: "O'Brien {root} ÜnicDé".to_string(),
            local_id: 13,
            position: [1.0, 2.0, 3.0],
        };
        let report = sit_status("North", false, true, Some(&[odd]), 1, &[]).expect("a report");
        assert!(report.contains("'O'Brien {root} ÜnicDé'"), "{report}");
    }

    /// The four printed numbers, including the ties the two-stage spelling
    /// breaks: none of the four is what its exact binary value alone would
    /// give, and 1.005f sits below 1.005.
    #[test]
    fn the_numbers_are_the_pins_two_stage_spellings() {
        let rounding = ScenePresence {
            is_child: false,
            parent_id: 0,
            name: "Round".to_string(),
            local_id: 5,
            position: [1.005, 2.675, 29.0005],
        };
        let character = SitCharacter {
            local_id: 5,
            position_z: 100.0005,
            supported: false,
            sliding: true,
            velocity_z: -0.0005,
        };
        let report = sit_status(
            "North",
            false,
            true,
            Some(&[rounding]),
            1,
            std::slice::from_ref(&character),
        )
        .expect("a report");
        assert!(report.contains("pos=(1.01,2.68,29.001)"), "{report}");
        assert!(
            report.contains("character: Z=100.001 supported=N sliding=Y vZ=-0.001"),
            "{report}"
        );
    }

    /// The LocalID is left-aligned at six, and an id longer than six is not
    /// truncated.
    #[test]
    fn the_local_id_is_left_aligned_at_six() {
        let widths: Vec<ScenePresence> = [1u32, 12, 345, 67_890, 1_234_567]
            .into_iter()
            .map(|local_id| ScenePresence {
                is_child: false,
                parent_id: 0,
                name: format!("W{local_id}"),
                local_id,
                position: [0.0, 0.0, 30.0],
            })
            .collect();
        let report = sit_status("North", false, true, Some(&widths), 1, &[]).expect("a report");
        for (line, id) in report
            .lines()
            .filter(|line| line.starts_with("  id="))
            .zip([1, 12, 345, 67_890, 1_234_567])
        {
            let field = line
                .strip_prefix("  id=")
                .and_then(|rest| rest.split_once('\''))
                .unwrap_or_else(|| panic!("an id line without a padded field: {line}"))
                .0;
            assert_eq!(field, format!("{id:<6} "), "{line}");
        }
    }

    fn header(text: &str, prefix: &str) -> Option<String> {
        text.lines()
            .find_map(|line| line.strip_prefix(prefix))
            .map(str::to_string)
    }

    /// The recorded bodies, byte-exact: each `case NAME LEN` line is followed
    /// by LEN bytes of body and one newline.
    fn parse_cases(payload: &str) -> Vec<(String, String)> {
        let bytes = payload.as_bytes();
        let mut cases = Vec::new();
        let mut index = 0;
        while index < bytes.len() {
            let line_end = bytes[index..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map(|offset| index + offset)
                .unwrap_or(bytes.len());
            let line = &payload[index..line_end];
            index = line_end + 1;
            let Some(rest) = line.strip_prefix("case ") else {
                continue;
            };
            let (name, length) = rest
                .rsplit_once(' ')
                .unwrap_or_else(|| panic!("case header {line}"));
            let length: usize = length
                .parse()
                .unwrap_or_else(|error| panic!("case length: {error}"));
            let body = payload
                .get(index..index + length)
                .unwrap_or_else(|| panic!("case {name} body past the end"));
            index += length + 1;
            cases.push((name.to_string(), body.to_string()));
        }
        cases
    }

    /// The per-case records of `calls.txt`.
    fn parse_calls(text: &str) -> Vec<(String, CaseRecord)> {
        let mut records: Vec<(String, CaseRecord)> = Vec::new();
        let mut current: Option<(String, CaseRecord)> = None;
        for line in text.lines() {
            if line == "format 1"
                || line.starts_with("source ")
                || line.starts_with("dispatch ")
                || line.starts_with("step ")
                || line.starts_with("region ")
            {
                continue;
            }
            if let Some(name) = line.strip_prefix("case ") {
                if let Some(done) = current.take() {
                    records.push(done);
                }
                current = Some((
                    name.to_string(),
                    CaseRecord {
                        console: String::new(),
                        scene: String::new(),
                        backend_present: true,
                        characters: Vec::new(),
                        presences: Vec::new(),
                    },
                ));
                continue;
            }
            let (_, record) = current.as_mut().expect("a case before its lines");
            if let Some(scope) = line.strip_prefix("console ") {
                record.console = scope.to_string();
                continue;
            }
            if let Some(state) = line.strip_prefix("scene ") {
                record.scene = state.to_string();
                continue;
            }
            if let Some(backend) = line.strip_prefix("backend ") {
                record.backend_present = backend == "present";
                continue;
            }
            if let Some(rest) = line.strip_prefix("character ") {
                if rest != "none" {
                    record.characters.push(parse_character(rest, line));
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("avatar ") {
                if rest != "none" {
                    record.presences.push(parse_presence(rest, line));
                }
                continue;
            }
            panic!("an unrecognised calls.txt line: {line}");
        }
        if let Some(done) = current {
            records.push(done);
        }
        records
    }

    /// One `character …` line: the name as hex bytes, the LocalID, the
    /// position and the velocity as float bits, the two drained flags, then
    /// the four values the pin's own members answered.
    fn parse_character(rest: &str, line: &str) -> CharacterRecord {
        let fields: Vec<&str> = rest.split(' ').collect();
        assert_eq!(fields.len(), 15, "{line}");
        CharacterRecord {
            name: decode_text(fields[0]),
            local_id: decimal(fields[1], line),
            position: [bits(fields[2]), bits(fields[3]), bits(fields[4])],
            velocity: [bits(fields[5]), bits(fields[6]), bits(fields[7])],
            supported: flag(fields[8], line),
            sliding: flag(fields[9], line),
            reported_local_id: decimal(fields[10], line),
            reported_position_z_bits: raw_bits(fields[11]),
            reported_velocity_z_bits: raw_bits(fields[12]),
            reported_supported: flag(fields[13], line),
            reported_sliding: flag(fields[14], line),
        }
    }

    /// One `avatar …` line: the name as hex bytes, the LocalId, the position
    /// as float bits, the child flag and the parent, then the same fields the
    /// pin's own members answered plus `IsSatOnObject`.
    fn parse_presence(rest: &str, line: &str) -> PresenceRecord {
        let fields: Vec<&str> = rest.split(' ').collect();
        assert_eq!(fields.len(), 15, "{line}");
        PresenceRecord {
            name: decode_text(fields[0]),
            local_id: decimal(fields[1], line),
            position: [bits(fields[2]), bits(fields[3]), bits(fields[4])],
            child: flag(fields[5], line),
            parent_id: decimal(fields[6], line),
            reported_local_id: decimal(fields[7], line),
            reported_name: decode_text(fields[8]),
            reported_position: [bits(fields[9]), bits(fields[10]), bits(fields[11])],
            reported_child: flag(fields[12], line),
            reported_parent_id: decimal(fields[13], line),
            reported_seated: flag(fields[14], line),
        }
    }

    fn decimal(text: &str, line: &str) -> u32 {
        text.parse()
            .unwrap_or_else(|error| panic!("{line}: {error}"))
    }

    fn flag(text: &str, line: &str) -> bool {
        match text {
            "1" => true,
            "0" => false,
            other => panic!("{line}: {other} is not a flag"),
        }
    }

    fn decode_text(hex: &str) -> String {
        let bytes: Vec<u8> = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                u8::from_str_radix(std::str::from_utf8(pair).expect("an ascii pair"), 16)
                    .expect("a hex byte")
            })
            .collect();
        String::from_utf8(bytes).expect("a utf8 name")
    }

    fn bits(text: &str) -> f32 {
        f32::from_bits(raw_bits(text))
    }

    fn raw_bits(text: &str) -> u32 {
        u32::from_str_radix(text, 16).expect("float bits")
    }
}
