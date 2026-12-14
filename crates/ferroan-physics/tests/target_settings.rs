// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! A caller outside this crate can build hover settings and arm them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Mutex, MutexGuard, OnceLock};

use ferroan_physics::{
    FlagBody, GroundMapError, GroundSpan, HoverMeasure, Physics, PlacedBody, TargetCommand,
    TargetSettings,
};

fn flat_settings() -> TargetSettings {
    TargetSettings {
        ground: 21.0,
        span: GroundSpan::flat(),
        water: 20.0,
        script_gravity: 1.0,
        max_linear_speed: 250.0,
        linear_damping: 0.0,
        angular_damping: 0.05,
        max_angular_speed: 47.12389,
        measure: HoverMeasure::Ground,
        volume_detect: false,
    }
}

/// The process-global `physics.prim-finite` refusal count. These counters are
/// process-global and cargo runs one binary's tests in parallel, so every test
/// that reads one holds [`refusal_lock`].
fn limit_hits() -> u64 {
    let needle = "ferroan_limit_hits_total{limit=\"physics.prim-finite\",action=\"refuse\"} ";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(needle)?.parse().ok())
        .unwrap_or(0)
}

fn refusal_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn an_outside_caller_can_arm_flat_or_region_ground() {
    // This test refuses one setting, which reports; the counter is shared.
    let _refusals = refusal_lock();
    let physics = Physics::for_frame(1.0 / 45.0).expect("physics");
    let stored = physics
        .create_placed(PlacedBody {
            flags: FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [128.0, 128.0, 40.0],
            half: [0.5, 0.5, 0.5],
        })
        .expect("placed");
    assert!(stored.changed);
    assert!(physics.arm_target(0, flat_settings()).expect("arm"));
    assert!(
        physics
            .command_target(0, TargetCommand::SecondLife)
            .expect("mode")
    );
    assert!(
        physics
            .command_target(
                0,
                TargetCommand::Hover {
                    height: 2.0,
                    tau: 0.5,
                    repel: false,
                    water: None,
                },
            )
            .expect("hover")
    );
    physics.heartbeat(1.0 / 45.0).expect("step");
    assert!(physics.target_flags(0).expect("flags").hover);

    assert_eq!(
        GroundSpan::from_heightmap(2, 2, &[0.0, 1.0, f32::NAN, 3.0]),
        Err(GroundMapError::NonFiniteHeight)
    );
    assert_eq!(
        GroundSpan::from_heightmap(4_097, 1, &[]),
        Err(GroundMapError::InvalidField)
    );
    assert_eq!(
        GroundSpan::from_heightmap(2, 2, &[0.0; 3]),
        Err(GroundMapError::InvalidField)
    );

    let span = GroundSpan::from_heightmap(2, 2, &[21.0, 22.0, 24.0, 28.0]).expect("region");
    let mut settings = flat_settings();
    settings.span = span;
    settings.water = f32::NAN;
    assert!(
        !physics
            .arm_target(0, settings.clone())
            .expect("invalid settings")
    );
    assert!(physics.target_flags(0).expect("flags").hover);
    settings.water = 20.0;
    assert!(physics.arm_target(0, settings).expect("region controller"));
}

/// A refused rotation request reports `physics.prim-finite` and stores nothing,
/// while a finite rotation under the pin's minimum length is a degenerate
/// rotation rather than a non-finite input and reports nothing: `docs/LIMITS.md`
/// claims the first and excludes the second, as `edit_pose`'s rotation does.
#[test]
fn a_refused_rotation_request_reports_the_limit() {
    let _refusals = refusal_lock();
    let physics = Physics::for_frame(1.0 / 45.0).expect("physics");
    physics
        .create_placed(PlacedBody {
            flags: FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [128.0, 128.0, 40.0],
            half: [0.5, 0.5, 0.5],
        })
        .expect("placed");
    assert!(physics.arm_target(0, flat_settings()).expect("arm"));

    let before = limit_hits();
    // One non-finite component of the four-float rotation request.
    assert!(
        !physics
            .command_target(
                0,
                TargetCommand::RotTarget {
                    rotation: [0.0, f32::NAN, 0.0, 1.0]
                }
            )
            .expect("rotation")
    );
    assert_eq!(limit_hits(), before + 1, "a NaN rotation component reports");

    // Refused, and silent: the squared length is under `MinQuaternionLengthSq`.
    assert!(
        !physics
            .command_target(0, TargetCommand::RotTarget { rotation: [0.0; 4] })
            .expect("degenerate rotation")
    );
    assert_eq!(
        limit_hits(),
        before + 1,
        "a degenerate rotation reports nothing"
    );

    // One float carried, one that failed.
    assert!(
        !physics
            .command_target(
                0,
                TargetCommand::RotStrength {
                    strength: f32::INFINITY
                }
            )
            .expect("strength")
    );
    assert_eq!(limit_hits(), before + 2, "an infinite strength reports");

    // The seven setting floats, one of them non-finite.
    let mut settings = flat_settings();
    settings.angular_damping = f32::NAN;
    assert!(!physics.arm_target(0, settings).expect("invalid settings"));
    assert_eq!(limit_hits(), before + 3, "a non-finite setting reports");

    // Nothing the refusals stored: a good request still lands and acts, so the
    // controller is intact after three refusals and a refused re-arm.
    assert!(
        physics
            .command_target(0, TargetCommand::RotActive { active: true })
            .expect("active")
    );
    assert!(
        physics
            .command_target(
                0,
                TargetCommand::RotTarget {
                    rotation: [
                        0.0,
                        0.0,
                        std::f32::consts::FRAC_1_SQRT_2,
                        std::f32::consts::FRAC_1_SQRT_2
                    ]
                }
            )
            .expect("rotation")
    );
    physics.heartbeat(1.0 / 45.0).expect("step");
    assert!(physics.target_flags(0).expect("flags").angular);
}

/// The same rule at the three requests that predate this row: a move target and
/// its time constant, a hover with and without a water level, and a spin grab.
/// Each refusal moves the counter by one and an admissible request moves it by
/// none. The configured count is not readable from here: the diag crate exposes
/// the per-limit counter only, and `configured` and `observed` go to its log
/// ring, which has no reader, so the count a refusal moved is what a test can
/// fix — as `physics_fuzz.rs` fixes it for the create and setter sites.
#[test]
fn the_linear_requests_report_too() {
    let _refusals = refusal_lock();
    let physics = Physics::for_frame(1.0 / 45.0).expect("physics");
    physics
        .create_placed(PlacedBody {
            flags: FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [128.0, 128.0, 40.0],
            half: [0.5, 0.5, 0.5],
        })
        .expect("placed");
    assert!(physics.arm_target(0, flat_settings()).expect("arm"));

    let before = limit_hits();
    let refused = |command: TargetCommand| {
        assert!(
            !physics.command_target(0, command).expect("refused"),
            "the request was admitted"
        );
    };
    // A move target's three components, then its time constant.
    refused(TargetCommand::Move {
        target: [f32::NAN, 0.0, 0.0],
        tau: 0.5,
    });
    assert_eq!(limit_hits(), before + 1, "a non-finite move target reports");
    refused(TargetCommand::Move {
        target: [0.0; 3],
        tau: f32::NAN,
    });
    assert_eq!(
        limit_hits(),
        before + 2,
        "a non-finite time constant reports"
    );
    // A hover with no water level, then one whose water level is not finite.
    refused(TargetCommand::Hover {
        height: f32::NAN,
        tau: 0.5,
        repel: false,
        water: None,
    });
    assert_eq!(
        limit_hits(),
        before + 3,
        "a non-finite hover height reports"
    );
    refused(TargetCommand::Hover {
        height: 2.0,
        tau: 0.5,
        repel: false,
        water: Some(f32::NAN),
    });
    assert_eq!(limit_hits(), before + 4, "a non-finite water level reports");
    // A spin grab's three components.
    refused(TargetCommand::SpinGrab {
        angular: [0.0, f32::NAN, 0.0],
    });
    assert_eq!(limit_hits(), before + 5, "a non-finite spin reports");

    // And the admissible requests move it by none, so the five above are the
    // refusals and not the counter moving for every request.
    assert!(
        physics
            .command_target(
                0,
                TargetCommand::Hover {
                    height: 2.0,
                    tau: 0.5,
                    repel: false,
                    water: Some(20.0)
                }
            )
            .expect("hover")
    );
    assert!(
        physics
            .command_target(
                0,
                TargetCommand::SpinGrab {
                    angular: [0.0, 1.0, 0.0]
                }
            )
            .expect("spin")
    );
    assert_eq!(
        limit_hits(),
        before + 5,
        "an admissible request reports nothing"
    );
}

/// The two public placed-body setters refuse a non-finite value the same way: a
/// gravity factor is one float and a spin three, and the pin guards both
/// (`JoltPrim.cs` 1441, 1599). They are the entry points the row's exclusion of
/// the owner's `set_gravity_factor` and `set_angular_velocity` rests on, so the
/// refusal reports here rather than at the owner.
#[test]
fn a_refused_placed_setter_reports_the_limit() {
    let _refusals = refusal_lock();
    let physics = Physics::for_frame(1.0 / 45.0).expect("physics");
    physics
        .create_placed(PlacedBody {
            flags: FlagBody {
                physical: true,
                phantom: false,
                volume_detect: false,
                selected: false,
                kinematic: false,
            },
            position: [128.0, 128.0, 40.0],
            half: [0.5, 0.5, 0.5],
        })
        .expect("placed");

    let before = limit_hits();
    assert!(
        !physics
            .set_placed_gravity(0, f32::NAN)
            .expect("gravity factor")
    );
    assert_eq!(
        limit_hits(),
        before + 1,
        "a non-finite gravity factor reports"
    );
    assert!(
        !physics
            .set_placed_angular(0, [0.0, f32::INFINITY, 0.0])
            .expect("spin")
    );
    assert_eq!(
        limit_hits(),
        before + 2,
        "a non-finite spin component reports"
    );
    assert!(physics.set_placed_gravity(0, 1.0).expect("gravity factor"));
    assert!(
        physics
            .set_placed_angular(0, [0.0, 1.0, 0.0])
            .expect("spin")
    );
    assert_eq!(
        limit_hits(),
        before + 2,
        "an admissible value reports nothing"
    );
}
