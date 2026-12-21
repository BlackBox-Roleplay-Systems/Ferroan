// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The grab replay for P3.43 (Q124), against `fixtures/jolt-record/grab.txt`.
//!
//! Core's grab path turns each ObjectGrabUpdate into the root actor's
//! move-to-target (`SceneObjectGroup.GrabMovement` 4816-4874, `SteerGrab`
//! 4890-4912, `StartGrab` 4918-4946) with the one `Grabbed` set of
//! `JoltPrim.cs` 1827-1858, and ObjectDeGrab ends it through `ReleaseGrab`
//! 4989-4997's `EndGrab` 5010-5041: the target off, the flag cleared, and the
//! velocity the object has left alone while gravity acts again. The recording
//! carries the command core gave before each step and the state after it;
//! this replay issues the same commands to the same native and compares
//! bit for bit, inside the section 3 free-flight channel's non-contact
//! compare. The mouse spin's controller is P3.48 (`JoltPrim.AngularTarget.cs`),
//! not this row; the grab's spin damping is the targets recording's spin phase.

use crate::{
    FlagBody, GroundSpan, HoverMeasure, Physics, PlacedBody, TargetCommand, TargetSettings,
};
use ferroan_config::Config;
use std::path::PathBuf;

#[cfg(test)]
mod tests {
    use super::*;

    // The fixture is two runs of 39 heartbeats each. The bound keeps a runaway
    // recording from being replayed; the real shape is asserted below.
    const MAX_BEATS: usize = 48;
    const MAX_SLICES: u32 = 16;

    struct Beat {
        phase: String,
        updates: u32,
        /// The drag target and tau core gave before this step, when the step
        /// was steered.
        target: Option<([f32; 3], f32)>,
        /// The one `Grabbed` set (StartGrab), not the later target moves.
        grab: bool,
    }

    struct Sample {
        phase: String,
        position: [f32; 3],
        velocity: [f32; 3],
        angular: [f32; 3],
        gravity: f32,
        move_on: bool,
        hover: bool,
        grab: bool,
        inworldz: bool,
    }

    struct Run {
        kind: String,
        start: [f32; 3],
        half: [f32; 3],
        anchor: [f32; 3],
        updates: u32,
        beats: Vec<Beat>,
        samples: Vec<Sample>,
    }

    struct Header {
        heartbeat: f32,
        collision_steps: u32,
        gravity_z: f32,
        damping: f32,
        max_linear: f32,
        script_gravity: f32,
        ground: f32,
        water: f32,
    }

    #[test]
    fn a_drag_through_core_moves_the_box_and_the_release_leaves_its_speed() {
        let text = std::fs::read_to_string(fixture()).unwrap();
        assert!(text.len() < 131_072, "grab fixture is too large");
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.len() <= 2400, "grab fixture has too many lines");
        for banned in ["/home/", "/mnt/", "/tmp/"] {
            assert!(!text.contains(banned), "{banned}");
        }
        assert_eq!(word(&text, "format "), "1");
        assert_eq!(word(&text, "channel "), "harness");
        assert_eq!(word(&text, "scenario "), "grab");
        assert_eq!(word(&text, "baseline "), "det-886e0886-linux-x64");
        assert!(text.contains("source JoltPrim.cs 1827-1858\n"));
        assert!(text.contains("source SceneObjectGroup.cs 4890-4912\n"));
        assert!(text.contains("source SceneObjectGroup.cs 5010-5041\n"));
        assert_eq!(word(&text, "terrain "), "not_off_grid");
        assert_eq!(word(&text, "vehicle "), "not_used");
        assert_eq!(word(&text, "native "), "stepped");
        assert_eq!(word(&text, "runs "), "2");

        let header = Header {
            heartbeat: hex1(word(&text, "heartbeat ")),
            collision_steps: word(&text, "collision_steps ").parse().expect("steps"),
            gravity_z: hex3(word(&text, "gravity "))[2],
            damping: hex1(word(&text, "linear_damping ")),
            max_linear: hex1(word(&text, "max_linear_speed ")),
            script_gravity: hex1(word(&text, "script_gravity ")),
            ground: hex1(word(&text, "ground ")),
            water: hex1(word(&text, "water ")),
        };
        assert!((1..=MAX_SLICES).contains(&header.collision_steps));
        assert_eq!(header.heartbeat.to_bits(), (1.0f32 / 11.0f32).to_bits());

        let runs = parse_runs(&lines);
        assert_eq!(runs.len(), 2, "two runs");
        assert_eq!(runs[0].kind, "side");
        assert_eq!(runs[1].kind, "lift");
        for run in &runs {
            assert_eq!(run.beats.len(), run.samples.len(), "{} beats", run.kind);
            assert!(run.beats.len() <= MAX_BEATS);
            assert_eq!(run.beats.len(), 39, "{} heartbeats", run.kind);
            // The phases: six fall heartbeats, the drag from the first update,
            // the release as the cursor stops, then the coast.
            let phases: Vec<&str> = run.beats.iter().map(|b| b.phase.as_str()).collect();
            assert_eq!(phases.iter().filter(|p| **p == "fall").count(), 6);
            assert_eq!(phases.iter().filter(|p| **p == "drag").count(), 22);
            assert_eq!(phases.iter().filter(|p| **p == "release").count(), 1);
            assert_eq!(phases.iter().filter(|p| **p == "coast").count(), 10);
            let rank = |phase: &str| match phase {
                "fall" => 0,
                "drag" => 1,
                "release" => 2,
                "coast" => 3,
                _ => 4,
            };
            assert!(
                phases
                    .windows(2)
                    .all(|w| rank(w[0]) <= rank(w[1]) && rank(w[1]) < 4),
                "phase order"
            );
            // The updates are core's count of the ObjectGrabUpdates delivered:
            // t = 0.5 s .. 2.5 s at 30 a second, the last one before the release.
            let last = run.beats.last().expect("beats");
            assert_eq!(last.updates, run.updates, "update count");
            assert_eq!(run.updates, 61, "{} updates", run.kind);
            // The anchor keeps the grabbed point under the cursor: the first
            // target is the root's position at the first update, so the anchor
            // is the fall the box took before the drag, on z only.
            assert_eq!(run.anchor[0], 0.0, "{} anchor x", run.kind);
            assert_eq!(run.anchor[1], 0.0, "{} anchor y", run.kind);
            assert!(run.anchor[2] < 0.0, "{} anchor z fell", run.kind);
            // The drag steers with the drag's tau, and only the first drag
            // beat carries the one Grabbed set.
            let drags: Vec<&Beat> = run.beats.iter().filter(|b| b.phase == "drag").collect();
            assert_eq!(
                drags.iter().filter(|b| b.grab).count(),
                1,
                "one Grabbed set"
            );
            for beat in &drags {
                let (_, tau) = beat.target.expect("drag target");
                assert_eq!(tau.to_bits(), 0.25f32.to_bits(), "grab tau");
            }
            replay(run, &header);
        }
        // The side drag carries the box along +x and the release leaves it
        // coasting forward; the lift carries it up (1.29 m by the last dragged
        // step), is released while still rising, and falls back under the
        // gravity that acts again from the release step.
        let side = &runs[0];
        let side_end = side.samples.last().expect("side end");
        assert!(side_end.position[0] > side.start[0] + 2.5, "side travel");
        assert!(
            side_end.velocity[0] > 0.0,
            "side coast keeps its forward speed"
        );
        let lift = &runs[1];
        let lifted = lift
            .samples
            .iter()
            .filter(|s| s.phase == "drag")
            .map(|s| s.position[2])
            .fold(f32::MIN, f32::max);
        assert!(lifted > lift.start[2] + 1.0, "lift travel");
        let last_drag = lift
            .samples
            .iter()
            .rposition(|s| s.phase == "drag")
            .expect("drag sample");
        assert!(
            lift.samples[last_drag].velocity[2] > 0.0,
            "rising at the release"
        );
        assert_eq!(lift.samples[last_drag + 1].phase, "release");
        assert!(
            lift.samples[last_drag + 1].velocity[2] < lift.samples[last_drag].velocity[2],
            "gravity acts again from the release step"
        );
        let lift_end = lift.samples.last().expect("lift end");
        assert!(lift_end.velocity[2] < 0.0, "lift falls back");
    }

    /// Issue the commands the recording says core gave, step the same native,
    /// and compare the state after every step bit for bit.
    fn replay(run: &Run, header: &Header) {
        let ini = format!(
            "[Startup]\nphysics = Jolt\n[Jolt]\nGravity = {z}\nCollisionSteps = {steps}\nPrimLinearDamping = {damping}\nPhysicsStepRate = 0\n",
            z = header.gravity_z,
            steps = header.collision_steps,
            damping = header.damping,
        );
        let config = Config::parse(&ini).expect("ini");
        let physics = Physics::start(&config, header.heartbeat).expect("physics");
        assert_eq!(
            physics.effective_rate(),
            0.0,
            "rate 0 is one step per heartbeat"
        );
        physics
            .create_placed(PlacedBody {
                flags: FlagBody {
                    physical: true,
                    phantom: false,
                    volume_detect: false,
                    selected: false,
                    kinematic: false,
                },
                position: run.start,
                half: run.half,
            })
            .expect("insert");
        assert!(
            physics
                .arm_target(
                    0,
                    TargetSettings {
                        ground: header.ground,
                        span: GroundSpan::flat(),
                        water: header.water,
                        script_gravity: header.script_gravity,
                        max_linear_speed: header.max_linear,
                        linear_damping: header.damping,
                        // The pin's defaults; the grab replay does not turn the body.
                        angular_damping: 0.05,
                        max_angular_speed: 47.12389,
                        measure: HoverMeasure::Ground,
                        volume_detect: false,
                    },
                )
                .expect("arm"),
            "arm {}",
            run.kind
        );
        for (index, beat) in run.beats.iter().enumerate() {
            match beat.phase.as_str() {
                "drag" => {
                    let (target, tau) = beat.target.expect("drag target");
                    assert!(
                        physics
                            .command_target(0, TargetCommand::Move { target, tau })
                            .expect("move"),
                        "move {}",
                        run.kind
                    );
                    if beat.grab {
                        assert!(
                            physics
                                .command_target(0, TargetCommand::Grab)
                                .expect("grab"),
                            "grab {}",
                            run.kind
                        );
                    }
                }
                "release" => {
                    // EndGrab: the move-to-target is switched off and the
                    // Grabbed flag cleared; the velocity is left alone.
                    assert!(
                        physics
                            .command_target(0, TargetCommand::CancelMove)
                            .expect("cancel"),
                        "cancel {}",
                        run.kind
                    );
                    assert!(
                        physics
                            .command_target(0, TargetCommand::Release)
                            .expect("release"),
                        "release {}",
                        run.kind
                    );
                }
                _ => {}
            }
            let stepped = physics
                .heartbeat(f64::from(header.heartbeat))
                .expect("heartbeat");
            assert_eq!(stepped.count, 1, "one backend step");
            let got = &physics.placed_views().expect("views")[0];
            let gravity_factor = physics.placed_gravity(0).expect("gravity").expect("factor");
            let flags = physics.target_flags(0).expect("flags");
            let want = &run.samples[index];
            assert_eq!(want.phase, beat.phase, "sample {index} phase");
            assert_eq!(
                got.position[0].to_bits(),
                want.position[0].to_bits(),
                "sample {index} x {} vs {}",
                got.position[0],
                want.position[0]
            );
            assert_eq!(
                got.position[1].to_bits(),
                want.position[1].to_bits(),
                "sample {index} y {} vs {}",
                got.position[1],
                want.position[1]
            );
            assert_eq!(
                got.position[2].to_bits(),
                want.position[2].to_bits(),
                "sample {index} z {} vs {}",
                got.position[2],
                want.position[2]
            );
            assert_eq!(
                got.velocity[0].to_bits(),
                want.velocity[0].to_bits(),
                "sample {index} vx {} vs {}",
                got.velocity[0],
                want.velocity[0]
            );
            assert_eq!(
                got.velocity[1].to_bits(),
                want.velocity[1].to_bits(),
                "sample {index} vy {} vs {}",
                got.velocity[1],
                want.velocity[1]
            );
            assert_eq!(
                got.velocity[2].to_bits(),
                want.velocity[2].to_bits(),
                "sample {index} vz {} vs {}",
                got.velocity[2],
                want.velocity[2]
            );
            assert_eq!(
                got.angular[0].to_bits(),
                want.angular[0].to_bits(),
                "sample {index} wx"
            );
            assert_eq!(
                got.angular[1].to_bits(),
                want.angular[1].to_bits(),
                "sample {index} wy"
            );
            assert_eq!(
                got.angular[2].to_bits(),
                want.angular[2].to_bits(),
                "sample {index} wz"
            );
            assert_eq!(
                gravity_factor.to_bits(),
                want.gravity.to_bits(),
                "sample {index} gravity {gravity_factor} vs {}",
                want.gravity
            );
            // The gravity factor tells the drag's hold and the release's
            // "gravity acts again" apart: none while the move spring acts,
            // the script's own again while falling, releasing and coasting.
            let expected_gravity = if beat.phase == "drag" {
                0.0
            } else {
                header.script_gravity
            };
            assert_eq!(
                want.gravity.to_bits(),
                expected_gravity.to_bits(),
                "sample {index} gravity by phase"
            );
            assert_eq!(flags.move_on, want.move_on, "sample {index} move");
            assert_eq!(flags.hover, want.hover, "sample {index} hover");
            assert_eq!(flags.grab, want.grab, "sample {index} grab");
            assert_eq!(flags.inworldz, want.inworldz, "sample {index} inworldz");
        }
        drop(physics);
    }

    fn parse_runs(lines: &[&str]) -> Vec<Run> {
        let mut runs = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            let Some(kind) = lines[i].strip_prefix("run ") else {
                i += 1;
                continue;
            };
            let mut run = Run {
                kind: kind.to_string(),
                start: [0.0; 3],
                half: [0.0; 3],
                anchor: [0.0; 3],
                updates: 0,
                beats: Vec::new(),
                samples: Vec::new(),
            };
            i += 1;
            while i < lines.len() && !lines[i].starts_with("run ") {
                let line = lines[i];
                if let Some(rest) = line.strip_prefix("start ") {
                    run.start = hex3(rest);
                } else if let Some(rest) = line.strip_prefix("half ") {
                    run.half = hex3(rest);
                } else if let Some(rest) = line.strip_prefix("anchor ") {
                    run.anchor = hex3(rest);
                } else if let Some(rest) = line.strip_prefix("updates ") {
                    run.updates = rest.parse().expect("updates");
                } else if let Some(rest) = line.strip_prefix("beat ") {
                    assert!(run.beats.len() < MAX_BEATS, "too many beats");
                    run.beats.push(parse_beat(rest));
                } else if line.starts_with("sample ") {
                    assert!(i + 8 < lines.len(), "sample block truncated");
                    assert!(run.samples.len() < MAX_BEATS, "too many samples");
                    run.samples.push(parse_sample(lines, i));
                    i += 8;
                }
                i += 1;
            }
            runs.push(run);
        }
        runs
    }

    fn parse_beat(rest: &str) -> Beat {
        let mut fields = rest.split_ascii_whitespace();
        let index: u32 = fields
            .next()
            .expect("beat index")
            .parse()
            .expect("beat index");
        assert!(index < MAX_BEATS as u32, "beat index {index}");
        assert_eq!(fields.next(), Some("phase"));
        let phase = fields.next().expect("beat phase name").to_string();
        assert_eq!(fields.next(), Some("updates"));
        let updates: u32 = fields
            .next()
            .expect("updates count")
            .parse()
            .expect("updates");
        let mut target = None;
        let mut grab = false;
        while let Some(field) = fields.next() {
            match field {
                "target" => {
                    let x = fields.next().expect("target x");
                    let y = fields.next().expect("target y");
                    let z = fields.next().expect("target z");
                    target = Some(([hex1(x), hex1(y), hex1(z)], 0.0));
                }
                "tau" => {
                    let tau = hex1(fields.next().expect("tau"));
                    let (triple, _) = target.expect("tau after target");
                    target = Some((triple, tau));
                }
                "grab" => grab = fields.next().expect("grab flag") == "1",
                other => panic!("beat {index} unknown field {other}"),
            }
        }
        if phase != "drag" {
            assert!(target.is_none(), "beat {index} target outside the drag");
            assert!(!grab, "beat {index} grab outside the drag");
        } else {
            assert!(target.is_some(), "beat {index} drag without a target");
        }
        Beat {
            phase,
            updates,
            target,
            grab,
        }
    }

    fn parse_sample(lines: &[&str], at: usize) -> Sample {
        let mut fields = lines[at].split_ascii_whitespace();
        assert_eq!(fields.next(), Some("sample"));
        let index: u32 = fields
            .next()
            .expect("sample index")
            .parse()
            .expect("sample index");
        assert!(index < MAX_BEATS as u32, "sample index {index}");
        assert_eq!(fields.next(), Some("phase"));
        let phase = fields.next().expect("sample phase name").to_string();
        Sample {
            phase,
            position: hex3(field(lines[at + 1], "position ")),
            velocity: hex3(field(lines[at + 2], "velocity ")),
            angular: hex3(field(lines[at + 3], "angular ")),
            gravity: hex1(field(lines[at + 4], "gravity ")),
            move_on: field(lines[at + 5], "move ") == "1",
            hover: field(lines[at + 6], "hover ") == "1",
            grab: field(lines[at + 7], "grab ") == "1",
            inworldz: field(lines[at + 8], "inworldz ") == "1",
        }
    }

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/jolt-record/grab.txt")
    }

    fn field<'a>(line: &'a str, name: &str) -> &'a str {
        line.strip_prefix(name)
            .unwrap_or_else(|| panic!("missing {name} in {line}"))
    }

    fn word<'a>(text: &'a str, name: &str) -> &'a str {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .unwrap_or_else(|| panic!("missing {name}"))
    }

    fn hex1(text: &str) -> f32 {
        assert_eq!(text.len(), 8, "hex {text}");
        let bits = u32::from_str_radix(text, 16).unwrap_or_else(|_| panic!("hex {text}"));
        f32::from_bits(bits)
    }

    fn hex3(text: &str) -> [f32; 3] {
        let parts: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(parts.len(), 3);
        [hex1(parts[0]), hex1(parts[1]), hex1(parts[2])]
    }
}
