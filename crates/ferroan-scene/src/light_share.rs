// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//

// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework/ViewerEnvironment.cs
//     (RegionLightShareData 35-74, FromLightShare 212-268, ToLightShare 270-329)
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (MakeLightShareData 857-906, the 249-byte block writer here)
//   Source/OpenSim.Framework/IClientAPI.cs
//     (ViewerFlags 602-612)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (GetViewerCaps 13746-13786, the word builder here)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The light-share data the Q569d push moves: the legacy `RegionLightShareData`
//! word, its two conversions with the stored environment, the 249-byte block
//! `MakeLightShareData` writes, the per-viewer caps word `GetViewerCaps`
//! builds, and the spec the frame's refresh walk runs on.
//!
//! `RegionLightShareData` (ViewerEnvironment.cs 35-74) keeps the pin's field
//! order and initialisers; `Default` is the pin's `new()`. The vectors are the
//! arrays OpenMetaverse's `Vector3`/`Vector4`/`Vector2` carry, and the byte
//! block writes them the way `ToBytes` and `Utils.FloatToBytes` do —
//! little-endian floats, the UUID's bytes in hex-text order (measured against
//! `OpenMetaverse.Types` 1.2.9: `UUID("822ded49-…").ToBytes` is
//! `822DED499A6CF61CCB896DF54F42CDF4`, which is `uuid::Uuid::as_bytes`).
//!
//! The conversions are `ViewerEnvironment`'s, in this file's `impl` block:
//! `FromLightShare` 212-268 builds the `LightshareWater` and `LightshareSky`
//! frames and the `Lightshare` cycle, and `ToLightShare` 270-329 reads the
//! first track entry of each track back. Two of the pin's members are not
//! ported and why: `InvalidateCaches` (267) discards cached bytes the cell
//! does not carry, as [`ViewerEnvironment::from_wlosd`] records for its own
//! call, and the module's `try`/`catch` around `ToLightShare`
//! (EnvironmentModule.cs 330-348) has nothing to catch here — the port's
//! conversion is total, where the pin's could throw from the angle reads.
//!
//! `(ushort)sky.max_y` (313) is the one conversion on this path whose answer
//! the two languages could part company over: the CLR converts the float to an
//! `int32` first — NaN to 0 and everything past the range saturating — then
//! keeps the unchecked low 16 bits, which is `(value as i32) as u16` in Rust's
//! saturating casts. An out-of-range or NaN float-to-`int32` conversion has no
//! fixed result in the CLR, so the agreement is an observation and not a rule:
//! the sixteen shapes — both infinities, both float extremes and the four
//! finite values past `int32`'s range among them — are recorded in
//! `fixtures/environment-module/module.json`'s `lightshare-max-altitude-cast`
//! case from the pin's own compiled `ToLightShare`, and the port answers every
//! one of them.
//!
//! The caps word (IClientAPI.cs 602-612, LLClientView.cs 13746-13786) is the
//! pure builder [`viewer_caps_word`]; the frame's walk calls it per viewer
//! (`frame/scene_capability_light_share.rs`) and the region supplies the bits
//! from its caps registry. The pin's three side effects on the client object
//! — `m_SupportObjectAnimations` cleared and set, `m_SupportPBR` and
//! `SupportTerrainPBR` set — read the registry's own latched flags here
//! (`CapsState`'s `object_animations`, `supports_pbr`, `supports_terrain_pbr`
//! in `crates/ferroan-client`), which is the same state the pin's fields hold
//! after the first call that sets them; the reset at 13748 has no reader in
//! the walk, so nothing models it.
//!
//! [`RefreshSpec`] is the per-call spec the region's light-share push builds
//! and the frame's walk consumes: the caps source and the event sink are the
//! two doors into `ferroan-client` the walk cannot reach on its own (the scene
//! crate does not depend on it), and the light-share block rides precomputed
//! because `MakeLightShareData` has no side effect and the pin's `ls ??=`
//! gives every legacy viewer of one walk the same list.

use std::sync::Arc;

use uuid::Uuid;

use crate::sky::SkyData;
use crate::viewer_environment::{
    DayCycle, TWO_PI, TrackEntry, ViewerEnvironment, convert_from_angles, convert_to_angles,
};
use crate::water::WaterData;

/// `ViewerFlags` (IClientAPI.cs 602-612): the per-viewer caps word's bits.
pub const VIEWER_SEEDS_SENT: u32 = 0x1000;
pub const VIEWER_OBJECT_ANIM: u32 = 0x2000;
pub const VIEWER_WL_ENV: u32 = 0x4000;
pub const VIEWER_ADV_ENV: u32 = 0x8000;
pub const VIEWER_PBR: u32 = 0x10000;
pub const VIEWER_TPBR: u32 = 0x20000;
pub const VIEWER_SENT_TPBR: u32 = 0x40000;

/// The `CapsFlags` a viewer's registration answers, as the walk's word reads
/// them (`Caps.cs` 118-131). The bits are the registry's latched seed flags:
/// `SentSeeds` (1) is `CapsState::seeds_sent`, `ObjectAnim` (0x100) is
/// `object_animations`, `WLEnv` (0x200) and `AdvEnv` (0x400) are the two
/// environment bits `BunchOfCaps.cs` 400-405 sets from the seed names,
/// `PBR` (0x800) is `supports_pbr` and `TPBR` (0x2000) is
/// `supports_terrain_pbr`. `ViewerBenefits` (0x1000) and `ScriptEngineChoice`
/// (0x4000) have no bit in the word: `GetViewerCaps` (13760-13786) folds no such
/// `ViewerFlags` bit, so neither reaches a viewer's caps word from here.
/// `ScriptEngineChoice` does have one reader, and it is not this word's — the
/// script-control probe asks `CapsRegistry::seed_flags` for it directly
/// (`crates/ferroan-region/src/startup.rs`, Q846), the way
/// `LLClientView.WantsScriptEngines` (3719-3724) asks `GetCapsForUser`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewerCapsBits {
    pub seeds_sent: bool,
    pub object_anim: bool,
    pub wl_env: bool,
    pub adv_env: bool,
    pub pbr: bool,
    pub tpbr: bool,
}

/// One viewer's caps registration as the word builder reads it. `caps` is the
/// pin's `m_scene.CapsModule.GetCapsForUser(CircuitCode)` answer: `None` is
/// the null cap (no registration, or the module absent), and 13755-13781's
/// ORs all skip. `sent_tpbr` is the pin's `ViewerFlags` property bit (352,
/// 982, preserved at 13783): `SendRegionHandshake` latches it when it sends
/// the PBR terrain set, and Ferroan's caps registry latches the same moment
/// (`CapsState::sent_tpbr`, noted by the region's handshake builder).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewerCapsState {
    pub caps: Option<ViewerCapsBits>,
    pub sent_tpbr: bool,
}

impl ViewerCapsState {
    /// The no-registration state: the pin's null cap and a `ViewerFlags`
    /// property with no `SentTPBR` bit.
    pub fn none() -> Self {
        Self::default()
    }
}

/// `LLClientView.GetViewerCaps` 13746-13786, the OR half: the handshake base
/// 13750-13753, the six caps bits 13760-13780 and the `SentTPBR` preservation
/// at 13783. `handshake_flags` is `m_viewerHandShakeFlags` (9309, set by
/// `HandlerRegionHandshakeReply` 9311-9323) and `viewer_cache` is
/// `m_supportViewerCache` (558, the server-wide `SupportViewerObjectsCache`):
/// with the cache on the word starts at the stored flags, and with it off at
/// `(flags & 4) | 2` — the pin's "disable probes" arm, which keeps bit 2
/// (the viewer's empty cache, [`crate::culling`]'s reader) and drops bit 1.
///
/// 13783 reads the pin's `ViewerFlags` **property**, not the enum: the stored
/// word's own `SentTPBR` bit, ORed back so a rebuild never drops what
/// `SendRegionHandshake` latched at 982. `state.sent_tpbr` is that latch.
pub fn viewer_caps_word(handshake_flags: u32, viewer_cache: bool, state: &ViewerCapsState) -> u32 {
    let mut ret = if viewer_cache {
        handshake_flags
    } else {
        (handshake_flags & 4) | 2
    };
    if let Some(caps) = state.caps {
        if caps.seeds_sent {
            ret |= VIEWER_SEEDS_SENT;
        }
        if caps.object_anim {
            ret |= VIEWER_OBJECT_ANIM;
        }
        if caps.wl_env {
            ret |= VIEWER_WL_ENV;
        }
        if caps.adv_env {
            ret |= VIEWER_ADV_ENV;
        }
        if caps.pbr {
            ret |= VIEWER_PBR;
        }
        if caps.tpbr {
            ret |= VIEWER_TPBR;
        }
    }
    if state.sent_tpbr {
        ret |= VIEWER_SENT_TPBR;
    }
    ret
}

/// `RegionLightShareData` (ViewerEnvironment.cs 35-74): the legacy
/// light-share word, in the pin's field order with its field initialisers.
/// `max_altitude` is the pin's `UInt16`.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionLightShareData {
    pub water_color: [f32; 3],
    pub water_fog_density_exponent: f32,
    pub underwater_fog_modifier: f32,
    pub reflection_wavelet_scale: [f32; 3],
    pub fresnel_scale: f32,
    pub fresnel_offset: f32,
    pub refract_scale_above: f32,
    pub refract_scale_below: f32,
    pub blur_multiplier: f32,
    pub big_wave_direction: [f32; 2],
    pub little_wave_direction: [f32; 2],
    pub normal_map_texture: Uuid,
    pub horizon: [f32; 4],
    pub haze_horizon: f32,
    pub blue_density: [f32; 4],
    pub haze_density: f32,
    pub density_multiplier: f32,
    pub distance_multiplier: f32,
    pub max_altitude: u16,
    pub sun_moon_color: [f32; 4],
    pub sun_moon_position: f32,
    pub ambient: [f32; 4],
    pub east_angle: f32,
    pub sun_glow_focus: f32,
    pub sun_glow_size: f32,
    pub scene_gamma: f32,
    pub star_brightness: f32,
    pub cloud_color: [f32; 4],
    pub cloud_xy_density: [f32; 3],
    pub cloud_coverage: f32,
    pub cloud_scale: f32,
    pub cloud_detail_xy_density: [f32; 3],
    pub cloud_scroll_x: f32,
    pub cloud_scroll_x_lock: bool,
    pub cloud_scroll_y: f32,
    pub cloud_scroll_y_lock: bool,
    pub draw_classic_clouds: bool,
}

impl Default for RegionLightShareData {
    /// The field initialisers at ViewerEnvironment.cs 37-73, values and all:
    /// the pin's `new RegionLightShareData()`, which `ToLightShare` answers
    /// for a disabled module (EnvironmentModule.cs 332-333) and for a
    /// conversion that threw (344-347).
    fn default() -> Self {
        Self {
            water_color: [4.0, 38.0, 64.0],
            water_fog_density_exponent: 4.0,
            underwater_fog_modifier: 0.25,
            reflection_wavelet_scale: [2.0, 2.0, 2.0],
            fresnel_scale: 0.40,
            fresnel_offset: 0.50,
            refract_scale_above: 0.03,
            refract_scale_below: 0.20,
            blur_multiplier: 0.040,
            big_wave_direction: [1.05, -0.42],
            little_wave_direction: [1.11, -1.16],
            normal_map_texture: Uuid::from_bytes([
                0x82, 0x2d, 0xed, 0x49, 0x9a, 0x6c, 0xf6, 0x1c, 0xcb, 0x89, 0x6d, 0xf5, 0x4f, 0x42,
                0xcd, 0xf4,
            ]),
            horizon: [0.25, 0.25, 0.32, 0.32],
            haze_horizon: 0.19,
            blue_density: [0.12, 0.22, 0.38, 0.38],
            haze_density: 0.70,
            density_multiplier: 0.18,
            distance_multiplier: 0.8,
            max_altitude: 1605,
            sun_moon_color: [0.24, 0.26, 0.30, 0.30],
            sun_moon_position: 0.317,
            ambient: [0.35, 0.35, 0.35, 0.35],
            east_angle: 0.0,
            sun_glow_focus: 0.10,
            sun_glow_size: 1.75,
            scene_gamma: 1.0,
            star_brightness: 0.0,
            cloud_color: [0.41, 0.41, 0.41, 0.41],
            cloud_xy_density: [1.00, 0.53, 1.00],
            cloud_coverage: 0.27,
            cloud_scale: 0.42,
            cloud_detail_xy_density: [1.00, 0.53, 0.12],
            cloud_scroll_x: 0.20,
            cloud_scroll_x_lock: false,
            cloud_scroll_y: 0.01,
            cloud_scroll_y_lock: false,
            draw_classic_clouds: true,
        }
    }
}

/// `ViewerEnvironment.FromLightShare` 212-268: the legacy word into a fresh
/// `LightshareWater`/`LightshareSky` pair under a `Lightshare` cycle, with the
/// two one-shot track entries at −1. 267's `InvalidateCaches()` is not
/// modelled — the cell carries no cached bytes yet, as
/// [`ViewerEnvironment::from_wlosd`] records for its own call.
impl ViewerEnvironment {
    /// 212-268. The water frame is the field-initialised `WaterData` with the
    /// thirteen named fields assigned (214-230); note the pin's swap at 226-227
    /// — `wave1Dir` is the word's **little** wave and `wave2Dir` its **big**
    /// one — and the sky's twelve angle-derived fields, `sunlight_color` the
    /// pin's `Vector4 * 3.0f` at 234 and the `glow` remap at 249. The locks
    /// zero their scroll component after the pair is assigned (250-254).
    pub fn from_light_share(&mut self, ls: &RegionLightShareData) {
        let water = WaterData {
            water_fog_color: [
                ls.water_color[0] / 256.0,
                ls.water_color[1] / 256.0,
                ls.water_color[2] / 256.0,
            ],
            // `MathF.Pow(2.0f, exponent)` (217). Rust's `powf` and the CLR's
            // are both within an ulp of the exact answer but not measured
            // equal on every input; the recorded fixture is the arbiter: the
            // round trip case carries the default word's exponent 4, and the
            // fog-density case carries exponent 10 with the pin's own density
            // 1024 recorded beside it.
            water_fog_density: 2.0f32.powf(ls.water_fog_density_exponent),
            under_water_fog_mod: ls.underwater_fog_modifier,
            norm_scale: ls.reflection_wavelet_scale,
            fresnel_scale: ls.fresnel_scale,
            fresnel_offset: ls.fresnel_offset,
            scale_above: ls.refract_scale_above,
            scale_below: ls.refract_scale_below,
            blur_multiplier: ls.blur_multiplier,
            wave1_dir: ls.little_wave_direction,
            wave2_dir: ls.big_wave_direction,
            normal_map: ls.normal_map_texture,
            name: Some("LightshareWater".to_owned()),
            ..Default::default()
        };

        let mut sky = SkyData::default();
        convert_from_angles(
            &mut sky,
            TWO_PI * ls.sun_moon_position,
            TWO_PI * ls.east_angle,
        );
        sky.sunlight_color = [
            ls.sun_moon_color[0] * 3.0,
            ls.sun_moon_color[1] * 3.0,
            ls.sun_moon_color[2] * 3.0,
            ls.sun_moon_color[3] * 3.0,
        ];
        sky.ambient = [
            ls.ambient[0] * 3.0,
            ls.ambient[1] * 3.0,
            ls.ambient[2] * 3.0,
        ];
        sky.blue_horizon = [
            ls.horizon[0] * 2.0,
            ls.horizon[1] * 2.0,
            ls.horizon[2] * 2.0,
        ];
        sky.blue_density = [
            ls.blue_density[0] * 2.0,
            ls.blue_density[1] * 2.0,
            ls.blue_density[2] * 2.0,
        ];
        sky.haze_horizon = ls.haze_horizon;
        sky.haze_density = ls.haze_density;
        sky.cloud_shadow = ls.cloud_coverage;
        sky.density_multiplier = ls.density_multiplier / 1000.0;
        sky.distance_multiplier = ls.distance_multiplier;
        sky.max_y = ls.max_altitude as f32;
        sky.cloud_color = [ls.cloud_color[0], ls.cloud_color[1], ls.cloud_color[2]];
        sky.cloud_pos_density1 = ls.cloud_xy_density;
        sky.cloud_pos_density2 = ls.cloud_detail_xy_density;
        sky.cloud_scale = ls.cloud_scale;
        sky.gamma = ls.scene_gamma;
        sky.glow = [
            (2.0 - ls.sun_glow_size) * 20.0,
            0.0,
            -ls.sun_glow_focus * 5.0,
        ];
        sky.cloud_scroll_rate = [ls.cloud_scroll_x, ls.cloud_scroll_y];
        if ls.cloud_scroll_x_lock {
            sky.cloud_scroll_rate[0] = 0.0;
        }
        if ls.cloud_scroll_y_lock {
            sky.cloud_scroll_rate[1] = 0.0;
        }
        sky.star_brightness = ls.star_brightness * 250.0;
        sky.name = "LightshareSky".to_owned();

        // 258-265: the fresh `DayCycle` named `Lightshare`, the two frames
        // under their own names and the two track entries at −1. The pin
        // reassigns one `TrackEntry` variable between the two adds; the
        // struct's value copy makes the two separate.
        let mut cycle = DayCycle::new();
        cycle.name = Some("Lightshare".to_owned());
        cycle
            .water_frames
            .push(("LightshareWater".to_owned(), water));
        cycle.water_track.push(TrackEntry {
            time: -1.0,
            frame_name: "LightshareWater".to_owned(),
        });
        cycle.sky_frames.push(("LightshareSky".to_owned(), sky));
        cycle.sky_track0.push(TrackEntry {
            time: -1.0,
            frame_name: "LightshareSky".to_owned(),
        });
        self.cycle = cycle;
    }

    /// `ViewerEnvironment.ToLightShare` 270-329: the first track entry of each
    /// track names the frame the word reads back, and every field the pin
    /// assigns here is assigned in the same order. The angles come back
    /// through `convertToAngles` (174-210, ported in
    /// [`crate::viewer_environment`]) with the `0.5f / MathF.PI` scale at
    /// 302-303 — `lightnorm`, the pin's third `out`, has no reader — and the
    /// locks are the pin's `== 0f` tests at 323-324.
    pub fn to_light_share(&self) -> RegionLightShareData {
        let mut ls = RegionLightShareData::default();

        if let Some((_, water)) = self.cycle.water_track.first().and_then(|entry| {
            self.cycle
                .water_frames
                .iter()
                .find(|(name, _)| name == &entry.frame_name)
        }) {
            ls.water_color = [
                water.water_fog_color[0] * 256.0,
                water.water_fog_color[1] * 256.0,
                water.water_fog_color[2] * 256.0,
            ];
            // `MathF.Sqrt` at 281, and not the `log2` the `Pow` at 217
            // inverts: the pin's own pair is not an involution, and sqrt(d)
            // equals log2(d) only at d = 4 and d = 16 — the default word's
            // exponent 4 raises exactly 16, so the round trip case cannot
            // tell the two apart. TB406; the fixture's
            // `lightshare-water-fog-density` case records the pin's answer
            // off the coincidence — density 1024 in, exponent 32 out, where
            // a log2 port answers 10 — and the replay compares it.
            ls.water_fog_density_exponent = water.water_fog_density.sqrt();
            ls.underwater_fog_modifier = water.under_water_fog_mod;
            ls.reflection_wavelet_scale = water.norm_scale;
            ls.fresnel_scale = water.fresnel_scale;
            ls.fresnel_offset = water.fresnel_offset;
            ls.refract_scale_above = water.scale_above;
            ls.refract_scale_below = water.scale_below;
            ls.blur_multiplier = water.blur_multiplier;
            ls.little_wave_direction = water.wave1_dir;
            ls.big_wave_direction = water.wave2_dir;
            ls.normal_map_texture = water.normal_map;
        }

        if let Some((_, sky)) = self.cycle.sky_track0.first().and_then(|entry| {
            self.cycle
                .sky_frames
                .iter()
                .find(|(name, _)| name == &entry.frame_name)
        }) {
            let (sun_angle, east_angle, _lightnorm) = convert_to_angles(sky);
            ls.sun_moon_position = sun_angle * (0.5 / std::f32::consts::PI);
            ls.east_angle = east_angle * (0.5 / std::f32::consts::PI);
            // The pin's `sky.sunlight_color / 3f` (304) is OpenMetaverse's
            // `Vector4 / float` operator, and that operator multiplies by the
            // reciprocal instead of dividing component-wise. Measured against
            // the `OpenMetaverse.dll` the oracle builds: over 300000 random
            // inputs `v / 3f` equals `v * (1f / 3f)` on all of them and
            // differs from a component-wise divide on 240008. The recorded
            // word shows it — W comes out `3DCCCCCE`, where a divide gives
            // `3DCCCCCD`. The pin's other three colour assignments (305-307)
            // are scalar divides inside a `new Vector4`, which are plain
            // division; only this one line uses the operator.
            let third = 1.0f32 / 3.0;
            ls.sun_moon_color = [
                sky.sunlight_color[0] * third,
                sky.sunlight_color[1] * third,
                sky.sunlight_color[2] * third,
                sky.sunlight_color[3] * third,
            ];
            ls.ambient = [
                sky.ambient[0] / 3.0,
                sky.ambient[1] / 3.0,
                sky.ambient[2] / 3.0,
                1.0,
            ];
            ls.horizon = [
                sky.blue_horizon[0] / 2.0,
                sky.blue_horizon[1] / 2.0,
                sky.blue_horizon[2] / 2.0,
                1.0,
            ];
            ls.blue_density = [
                sky.blue_density[0] / 2.0,
                sky.blue_density[1] / 2.0,
                sky.blue_density[2] / 2.0,
                1.0,
            ];
            ls.haze_horizon = sky.haze_horizon;
            ls.haze_density = sky.haze_density;
            ls.cloud_coverage = sky.cloud_shadow;
            ls.density_multiplier = 1000.0 * sky.density_multiplier;
            ls.distance_multiplier = sky.distance_multiplier;
            ls.max_altitude = csharp_ushort(sky.max_y);
            ls.cloud_color = [
                sky.cloud_color[0],
                sky.cloud_color[1],
                sky.cloud_color[2],
                1.0,
            ];
            ls.cloud_xy_density = sky.cloud_pos_density1;
            ls.cloud_detail_xy_density = sky.cloud_pos_density2;
            ls.cloud_scale = sky.cloud_scale;
            ls.scene_gamma = sky.gamma;
            ls.sun_glow_size = (2.0 - sky.glow[0]) / 20.0;
            ls.sun_glow_focus = -sky.glow[2] / 5.0;
            ls.cloud_scroll_x = sky.cloud_scroll_rate[0];
            ls.cloud_scroll_y = sky.cloud_scroll_rate[1];
            ls.cloud_scroll_x_lock = ls.cloud_scroll_x == 0.0;
            ls.cloud_scroll_y_lock = ls.cloud_scroll_y == 0.0;
            ls.star_brightness = sky.star_brightness / 250.0;
        }
        ls
    }
}

/// C#'s `(ushort)` cast of a float (313): the CLR converts to an `int32`
/// first — NaN to 0, everything past the range saturating — then keeps the
/// unchecked low 16 bits. Rust's saturating `as` pair is the same two steps,
/// and the fixture's `lightshare-max-altitude-cast` case carries the pin's own
/// answer for all sixteen shapes, both steps of them.
fn csharp_ushort(value: f32) -> u16 {
    value as i32 as u16
}

/// The light-share block's length: `MakeLightShareData` 863's
/// `new Byte[249]`, the sum of the thirty-seven writes at 866-902.
pub const LIGHT_SHARE_BLOCK_LEN: usize = 249;

/// `Utils.FloatToBytes`'s writes: little-endian floats at the walk's offset.
fn floats(block: &mut [u8; LIGHT_SHARE_BLOCK_LEN], pos: &mut usize, values: &[f32]) {
    for value in values {
        block[*pos..*pos + 4].copy_from_slice(&value.to_le_bytes());
        *pos += 4;
    }
}

/// `MakeLightShareData` 857-906's block: the word's fields written field by
/// field at the pin's explicit offsets, in the pin's write order — which is
/// not the declaration order (the `maxAltitude` u16 and the three lock bytes
/// ride at the end, 899-902). The writer mirrors the pin's `pos` walk:
/// floats little-endian (`Utils.FloatToBytes`), vectors as their components,
/// the UUID's bytes (877's `normalMapTexture.ToBytes`), the u16 little-endian
/// (`Utils.UInt16ToBytes`) and `Convert.ToByte`'s 0/1 for the three bools.
pub fn light_share_block(ls: &RegionLightShareData) -> [u8; LIGHT_SHARE_BLOCK_LEN] {
    let mut block = [0u8; LIGHT_SHARE_BLOCK_LEN];
    let mut pos = 0usize;
    floats(
        &mut block,
        &mut pos,
        &[ls.water_color[0], ls.water_color[1], ls.water_color[2]],
    );
    floats(&mut block, &mut pos, &[ls.water_fog_density_exponent]);
    floats(&mut block, &mut pos, &[ls.underwater_fog_modifier]);
    floats(
        &mut block,
        &mut pos,
        &[
            ls.reflection_wavelet_scale[0],
            ls.reflection_wavelet_scale[1],
            ls.reflection_wavelet_scale[2],
        ],
    );
    floats(&mut block, &mut pos, &[ls.fresnel_scale]);
    floats(&mut block, &mut pos, &[ls.fresnel_offset]);
    floats(&mut block, &mut pos, &[ls.refract_scale_above]);
    floats(&mut block, &mut pos, &[ls.refract_scale_below]);
    floats(&mut block, &mut pos, &[ls.blur_multiplier]);
    floats(
        &mut block,
        &mut pos,
        &[
            ls.big_wave_direction[0],
            ls.big_wave_direction[1],
            ls.little_wave_direction[0],
            ls.little_wave_direction[1],
        ],
    );
    block[pos..pos + 16].copy_from_slice(ls.normal_map_texture.as_bytes());
    pos += 16;
    floats(
        &mut block,
        &mut pos,
        &[ls.horizon[0], ls.horizon[1], ls.horizon[2], ls.horizon[3]],
    );
    floats(&mut block, &mut pos, &[ls.haze_horizon]);
    floats(
        &mut block,
        &mut pos,
        &[
            ls.blue_density[0],
            ls.blue_density[1],
            ls.blue_density[2],
            ls.blue_density[3],
        ],
    );
    floats(&mut block, &mut pos, &[ls.haze_density]);
    floats(&mut block, &mut pos, &[ls.density_multiplier]);
    floats(&mut block, &mut pos, &[ls.distance_multiplier]);
    floats(
        &mut block,
        &mut pos,
        &[
            ls.sun_moon_color[0],
            ls.sun_moon_color[1],
            ls.sun_moon_color[2],
            ls.sun_moon_color[3],
        ],
    );
    floats(&mut block, &mut pos, &[ls.sun_moon_position]);
    floats(
        &mut block,
        &mut pos,
        &[ls.ambient[0], ls.ambient[1], ls.ambient[2], ls.ambient[3]],
    );
    floats(&mut block, &mut pos, &[ls.east_angle]);
    floats(&mut block, &mut pos, &[ls.sun_glow_focus]);
    floats(&mut block, &mut pos, &[ls.sun_glow_size]);
    floats(&mut block, &mut pos, &[ls.scene_gamma]);
    floats(&mut block, &mut pos, &[ls.star_brightness]);
    floats(
        &mut block,
        &mut pos,
        &[
            ls.cloud_color[0],
            ls.cloud_color[1],
            ls.cloud_color[2],
            ls.cloud_color[3],
        ],
    );
    floats(
        &mut block,
        &mut pos,
        &[
            ls.cloud_xy_density[0],
            ls.cloud_xy_density[1],
            ls.cloud_xy_density[2],
        ],
    );
    floats(&mut block, &mut pos, &[ls.cloud_coverage]);
    floats(&mut block, &mut pos, &[ls.cloud_scale]);
    floats(
        &mut block,
        &mut pos,
        &[
            ls.cloud_detail_xy_density[0],
            ls.cloud_detail_xy_density[1],
            ls.cloud_detail_xy_density[2],
        ],
    );
    floats(&mut block, &mut pos, &[ls.cloud_scroll_x]);
    floats(&mut block, &mut pos, &[ls.cloud_scroll_y]);
    block[pos..pos + 2].copy_from_slice(&ls.max_altitude.to_le_bytes());
    pos += 2;
    block[pos] = u8::from(ls.cloud_scroll_x_lock);
    pos += 1;
    block[pos] = u8::from(ls.cloud_scroll_y_lock);
    pos += 1;
    block[pos] = u8::from(ls.draw_classic_clouds);
    debug_assert_eq!(pos + 1, LIGHT_SHARE_BLOCK_LEN);
    block
}

/// The per-call spec the region's light-share push posts and the frame's
/// refresh walk consumes (`EnvironmentModule.WindlightRefresh` 259-288 and
/// `WindlightRefreshForced` 290-316). One spec carries both forms: `forced`
/// is the pin's `isp`, `None` the walk.
#[derive(Clone)]
pub struct RefreshSpec {
    /// `WindlightRefreshForced`'s presence (290), or `None` for the
    /// `ForEachRootScenePresence` walk (259-288).
    pub forced: Option<Uuid>,
    /// The pin's `interpolate` argument, which reaches the windlight-refresh
    /// event's `Interpolate` element (`> 0 ? 1 : 0`,
    /// `EventQueueGetHandlers.cs` 453-458).
    pub interpolate: i32,
    /// The pin's `forRegion` argument (259): the walk's `0x8000` branch
    /// reaches the estate's `HandleRegionInfoRequest` only when it is true
    /// (274-277); the forced form calls it unconditionally (307).
    pub for_region: bool,
    /// The per-viewer caps registration: the region's `CapsRegistry` seed
    /// flags for the agent, or the no-registration state. The walk cannot read
    /// the registry itself — the scene crate does not depend on
    /// `ferroan-client` — so the region closes over it.
    pub caps: Arc<dyn Fn(Uuid) -> ViewerCapsState + Send + Sync>,
    /// `m_eventQueue.WindlightRefreshEvent(interpolate, agentId)` (280, 310):
    /// the region's closure builds the entry
    /// `ferroan_client::windlight_refresh_event` and enqueues it on the
    /// viewer's own queue. The answer is whether the queue took it — the pin
    /// ignores a refused enqueue, and the report counts the refusals.
    pub event_sink: Arc<dyn Fn(Uuid, i32) -> bool + Send + Sync>,
    /// `MakeLightShareData` 857-906's answer for this refresh: `None` is the
    /// pin's null (no region environment), which `SendLightShare` 908-914
    /// answers with `WindlightReset`. Precomputed for the whole walk because
    /// the block has no side effect and the pin's `ls ??=` (284, 313) builds
    /// it once however many legacy viewers the walk reaches.
    pub light_share: Option<Vec<Vec<u8>>>,
}

/// What one refresh did, for the tests and the region's records. The pin
/// counts nothing; every field here is an observation the row's closing list
/// names — the event branch's deliveries, the two light-share observables
/// (`Windlight` and `WindlightReset`), the estate call the row records as
/// pending under P5.13b, and the forced form's land updates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefreshReport {
    /// The viewers the walk reached: root presences with an open circuit for
    /// the walk, the one presence for the forced form. The pin's skips —
    /// in-transit, NPC, deleted, child, inactive — leave the walk before this
    /// count, structurally: Ferroan seats no viewer for an NPC, represents no
    /// in-transit presence, holds no deleted-presence state, and gates the
    /// walk on `is_root` and `is_open`.
    pub walked: usize,
    /// `WindlightRefreshEvent` enqueues the sink took.
    pub events: usize,
    /// The sink's refusals (queue closed or full).
    pub events_refused: usize,
    /// `SendLightShare` sends, both methods.
    pub light_share: usize,
    /// Of those, the `WindlightReset` ones — the null or empty block.
    pub light_share_reset: usize,
    /// The viewers whose `0x8000` branch reached `HandleRegionInfoRequest`,
    /// which this row records as pending under P5.13b and does not call.
    pub estate_pending: usize,
    /// The forced form's `SendLandUpdateToClient` sends (301-306), the parcel
    /// land updates that ride before the estate call.
    pub land_updates: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The CLR's answers for `(ushort)float`, **recorded at the pin** and not
    /// transcribed from a probe: the case `lightshare-max-altitude-cast`
    /// places each of the sixteen shapes in the sky frame the pin's own lookup
    /// reads (ViewerEnvironment.cs 296-299), runs the pin's compiled
    /// `ToLightShare` (270-329) over it — the cast is 313's
    /// `ls.maxAltitude = (ushort)sky.max_y;` — and records the `int32` the
    /// conversion takes first and the `ushort` it lands in. `cargo xtask
    /// environment-module verify` re-derives both columns from the pin's
    /// runtime, so neither the recording nor the port can drift without a red,
    /// and a runtime that stopped saturating would redden here rather than
    /// ship. The module's replay drives the same rows through the port's own
    /// `to_light_share`, so the cast is checked on the path it rides and not
    /// only through the helper.
    #[test]
    fn the_ushort_cast_matches_the_clr_on_every_shape() {
        // The same document the module's replay reads: the cast's answers are
        // a light-share observation and ride in the fixture that carries the
        // rest of the surface, so no second fixture is generated for them.
        const FIXTURE: &str = include_str!("../../../fixtures/environment-module/module.json");
        let fixture: serde_json::Value = serde_json::from_str(FIXTURE).expect("the fixture parses");
        let rows = cast_rows(fixture);
        assert_eq!(rows.len(), 16, "the pin recorded sixteen shapes");
        for row in rows {
            let bits = u32::from_str_radix(
                row["input_bits"].as_str().expect("the row's bits are hex"),
                16,
            )
            .expect("the bits are hexadecimal");
            let value = f32::from_bits(bits);
            assert_eq!(
                value as i32,
                i32::try_from(row["as_int"].as_i64().expect("the row's int32 step"))
                    .expect("the pin's int32 step fits an i32"),
                "{value}: the CLR's int32 step"
            );
            assert_eq!(
                csharp_ushort(value),
                u16::try_from(row["max_altitude"].as_i64().expect("the row's altitude"))
                    .expect("the pin's answer fits a ushort"),
                "{value}: the CLR's `(ushort)float`"
            );
        }
    }

    /// The sixteen recorded rows of the cast case, in the order the pin
    /// answered them.
    fn cast_rows(fixture: serde_json::Value) -> Vec<serde_json::Value> {
        let case = fixture["cases"]
            .as_array()
            .expect("the fixture carries cases")
            .iter()
            .find(|case| case["spec"]["name"].as_str() == Some("lightshare-max-altitude-cast"))
            .unwrap_or_else(|| panic!("the fixture carries the cast case"));
        case["observed"]["light_share"]
            .as_array()
            .and_then(|probes| probes.first().map(|probe| probe["rows"].clone()))
            .and_then(|rows| rows.as_array().cloned())
            .unwrap_or_else(|| panic!("the cast probe recorded its rows"))
    }

    /// The word builder against the pin's four shapes: the cache-on base, the
    /// cache-off `(flags & 4) | 2`, the six caps ORs and the `SentTPBR`
    /// preservation. The bits are the enum's own (IClientAPI.cs 605-611).
    #[test]
    fn the_word_builds_the_pins_four_shapes() {
        // 13750: cache on, the base stands, no registration.
        assert_eq!(viewer_caps_word(0x5, true, &ViewerCapsState::none()), 0x5);
        // 13752: cache off, bit 1 dropped, bit 2 kept, probes disabled.
        assert_eq!(viewer_caps_word(0x7, false, &ViewerCapsState::none()), 6);
        assert_eq!(viewer_caps_word(0x0, false, &ViewerCapsState::none()), 2);
        // 13755-13780: each bit ORs in on top of the base.
        let caps = ViewerCapsBits {
            seeds_sent: true,
            object_anim: true,
            wl_env: true,
            adv_env: true,
            pbr: true,
            tpbr: true,
        };
        assert_eq!(
            viewer_caps_word(
                0,
                true,
                &ViewerCapsState {
                    caps: Some(caps),
                    sent_tpbr: false
                }
            ),
            VIEWER_SEEDS_SENT
                | VIEWER_OBJECT_ANIM
                | VIEWER_WL_ENV
                | VIEWER_ADV_ENV
                | VIEWER_PBR
                | VIEWER_TPBR
        );
        // 13783: the stored `SentTPBR` bit survives a rebuild with no
        // registration, and the two AdvEnv-relevant bits are the ones the
        // walk branches on.
        assert_eq!(
            viewer_caps_word(
                0,
                true,
                &ViewerCapsState {
                    caps: None,
                    sent_tpbr: true
                }
            ),
            VIEWER_SENT_TPBR
        );
        let state = ViewerCapsState {
            caps: Some(ViewerCapsBits {
                wl_env: true,
                ..ViewerCapsBits::default()
            }),
            sent_tpbr: false,
        };
        let word = viewer_caps_word(0, false, &state);
        assert_eq!(word & VIEWER_ADV_ENV, 0);
        assert_eq!(word & VIEWER_WL_ENV, VIEWER_WL_ENV);
    }

    /// The block's shape: 249 bytes, the default word's first three floats at
    /// offset 0 (`waterColor`), the default UUID's bytes at 68 (`horizon` at
    /// 84), the u16 `maxAltitude` 1605 little-endian at 244 and the three
    /// lock bytes `Convert.ToByte`'s 0/0/1 at 246-248.
    #[test]
    fn the_default_block_carries_the_default_word_at_the_pins_offsets() {
        let ls = RegionLightShareData::default();
        let block = light_share_block(&ls);
        assert_eq!(block.len(), LIGHT_SHARE_BLOCK_LEN);
        let mut head = Vec::new();
        for value in [4.0f32, 38.0, 64.0] {
            head.extend_from_slice(&value.to_le_bytes());
        }
        assert_eq!(&block[0..12], &head[..], "waterColor");
        // The offsets the pin's `pos` walk lands on: `normalMapTexture` at
        // 68 (12+4+4+12+4+4+4+4+4+8+8), `horizon` at 84, `maxAltitude` at
        // 244 and the three `Convert.ToByte` bools at 246-248.
        // The pin's UUID string (ViewerEnvironment.cs 48), transcribed a
        // second time here so the Default's byte list above and this cannot
        // both carry the same slip: the fixture's recorded block is the third
        // reading, and the replay compares it byte for byte.
        let normal_map =
            Uuid::parse_str("822ded49-9a6c-f61c-cb89-6df54f42cdf4").expect("the pin's UUID");
        assert_eq!(&block[68..84], normal_map.as_bytes(), "normalMapTexture");
        assert_eq!(ls.normal_map_texture, normal_map, "the Default's own UUID");
        assert_eq!(
            &block[84..100],
            [0.25f32, 0.25, 0.32, 0.32]
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>(),
            "horizon"
        );
        assert_eq!(&block[244..246], &1605u16.to_le_bytes(), "maxAltitude");
        assert_eq!(block[246], 0, "cloudScrollXLock");
        assert_eq!(block[247], 0, "cloudScrollYLock");
        assert_eq!(block[248], 1, "drawClassicClouds");
    }

    /// The round trip Q462 calls: one fixed environment through
    /// `FromLightShare` and back. The round trip is the pin's own computation
    /// and not an involution — the probe of the port answers, and the pin
    /// answers the same, three structural movements that this test pins as
    /// measured values: the sky frames store no W for the four `Vector4`
    /// words, so those come back as 1 (305, 306, 307, 314); the glow remap
    /// `(2 - g) * 20` and `(2 - glow) / 20` moves `sunGlowSize` by exactly
    /// −1.9 per pass (249 against 319); and the angles survive only at
    /// their fixed points — `0.25` and `0` come back exact, while the default
    /// `0.317` would not (it answers `0.183` with an east angle of `0.5`).
    /// The recorded fixture carries the pin's own richer round trip and the
    /// replay compares this port's answer to it byte for byte.
    #[test]
    fn one_fixed_environment_round_trips_through_the_two_conversions() {
        let original = RegionLightShareData {
            sun_moon_position: 0.25,
            ..RegionLightShareData::default()
        };
        let mut environment = ViewerEnvironment::new();
        environment.from_light_share(&original);
        // The cycle is the pin's: one water frame, one sky frame, the two
        // track entries at −1.
        assert_eq!(environment.cycle.name.as_deref(), Some("Lightshare"));
        assert_eq!(environment.cycle.water_frames.len(), 1);
        assert_eq!(environment.cycle.sky_frames.len(), 1);
        assert_eq!(environment.cycle.water_track.len(), 1);
        assert_eq!(environment.cycle.sky_track0.len(), 1);
        assert_eq!(environment.cycle.water_track[0].time, -1.0);
        assert_eq!(
            environment.cycle.water_track[0].frame_name,
            "LightshareWater"
        );
        assert_eq!(environment.cycle.sky_track0[0].frame_name, "LightshareSky");

        let back = environment.to_light_share();
        let mut expected = original.clone();
        // The W components the sky frames do not store (305, 306, 307, 314).
        expected.ambient[3] = 1.0;
        expected.horizon[3] = 1.0;
        expected.blue_density[3] = 1.0;
        expected.cloud_color[3] = 1.0;
        // The glow remap's −1.9 (249 against 319): `g - 1.9` in exact
        // f32 arithmetic for this word's value, measured.
        expected.sun_glow_size = -0.15;
        assert_eq!(back, expected, "the round trip differs");
        // The angles at their fixed point: `0.25` and `0` come back exact,
        // not merely close (302-303's `0.5f / MathF.PI` scale and the
        // `convertFromAngles`/`convertToAngles` pair).
        assert_eq!(back.sun_moon_position.to_bits(), 0.25f32.to_bits());
        assert_eq!(back.east_angle.to_bits(), 0.0f32.to_bits());
    }
}
