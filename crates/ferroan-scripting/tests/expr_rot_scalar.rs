// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The scalar-path half of the rotation bits compare (Q338). The pin's
//! OpenMetaverse types branch on `Sse41.IsSupported`, and the port runs the
//! branch the host answers; this test forces the scalar branch through the
//! shim's documented override, runs the recorded cases through the real
//! scheduled entry, and compares every component against
//! `fixtures/script-oracle/rot-first-bits-scalar.txt` — the recording `tools/script-oracle`
//! took from the pinned methods under QEMU user-mode emulation with a
//! core2duo CPU, which answers the capability false the way an SSE4.1-less
//! host does (docs/found/Q338.md).
//!
//! `expr_rot.rs` compares the host's own path; this is the other one, so one
//! x86-64 host exercises both of the pin's recordings. The test lives in its
//! own file because the force is process-wide and the two tests would race
//! as threads of one binary. On a host that answers scalar the force is the
//! host's own answer and the compare still runs.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "rot_harness/mod.rs"]
mod rot_harness;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use ferroan_scripting::{
    RotationArithmetic, ScriptThread, force_rotation_arithmetic, rotation_arithmetic,
};

/// The forced scalar run matches the scalar recording, and restoring the
/// override gives back the host's answer.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn the_forced_scalar_rotation_bits_match_the_pinned_methods() {
    let recording = rot_harness::parse(include_str!(
        "../../../fixtures/script-oracle/rot-first-bits-scalar.txt"
    ));
    assert_eq!(
        recording.arithmetic, "scalar",
        "rot-first-bits-scalar.txt does not record the scalar path"
    );
    assert_eq!(
        recording.cases.len(),
        25,
        "the scalar recording has the twenty-five cases"
    );

    let host = rotation_arithmetic();
    force_rotation_arithmetic(Some(RotationArithmetic::Scalar));
    assert_eq!(
        rotation_arithmetic(),
        RotationArithmetic::Scalar,
        "the override did not take"
    );

    let mut worker = ScriptThread::start().unwrap();
    let lines = rot_harness::run_bits(&mut worker);
    worker.stop().unwrap();
    rot_harness::compare(&lines, &recording);

    force_rotation_arithmetic(None);
    assert_eq!(
        rotation_arithmetic(),
        host,
        "restoring the override did not give back the host's answer"
    );
}
