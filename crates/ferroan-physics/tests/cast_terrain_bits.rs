// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The terrain hit's bits, re-measured from the committed native link — the
//! three values `tools/script-oracle/Sets/CastRay.cs`'s stand-in scripts for
//! the cast-ray recording's terrain hit (`fixtures/script-oracle/cast-ray.txt`,
//! Q471): position z, normal y and depth. They were measured by a temporary
//! probe when the row was built, and the row's self-review named the
//! probe-only authority: this test is that probe, committed, so the bits can
//! be re-measured from anything the tree carries.
//!
//! What the pin's side adds. The Pin9 jolt-record fixtures' terrain hits —
//! `fixtures/jolt-record/rez-ray.txt` 39 and `ray-budgets.txt` 77 — carry the
//! same normal bits (0, 0x33800001, 1), and those fixtures run the same
//! native Jolt this crate links: REFERENCES.md's Pin9 row names the
//! deterministic joltc `886e0886` built from the commits `oxijolt-sys` 1.6.0
//! vendors, single precision and `CROSS_PLATFORM_DETERMINISTIC`, and the
//! fixtures' baseline is `det-886e0886-linux-x64`. The crate's own test
//! module holds the two commit constants against those values
//! (`src/native.rs`). The position and depth epsilons are heightfield
//! interpolation and geometry-specific — the fixtures' terrain sits at 25.0
//! under rays at other cells, and their position ulps differ per cell — so
//! no committed capture carries this scene's three values; the shared
//! deterministic native arithmetic is what carries them, and D144's
//! bit-for-bit comparisons against the pin's captures are the standing proof
//! the two links agree.
//!
//! The scene is the recording's: the 256×256 flat map at z 20.0 and the
//! vertical ray from (128, 128, 52) down to the terrain. The cast carries the
//! filter the pin's option walk builds for the default options — back-face
//! cull plus one flag per type the cast does not reject (land, agents,
//! physical, nonphysical), no phantom ask — exactly what `cast_ray`'s
//! `filter_flags` assembles. Cull alone
//! carries no layer bit and the terrain is filtered out of the cast; the
//! handler's default options never build it, because `filter_flags` answers
//! `None` ("nothing to hit", `[0]` before the engine) for a filter with no
//! type flag. The frame uploads the same field through `Heightmap::from_cells`
//! (`frame.rs`'s terrain leg), and the recording's replay re-verifies the
//! answer end to end at the text precision the recording prints.
//!
//! Regenerate with `cargo test -p ferroan-physics --test cast_terrain_bits`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_physics::{
    FILTER_AGENT, FILTER_BACK_FACE_CULL, FILTER_LAND, FILTER_NONPHYSICAL, FILTER_PHYSICAL, Physics,
};

/// The stand-in's three terrain-hit bit groups (`CastRay.cs`'s constants):
/// the position z 20.000009536743164, the normal's y 5.960464477539063e-8 and
/// the depth 31.999990463256836 the recording's hit carries.
const POSITION_Z_BITS: u32 = 0x41A0_0005;
const NORMAL_Y_BITS: u32 = 0x3380_0001;
const DEPTH_BITS: u32 = 0x41FF_FFFB;

/// The default cast's engine filter: back-face cull plus one flag per type the
/// cast does not reject — the recording's stand-in scripts reject nothing —
/// which is `cast_ray::filter_flags(0, false)`'s answer.
const FILTER: u32 =
    FILTER_BACK_FACE_CULL | FILTER_LAND | FILTER_AGENT | FILTER_PHYSICAL | FILTER_NONPHYSICAL;

#[test]
fn the_terrain_hit_bits_the_cast_ray_stand_in_scripts() {
    let physics = Physics::for_frame(1.0 / 11.0).expect("the physics thread starts");
    physics
        .set_scene_terrain(&vec![20.0; 256 * 256])
        .expect("the terrain uploads");
    physics.heartbeat(1.0 / 11.0).expect("the heartbeat steps");
    let cast = physics
        .raycast_world_filtered([128.0, 128.0, 52.0], [0.0, 0.0, -1.0], 32.0, 1, FILTER)
        .expect("the cast is answered");
    let hit = cast
        .hits
        .first()
        .expect("the terrain answers one hit, and the cast answered no fewer");
    assert_eq!(hit.id, 0, "the terrain hit's consumer id is 0");
    assert_eq!(
        hit.position,
        [128.0, 128.0, f32::from_bits(POSITION_Z_BITS)],
        "the vertical ray holds its x and y, and the heightfield's z is the recorded bit"
    );
    assert_eq!(
        hit.normal,
        [0.0, f32::from_bits(NORMAL_Y_BITS), 1.0],
        "the flat map's normal carries the pin's own y epsilon"
    );
    assert_eq!(
        hit.depth.to_bits(),
        DEPTH_BITS,
        "the depth is the start minus the hit point, to the bit"
    );
}
