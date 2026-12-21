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
//   Source/OpenSim.Region.CoreModules/World/Sound/SoundModule.cs
//     (SoundFlags 46-56, PlayAttachedSound 122-160 with its null-group check
//      135-137, StopSound 260-273, PreloadSound 275-313 with the
//      `radius *= 4.0f * radius` at 287 and 307 and the strict less-than at
//      290 and 310, TriggerSound 163-209, TriggerSoundLimited 427-454,
//      SetSoundQueueing 456-460)
//   Source/OpenSim.Framework/Util.cs
//     (GetDistanceTo 281-284, IsInsideBox 1622-1626)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   libopenmetaverse/OpenMetaverse.Types/Vector3.cs
//     (Distance 717-720, DistanceSquared 723-729)
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The arithmetic `SoundModule.TriggerSound` and `TriggerSoundLimited` do.
//!
//! Each helper here is one pinned C# expression, kept at that expression's
//! precision. `SoundModule` holds `MaxDistance` as a `float` and a part's
//! `SoundRadius` as a `double`, so the radius is narrowed to a `float` before
//! it is squared and the comparison stays `float` against `float`
//! (`SoundModule.cs` 191-202). `TriggerSoundLimited` goes the other way:
//! `Util.GetDistanceTo` returns a `double` that only ever holds a `float`, and
//! the gain scale is done in `double` before the packet's `float`
//! (`SoundModule.cs` 438-452).
//!
//! `Vector3.Distance` is `(float)Math.Sqrt(DistanceSquared(...))`: the square
//! root is taken in `double` and narrowed once, which is not the same as
//! `MathF.Sqrt` on a value near a rounding boundary. [`distance`] follows the
//! pin, and `fixtures/sound/geometry.json` records the pin's own answers
//! (`cargo xtask sound generate`).

use uuid::Uuid;

/// `SoundModule.MaxDistance`. `Initialise` (64–80) sets 100.0f when the ini
/// has no `[Sounds]` section and defaults the key to 100.0f when it does, and
/// `RegionServerDefaults.ini` 2957–2962 ships that same value. A scene with no
/// region installed uses this until [`crate::frame`] takes the ini's number.
pub(crate) const DEFAULT_MAX_DISTANCE: f32 = 100.0;

/// `ISoundModule.TriggerSound`'s arguments (`SoundModule.cs` 163-164). A
/// viewer's `SoundTrigger` reaches it with the circuit's own agent id as the
/// owner, object and parent, because `HandleSoundTrigger` substitutes it for
/// the three uuids the packet carries as zeroes (`LLClientView.cs`
/// 9521-9524). `gain` stays a `double` here and the packet narrows it, as
/// 207 does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggerSound {
    pub sound_id: Uuid,
    pub owner_id: Uuid,
    pub object_id: Uuid,
    pub parent_id: Uuid,
    pub gain: f64,
    pub position: [f32; 3],
    pub handle: u64,
}

/// `ISoundModule.TriggerSoundLimited`'s arguments (`SoundModule.cs`
/// 427-428). `min` and `max` are the box a presence must stand in, and the
/// sound is zero-checked before the part is looked up (430-434).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggerSoundLimited {
    pub object_id: Uuid,
    pub sound: Uuid,
    pub volume: f64,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// `ISoundModule.LoopSound`'s arguments (`SoundModule.cs` 323–324, and the
/// part overload at 348–349, which takes the part instead of the id and reads
/// the same four).
///
/// `volume` is a `double` and `LoopSound` writes it straight onto
/// `SceneObjectPart.SoundGain` (339, 361), also a `double`
/// (`SceneObjectPart.cs` 268), with **no clamp** — the clamp is `SendSound`'s
/// (380, 407) and `AdjustSoundGain`'s (`SceneObjectPart.cs` 2211–2214), and
/// neither runs on this path. A volume past 1 or a NaN is stored as given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopSound {
    pub object_id: Uuid,
    pub sound_id: Uuid,
    pub volume: f64,
    pub is_master: bool,
    pub is_slave: bool,
}

/// `ISoundModule.SendSound`'s arguments (`SoundModule.cs` 370–372, and the
/// part overload at 400–402).
///
/// The pin's seventh parameter, `byte flags`, is never read by either overload:
/// the word that reaches `PlayAttachedSound` is built at 389–395 from
/// `isMaster` and `useMaster` alone, so this carries no field for it.
/// `triggered` chooses `TriggerSound` (385–386) or `PlayAttachedSound`
/// (387–397).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SendSound {
    pub object_id: Uuid,
    pub sound_id: Uuid,
    pub volume: f64,
    pub triggered: bool,
    pub use_master: bool,
    pub is_master: bool,
}

/// The gain change `SceneObjectPart.AdjustSoundGain` (`SceneObjectPart.cs`
/// 2209–2220) sends: `volume`, clamped by its own two `if`s at 2211–2214, to
/// every root client through `SendAttachedSoundGainChange`
/// (`LLClientView.cs` 3341–3348).
///
/// `object_id` is the part's own UUID, which is what 2218 passes; the method
/// writes no field on the part, so a gain change leaves `SoundGain` standing
/// at whatever `LoopSound` or a restore left there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GainChange {
    pub object_id: Uuid,
    pub volume: f64,
}

/// `ISoundModule.PreloadSound`'s arguments (`SoundModule.cs` 275, and the part
/// overload at 295, which takes the part instead of the id and reads the same
/// two off it).
///
/// The pin refuses a zero `soundID` before the lookup (277, 297), and the part
/// overload has no lookup to refuse. `StopSound` (260–273) and
/// `SetSoundQueueing` (456–460) carry one argument each and travel as the bare
/// id and id-plus-bool the frame's inbound slots take.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreloadSound {
    pub object_id: Uuid,
    pub sound_id: Uuid,
}

/// `Vector3.DistanceSquared` (`Vector3.cs` 723-729): the three differences in
/// `float`, then `x * x + y * y + z * z`, which C# groups left to right.
pub(crate) fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    let x = a[0] - b[0];
    let y = a[1] - b[1];
    let z = a[2] - b[2];
    x * x + y * y + z * z
}

/// `Vector3.Distance` (`Vector3.cs` 717-720): `(float)Math.Sqrt` of the
/// squared distance. The root is taken in `double` and narrowed once.
pub(crate) fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let squared = f64::from(distance_squared(a, b));
    squared.sqrt() as f32
}

/// `Util.GetDistanceTo` (`Util.cs` 281-284), which returns
/// `Vector3.Distance(a, b)` as a `double`. The value is a narrowed `float`,
/// widened again; `TriggerSoundLimited` compares and scales it in `double`.
pub(crate) fn get_distance_to(a: [f32; 3], b: [f32; 3]) -> f64 {
    f64::from(distance(a, b))
}

/// `Util.IsInsideBox` (`Util.cs` 1622-1626): all six faces are inclusive, so
/// a presence exactly on `min` or `max` on any axis is inside.
pub(crate) fn is_inside_box(v: [f32; 3], min: [f32; 3], max: [f32; 3]) -> bool {
    v[0] >= min[0]
        && v[1] >= min[1]
        && v[2] >= min[2]
        && v[0] <= max[0]
        && v[1] <= max[1]
        && v[2] <= max[2]
}

/// `TriggerSound` 191-199: the part's `SoundRadius` narrowed to a `float`
/// (191), replaced by `MaxDistance` when that is zero (192-196), then squared
/// in `float` (199, `radius *= radius;` on the `float radius` declared at 166).
///
/// The second element is the radius the part is left holding. It differs from
/// `None` only on the zero path, where the pin writes `MaxDistance` back onto
/// the part (`part.SoundRadius = MaxDistance`, 195).
pub(crate) fn trigger_radius(part_radius: f64, max_distance: f32) -> (f32, Option<f32>) {
    let mut radius = part_radius as f32;
    let mut written = None;
    if radius == 0.0 {
        radius = max_distance;
        written = Some(max_distance);
    }
    (radius * radius, written)
}

/// `TriggerSoundLimited` 447: `volume * ((MaxDistance - dis) / MaxDistance)`.
/// `MaxDistance` is a `float` and `dis` and `volume` are `double`s, so C#
/// promotes `MaxDistance` and the whole scale is `double`. The packet's gain
/// is `(float)thisSpGain` (452). `fixtures/sound/geometry.json` `gain_scale`
/// records both this and the same line in single precision, from the pin.
pub(crate) fn limited_gain(volume: f64, dis: f64, max_distance: f32) -> f32 {
    let max = f64::from(max_distance);
    let scaled = volume * ((max - dis) / max);
    scaled as f32
}

/// `TriggerSound` 202-203, as the pin writes it: `if (DistanceSquared(...) >
/// radius) return;`. That `return` is the delegate's, not the method's: it sits
/// inside the `delegate(ScenePresence sp)` handed to
/// `m_scene.ForEachRootScenePresence` at 200, so it skips one presence and the
/// loop goes on to the next. The port's `continue` in `Scene::trigger_sound` is
/// that behaviour; a `break` would serve fewer presences than the pin does.
/// A presence exactly at the radius is therefore served, and so is one under a
/// radius that is not a number, because C#'s `>` is false against NaN and this
/// stays false too. Both sides are `float`s.
pub(crate) fn beyond_squared(squared: f32, radius_squared: f32) -> bool {
    squared > radius_squared
}

/// `TriggerSoundLimited` 440, as the pin writes it: `if (dis > MaxDistance)
/// return;`, and the `return` at 444 for the box. Both are the delegate's, not
/// the method's: they sit inside the `delegate(ScenePresence sp)` handed to
/// `m_scene.ForEachRootScenePresence` at 436, so each skips one presence and
/// the loop goes on. One exactly at the limit is served. The distance is a
/// `double` and the limit a `float`, which C# promotes.
pub(crate) fn beyond_max(dis: f64, max_distance: f32) -> bool {
    dis > f64::from(max_distance)
}

/// `SoundModule.SoundFlags` (`SoundModule.cs` 46–56), the bits `LoopSound`,
/// `SendSound`, `PlayAttachedSound` and `StopSound` write. The pin's enum also
/// carries `SYNC_PENDING` (8) and `SYNC_MASK` (14, the three sync bits
/// OR-ed); `fixtures/sound/geometry.json` `sound_flags` records all eight from
/// the pin, and `crate::sound`'s own test checks the four `LoopSound` and
/// `SendSound` do not write against the document, so a fixture that changed
/// cannot pass unnoticed under code that never reads them. `STOP` is
/// `StopSound`'s (266–273), which Q613 writes.
pub(crate) const FLAG_LOOP: u8 = 1;
pub(crate) const FLAG_SYNC_MASTER: u8 = 2;
pub(crate) const FLAG_SYNC_SLAVE: u8 = 4;
pub(crate) const FLAG_QUEUE: u8 = 16;
/// `SoundFlags.STOP` (32), the word `StopSound` 269 assigns — the assignment
/// replaces whatever the flags held, it does not add to it.
pub(crate) const FLAG_STOP: u8 = 32;

/// `LoopSound` 329–336, and its part overload at 351–358: `byte iflags = 1;`
/// — the loop bit is set unconditionally, before any test — then `SYNC_MASTER`
/// for `isMaster` (330–331), `SYNC_SLAVE` for `isSlave` (333–334) and `QUEUE`
/// when the part queues (335–336). The pin's own comment sits above the slave
/// test ("TODO check viewer seems to accept both"), so both bits can stand at
/// once and this sets both when they do.
///
/// The queue bit reads the part's stored `SoundQueueing`, not an argument:
/// `SceneObjectPart.SoundQueueing` (`SceneObjectPart.cs` 278), which the object
/// XML carries (`SceneObjectSerializer.cs` 534, 897–900, 1817) and
/// `SetSoundQueueing` (456–460) writes — Q613 ports that writer, so a part
/// carries the value its archive held until a script row calls it, and the
/// bit is reachable from there on.
pub(crate) fn loop_sound_flags(is_master: bool, is_slave: bool, queueing: bool) -> u8 {
    let mut flags = FLAG_LOOP;
    if is_master {
        flags |= FLAG_SYNC_MASTER;
    }
    if is_slave {
        flags |= FLAG_SYNC_SLAVE;
    }
    if queueing {
        flags |= FLAG_QUEUE;
    }
    flags
}

/// `SendSound` 389–395, and its part overload at 416–422: `byte bflags = 0;`,
/// then `isMaster` sets `SYNC_MASTER` (391–392) and `useMaster` sets
/// `SYNC_SLAVE` (394–395).
///
/// The pin's two parameter names are crossed on this one line: the argument
/// called `useMaster` writes the *slave* bit, under the same "TODO check viewer
/// seems to accept both" comment `LoopSound` carries. This port keeps the
/// crossing, because the word is what reaches the viewer.
///
/// `SendSound`'s own `byte flags` parameter (371, 401) is never read by either
/// overload — the word is built here from the two booleans alone — so the
/// request carries no field for it.
pub(crate) fn send_sound_flags(is_master: bool, use_master: bool) -> u8 {
    let mut flags = 0;
    if is_master {
        flags |= FLAG_SYNC_MASTER;
    }
    if use_master {
        flags |= FLAG_SYNC_SLAVE;
    }
    flags
}

/// `Utils.Clamp`, as `SendSound` 380 and 407 call it:
/// `volume = Utils.Clamp(volume, 0, 1);`.
///
/// The symbol is **`OpenMetaverse.Utils.Clamp(double, double, double)`**, from
/// the `using OpenMetaverse;` at `SoundModule.cs` 30 and the
/// `UtopiaSkye.OpenMetaverse.Types` 1.2.9 package `Directory.Build.props`
/// references — not `OpenSim.Framework.Util.Clamp<T>` at `Util.cs` 644–653,
/// which the same name almost suggests and which orders with `CompareTo`. The
/// two disagree on a NaN: `Util.Clamp` answers `min` because .NET orders NaN
/// below every value, while the package the pin actually calls answers `max`.
/// `fixtures/sound/geometry.json` `volume_clamp` records both answers for every
/// case, so the resolution is measured and not argued.
///
/// The transcription is the rule the recorded answers fit, and the fixture is
/// its proof at the two limits `SendSound` passes; the package's own body is
/// not in the pin's sources — it arrives inside the
/// `UtopiaSkye.OpenMetaverse.Types` 1.2.9 assembly — so no mechanism is
/// claimed below, only the answers. Two of them are not what a reading of
/// "clamp" suggests:
///
/// * the minimum test is `<=`, not `<`, so a negative zero at a minimum of
///   zero answers **positive** zero. The fixture records that pair: `-0`
///   answers `0000000000000000` where the framework's control keeps
///   `8000000000000000`. A sign normalisation would answer the same at this
///   minimum and could differ at another, and none is asserted here —
///   `SendSound` passes only 0 and 1, and both limits are covered;
/// * a NaN answers **`max`** (`3ff0000000000000`), which is not what the
///   three comparisons alone suggest: a body that tested each limit and fell
///   through would hand the NaN back. `OpenSim.Framework.Util.Clamp` orders
///   with `CompareTo`, which puts a NaN below every value, and answers `min`
///   for the same input — the two clamps parting on exactly this case.
pub(crate) fn utils_clamp(value: f64, min: f64, max: f64) -> f64 {
    if value <= min {
        min
    } else if value.is_nan() || value > max {
        max
    } else {
        value
    }
}

/// `SendSound` 380 and 407 at the two limits the pin passes. The clamped
/// `volume` is what reaches `TriggerSound` (386, 413) and
/// `PlayAttachedSound` (396, 423), and so the packet's gain.
pub(crate) fn clamp_volume(volume: f64) -> f64 {
    utils_clamp(volume, 0.0, 1.0)
}

/// `SceneObjectPart.AdjustSoundGain` 2211–2214, the gain change's own clamp:
/// `if (volume > 1) volume = 1; if (volume < 0) volume = 0;`.
///
/// This is **not** `Utils.Clamp`, and the difference is observable. A NaN
/// fails both of the pin's tests and stays a NaN, so
/// `SendAttachedSoundGainChange` (3341–3348) carries `(float)volume` = NaN to
/// every root client; the same NaN through `SendSound`'s clamp answers 1.
/// `fixtures/sound/geometry.json` `volume_clamp` records the `Utils.Clamp`
/// half of that pair from the pin; the two `if`s are read from
/// `SceneObjectPart.cs`, which the oracle cannot reach without a `Scene`
/// (docs/found/Q612.md).
// The two tests are kept as the pin writes them rather than as `clamp`, which
// would hand a `-0.0` gain back as `+0.0` where the pin's `< 0` lets it stand
// and `SendAttachedSoundGainChange` carries the sign to every root client.
#[allow(clippy::manual_clamp)]
pub(crate) fn adjust_gain_clamp(volume: f64) -> f64 {
    // The pin's two assignments in its order (2211–2212, then 2213–2214).
    let mut gain = volume;
    if gain > 1.0 {
        gain = 1.0;
    }
    if gain < 0.0 {
        gain = 0.0;
    }
    gain
}

/// `LoopSound` 341–342, and its part overload at 363–364, and
/// `PlayAttachedSound` 128–129: `if (m_host.SoundRadius == 0)
/// m_host.SoundRadius = MaxDistance;` — the three sites are the pin's own
/// identical lines.
///
/// Two differences from [`trigger_radius`], both from the pin's types. Nothing
/// narrows here — `SoundRadius` is a `double` (`SceneObjectPart.cs` 270) and
/// `MaxDistance` a `float`, so C# widens the limit into the field — and no
/// square is taken, because a loop sound and an attached send have no distance
/// test. A `SoundRadius` that is not a number is not zero, so the pin leaves it
/// and so does this.
///
/// The answer is `Some` only on the zero path, where the pin writes the limit
/// back; `None` leaves the part's own radius standing, which is what the caller
/// already holds. [`preload_radius`] is the third spelling of the same test —
/// there the field narrows to a `float` first (280), so it lives beside that
/// function instead.
pub(crate) fn loop_sound_radius(part_radius: f64, max_distance: f32) -> Option<f64> {
    if part_radius == 0.0 {
        Some(f64::from(max_distance))
    } else {
        None
    }
}

/// `PreloadSound` 280–287, and the part overload at 300–307: the part's
/// `SoundRadius` narrowed to a `float` (280), a zero replaced by `MaxDistance`
/// and written back onto the part widened (281–285), then
/// `radius *= 4.0f * radius;` (287) — which is `radius * (4.0f * radius)`, the
/// inner product first and the whole line in `float`, and equals twice the
/// radius squared, the limit the strict `<` at 290 compares a squared distance
/// against.
///
/// The first element is that limit; the second is the write-back, `Some` only
/// on the zero path, where the pin stores the `float` `MaxDistance` into the
/// `double` field and the caller must store the same widening. A narrowed zero
/// covers a `double` that is `±0.0` and one small enough to narrow to zero
/// (C#'s `== 0` is true for either); a radius that is not a number is not
/// zero, so the pin leaves it, the limit stays a NaN and [`preload_reaches`]
/// serves nobody.
pub(crate) fn preload_radius(part_radius: f64, max_distance: f32) -> (f32, Option<f64>) {
    let mut radius = part_radius as f32;
    let mut written = None;
    if radius == 0.0 {
        radius = max_distance;
        // 284: `part.SoundRadius = radius;` — the `float` widened into the
        // `double` field, the same widening `LoopSound`'s write-back carries.
        written = Some(f64::from(max_distance));
    }
    // 287 as the pin writes it — `radius *= 4.0f * radius;` — the inner
    // `4.0f * radius` first, then the product, one rounding each, both in
    // `float`. The Rust suffix is `f32` where the pin's literal is `f`.
    (radius * (4.0f32 * radius), written)
}

/// `PreloadSound` 290, and the part overload at 310, as the pin writes it:
/// `if (Vector3.DistanceSquared(...) < radius)` serves the presence. The test
/// is **strict** — a squared distance exactly at the limit is not served — and
/// false against a NaN limit, C#'s `<` being false against either spelling, so
/// a part whose radius is not a number preloads nobody. Both sides are
/// `float`s; [`distance_squared`] is the pinned `Vector3.DistanceSquared`.
pub(crate) fn preload_reaches(squared: f32, limit: f32) -> bool {
    squared < limit
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A squared distance the pin records, read back from the fixture the
    /// sound oracle writes. See `fixtures/sound/README.md`.
    fn recorded() -> serde_json::Value {
        let text = include_str!("../../../fixtures/sound/geometry.json");
        serde_json::from_str(text).expect("sound geometry fixture")
    }

    fn vector(value: &serde_json::Value) -> [f32; 3] {
        let mut out = [0.0f32; 3];
        for (slot, item) in out.iter_mut().zip(value.as_array().expect("vector")) {
            *slot = item.as_f64().expect("number") as f32;
        }
        out
    }

    /// The fixture's `bits` field, which is the answer's IEEE-754 single
    /// precision pattern. Comparing the pattern, not a decimal, is what catches
    /// a port that narrowed once too many or squared in `double`.
    fn bits(value: &serde_json::Value) -> u32 {
        u32::from_str_radix(value.as_str().expect("hex bits"), 16).expect("hex bits")
    }

    /// Every recorded case must be read, so a fixture that lost a section
    /// cannot pass by iterating over nothing.
    fn cases_in(parent: &serde_json::Value, section: &str) -> Vec<serde_json::Value> {
        let found = parent[section]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture has no {section} section"));
        assert!(
            !found.is_empty(),
            "the fixture's {section} section is empty"
        );
        found.clone()
    }

    fn cases(document: &serde_json::Value, section: &str) -> Vec<serde_json::Value> {
        cases_in(&document["geometry"], section)
    }

    /// A value the oracle records as a decimal string. The pin writes it with
    /// `ToString("R")`, the shortest form that reads back exactly, so parsing
    /// it cannot lose the digits the arithmetic turned on.
    fn number(value: &serde_json::Value, name: &str) -> f64 {
        let text = value
            .as_str()
            .unwrap_or_else(|| panic!("{name}: the fixture records a decimal as a string"));
        text.parse()
            .unwrap_or_else(|error| panic!("{name}: {text} is not a decimal: {error}"))
    }

    #[test]
    fn distance_squared_matches_the_pinned_vector3() {
        let document = recorded();
        let mut seen = 0;
        for case in cases(&document, "distance_squared") {
            let a = vector(&case["a"]);
            let b = vector(&case["b"]);
            assert_eq!(
                distance_squared(a, b).to_bits(),
                bits(&case["bits"]),
                "{}: DistanceSquared({a:?}, {b:?})",
                case["name"].as_str().unwrap_or("?")
            );
            seen += 1;
        }
        assert_eq!(seen, 21, "every recorded case was read");
    }

    #[test]
    fn distance_is_the_pins_narrowed_sqrt() {
        let document = recorded();
        let mut seen = 0;
        for case in cases(&document, "distance") {
            let a = vector(&case["a"]);
            let b = vector(&case["b"]);
            assert_eq!(
                distance(a, b).to_bits(),
                bits(&case["bits"]),
                "{}: Distance({a:?}, {b:?})",
                case["name"].as_str().unwrap_or("?")
            );
            seen += 1;
        }
        assert_eq!(seen, 21, "every recorded case was read");
    }

    #[test]
    fn get_distance_to_is_the_pins_double() {
        let document = recorded();
        let mut seen = 0;
        for case in cases(&document, "get_distance_to") {
            let a = vector(&case["a"]);
            let b = vector(&case["b"]);
            // `Util.GetDistanceTo` returns a `double` that only ever holds a
            // narrowed `float`. The recorded bits are that `float`, so this
            // fails for a port that kept the root in `double`.
            let narrowed = f32::from_bits(bits(&case["bits"]));
            assert_eq!(
                get_distance_to(a, b),
                f64::from(narrowed),
                "{}: GetDistanceTo({a:?}, {b:?})",
                case["name"].as_str().unwrap_or("?")
            );
            seen += 1;
        }
        assert_eq!(seen, 21, "every recorded case was read");
    }

    #[test]
    fn is_inside_box_is_inclusive_on_every_face() {
        let document = recorded();
        let mut seen = 0;
        for case in cases(&document, "is_inside_box") {
            let v = vector(&case["v"]);
            let min = vector(&case["min"]);
            let max = vector(&case["max"]);
            let expected = case["value"].as_bool().expect("boolean");
            assert_eq!(
                is_inside_box(v, min, max),
                expected,
                "{}: IsInsideBox({v:?}, {min:?}, {max:?})",
                case["name"].as_str().unwrap_or("?")
            );
            seen += 1;
        }
        assert_eq!(seen, 20, "every recorded case was read");
    }

    #[test]
    fn the_pins_max_distance_is_the_frames_default() {
        let document = recorded();
        let sounds = &document["max_distance"];
        // The pin compares the key against the assembly file name plus the
        // type name; recorded so Q613's gate ports against the same text —
        // `SOUNDS_MODULE_NAME` in the region's config is that string.
        assert_eq!(
            sounds["module_name"].as_str().expect("module"),
            "OpenSim.Region.CoreModules.dll:SoundModule"
        );
        for section in [
            "no_section",
            "shipped_shape",
            "no_max_distance_key",
            "default_module_name",
        ] {
            let case = &sounds[section];
            assert!(
                case["enabled"].as_bool().expect("boolean"),
                "{section}: the module is on"
            );
            assert_eq!(
                bits(&case["max_distance_bits"]),
                DEFAULT_MAX_DISTANCE.to_bits(),
                "{section}: MaxDistance is the frame's default"
            );
        }
        // A custom key is read, and another module's name leaves it off. Both
        // are recorded; the gate the frame's doors run is Q613's, installed
        // from the region's parsed answer to this very comparison.
        assert_eq!(
            bits(&sounds["custom_distance"]["max_distance_bits"]),
            42.5f32.to_bits()
        );
        assert!(
            sounds["custom_distance"]["enabled"]
                .as_bool()
                .expect("boolean")
        );
        assert!(
            !sounds["other_module"]["enabled"]
                .as_bool()
                .expect("boolean")
        );
        assert_eq!(
            bits(&sounds["other_module"]["max_distance_bits"]),
            25.0f32.to_bits()
        );
    }

    #[test]
    fn a_zero_radius_becomes_max_distance_and_is_written_back() {
        let (squared, written) = trigger_radius(0.0, 100.0);
        assert_eq!(squared, 10_000.0);
        assert_eq!(written, Some(100.0));
    }

    #[test]
    fn a_set_radius_is_squared_in_float_and_not_written_back() {
        let (squared, written) = trigger_radius(12.5, 100.0);
        assert_eq!(squared, 156.25);
        assert_eq!(written, None);
        // The pin narrows before it squares (`float radius;` at 166,
        // `radius = (float)part.SoundRadius;` at 191, `radius *= radius;` at
        // 199), so the square is the float's and not the double's. The two
        // ways of moving that precision do not land in the same place: squaring
        // the `f64` this function was given, which is the mis-port the
        // signature invites, lands one ulp above at 0x448a9c7b and turns the
        // `assert_eq!` below red, while narrowing first and squaring in
        // `double` lands back at 0x448a9c7a — the pin's own answer, and the
        // bits `fixtures/sound/geometry.json` records for this number in its
        // `float-square-differs` case — so there is nothing to catch there.
        let (squared, written) = trigger_radius(33.3, 100.0);
        assert_eq!(written, None);
        assert_eq!(squared, 33.3f32 * 33.3f32);
        assert_ne!(f64::from(squared), 33.3f64 * 33.3f64);
    }

    #[test]
    fn a_negative_zero_radius_is_zero_and_is_written_back() {
        // C# `radius == 0` is true for -0.0, so the pin writes MaxDistance.
        let (squared, written) = trigger_radius(-0.0, 100.0);
        assert_eq!(squared, 10_000.0);
        assert_eq!(written, Some(100.0));
    }

    /// `TriggerSoundLimited` 447 and 452 against the gain the oracle records
    /// from the pin's own types. `all_float_bits` is the same line ported in
    /// single precision throughout — the port a reader of 447 is most likely to
    /// write — and five recorded cases tell the two apart, which is what pins
    /// C#'s promotion of the `float` `MaxDistance` to a `double`.
    #[test]
    fn the_gain_scale_is_done_in_double() {
        let document = recorded();
        let mut seen = 0;
        let mut told_apart = 0;
        for case in cases_in(&document, "gain_scale") {
            let name = case["name"].as_str().unwrap_or("?");
            let volume = number(&case["volume"], name);
            let dis = number(&case["dis"], name);
            let max_distance = number(&case["max_distance"], name) as f32;
            assert_eq!(
                max_distance.to_bits(),
                bits(&case["max_distance_bits"]),
                "{name}: the limit's decimal and its bits disagree"
            );

            let gain = limited_gain(volume, dis, max_distance);
            assert_eq!(
                gain.to_bits(),
                bits(&case["gain_bits"]),
                "{name}: volume {volume} at {dis} of {max_distance}"
            );
            // The recorded double narrows to the recorded bits, so 452's answer
            // is the same number however it is spelled.
            assert_eq!(
                (number(&case["gain"], name) as f32).to_bits(),
                bits(&case["gain_bits"]),
                "{name}: the gain's decimal narrows to different bits"
            );

            // 447 with every step single precision, which is the mistake the
            // recording exists to rule out.
            let all_float = volume as f32 * ((max_distance - dis as f32) / max_distance);
            assert_eq!(
                all_float.to_bits(),
                bits(&case["all_float_bits"]),
                "{name}: the recorded float port is not the one this test rules out"
            );
            if gain.to_bits() != bits(&case["all_float_bits"]) {
                told_apart += 1;
            }
            seen += 1;
        }
        assert_eq!(seen, 13, "every recorded case was read");
        assert_eq!(
            told_apart, 5,
            "the recorded cases that tell a float port from the pin's changed"
        );
    }

    /// A distance at the limit scales to zero, and one past it is refused by
    /// 440, so the scale never goes negative on a served presence.
    #[test]
    fn a_distance_at_or_past_the_limit_is_not_scaled_negative() {
        assert_eq!(limited_gain(0.8, 100.0, 100.0), 0.0);
        assert!(!beyond_max(100.0, 100.0));
        assert!(beyond_max(100.0000001, 100.0));
    }

    #[test]
    fn a_presence_at_the_radius_is_served() {
        assert!(!beyond_squared(10_000.0, 10_000.0));
        assert!(!beyond_squared(9_999.0, 10_000.0));
        assert!(beyond_squared(10_000.1, 10_000.0));
        // C#'s `>` against a NaN radius is false, so every presence is served.
        assert!(!beyond_squared(10_000.0, f32::NAN));
        assert!(!beyond_squared(f32::NAN, 10_000.0));
    }

    // ---------------------------------------------------------------------
    // Q612 — P5.73, Loop sound and gain change
    // ---------------------------------------------------------------------

    /// The fixture's 64-bit pattern, the `double` counterpart of [`bits`]. The
    /// clamps answer values a decimal would round — a NaN keeps its payload and
    /// a subnormal keeps its exponent — so the pattern is the answer.
    fn bits64(value: &serde_json::Value) -> u64 {
        u64::from_str_radix(value.as_str().expect("hex bits"), 16).expect("hex bits")
    }

    /// The sign bit of a `double` pattern.
    const SIGN_BIT: u64 = 0x8000_0000_0000_0000;

    /// `SoundModule.SoundFlags` (`SoundModule.cs` 46–56), read off the
    /// document the oracle writes from the pin's own enum.
    ///
    /// The five bits the module writes — `LoopSound`'s four and `StopSound`'s
    /// `STOP`, Q613 — are checked against the constants; the other three are
    /// checked against literals here, so a regeneration from a pin whose enum
    /// moved cannot pass unnoticed under code that never reads them.
    #[test]
    fn the_sound_flag_constants_are_the_pinned_ones() {
        let document = recorded();
        let flags = &document["sound_flags"];
        assert_eq!(
            flags["underlying_type"].as_str().expect("string"),
            "Byte",
            "the pin's enum is a byte"
        );
        for (constant, name) in [
            (FLAG_LOOP, "loop"),
            (FLAG_SYNC_MASTER, "sync_master"),
            (FLAG_SYNC_SLAVE, "sync_slave"),
            (FLAG_QUEUE, "queue"),
            (FLAG_STOP, "stop"),
        ] {
            assert_eq!(
                u64::from(constant),
                flags[name]
                    .as_u64()
                    .unwrap_or_else(|| panic!("the fixture has no {name}")),
                "{name}: the constant is not the pin's"
            );
        }
        for (name, expected) in [
            ("none", 0u64),
            ("sync_pending", 8),
            // `SYNC_MASK = SYNC_MASTER | SYNC_SLAVE | SYNC_PENDING`
            // (`SoundModule.cs` 55): 2 | 4 | 8. It is not the two sync bits
            // the module writes, and a port that reached for it as "the sync
            // mask" would drop `SYNC_PENDING` and land on 6.
            ("sync_mask", 14),
        ] {
            assert_eq!(
                flags[name]
                    .as_u64()
                    .unwrap_or_else(|| panic!("the fixture has no {name}")),
                expected,
                "{name}: the recorded value moved"
            );
        }
    }

    /// `LoopSound` 329–336: `byte iflags = 1;` stands before any test, and the
    /// master, slave and queue bits are each their own condition. The pin's
    /// comment at 332 ("TODO check viewer seems to accept both") sits above the
    /// slave test, so the master and slave bits are independent and both can
    /// stand.
    #[test]
    fn loop_sound_flags_set_the_loop_bit_before_any_test() {
        // The queue bit reads the part's stored `SoundQueueing`, not an
        // argument, so every combination of the three is reachable.
        assert_eq!(loop_sound_flags(false, false, false), FLAG_LOOP);
        assert_eq!(
            loop_sound_flags(true, false, false),
            FLAG_LOOP | FLAG_SYNC_MASTER
        );
        assert_eq!(
            loop_sound_flags(false, true, false),
            FLAG_LOOP | FLAG_SYNC_SLAVE
        );
        assert_eq!(
            loop_sound_flags(true, true, false),
            FLAG_LOOP | FLAG_SYNC_MASTER | FLAG_SYNC_SLAVE
        );
        assert_eq!(loop_sound_flags(false, false, true), FLAG_LOOP | FLAG_QUEUE);
        assert_eq!(
            loop_sound_flags(true, true, true),
            FLAG_LOOP | FLAG_SYNC_MASTER | FLAG_SYNC_SLAVE | FLAG_QUEUE
        );
        // The word never carries `SYNC_PENDING` (8) or `STOP` (32): neither is
        // in `LoopSound`'s three steps.
        let word = loop_sound_flags(true, true, true);
        assert_eq!(word & 0b1010_1000, 0, "no pending or stop bit");
        // And the queue bit is 16, not 8: a port that read `SYNC_PENDING`'s
        // value here would land on 9 and fail the first assertion above.
        assert_ne!(FLAG_QUEUE, 8);
    }

    /// `SendSound` 389–395: `byte bflags = 0;`, `isMaster` sets `SYNC_MASTER`
    /// and `useMaster` sets `SYNC_SLAVE`. The pin's two parameter names are
    /// crossed on that one line, and this keeps the crossing because the word
    /// is what reaches the viewer.
    #[test]
    fn send_sound_flags_cross_the_pins_two_names() {
        assert_eq!(send_sound_flags(false, false), 0);
        assert_eq!(send_sound_flags(true, false), FLAG_SYNC_MASTER);
        // The crossed pair: `useMaster` alone writes the *slave* bit. A port
        // that read the names literally would answer `SYNC_MASTER` here.
        assert_eq!(send_sound_flags(false, true), FLAG_SYNC_SLAVE);
        assert_ne!(send_sound_flags(false, true), FLAG_SYNC_MASTER);
        assert_eq!(
            send_sound_flags(true, true),
            FLAG_SYNC_MASTER | FLAG_SYNC_SLAVE
        );
        // Unlike `loop_sound_flags`, this word starts at zero: no loop bit.
        assert_eq!(send_sound_flags(false, false) & FLAG_LOOP, 0);
    }

    /// `SendSound` 380 and 407 against the pin's own `Utils.Clamp`, and against
    /// `OpenSim.Framework.Util.Clamp<T>` — the symbol the call site's spelling
    /// almost suggests and which is **not** what it calls.
    ///
    /// Every recorded case must match the package's answer, and every case
    /// where the two clamps disagree must *not* match the other one, so a port
    /// that resolved `Utils` to `Util` lands red on those cases rather than
    /// passing on a document that happened to agree.
    ///
    /// The disagreeing set itself is asserted, not just its non-emptiness:
    /// the patterns below are the fixture's own for the negative zero and the
    /// NaN, and a regeneration in which the two clamps parted on any other
    /// set — or on one case fewer — would otherwise leave the count green
    /// over documents that name the two.
    #[test]
    fn send_sounds_clamp_is_the_pinned_utils_clamp_and_not_the_framework_one() {
        let document = recorded();
        let section = &document["volume_clamp"];
        assert_eq!(
            section["limits"].as_str().expect("string"),
            "0, 1",
            "the limits `SendSound` passes"
        );
        let cases = section["cases"]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture has no volume_clamp cases"));
        assert!(!cases.is_empty(), "the recorded cases are empty");

        let mut seen = 0;
        let mut differed = 0;
        let mut differing_bits: Vec<&str> = Vec::new();
        for case in cases {
            let name = case["value"].as_str().unwrap_or("?");
            let value = number(case.get("value").expect("value"), name);
            let recorded = bits64(&case["value_bits"]);
            if value.is_nan() {
                // .NET's `double.NaN` carries the sign bit and Rust's does
                // not, and a NaN's decimal names no particular pattern, so
                // the sign is the one bit this check cannot hold. The payload
                // below it must still be the pin's.
                assert_eq!(
                    value.to_bits() & !SIGN_BIT,
                    recorded & !SIGN_BIT,
                    "{name}: the input's payload and its pattern disagree"
                );
            } else {
                assert_eq!(
                    value.to_bits(),
                    recorded,
                    "{name}: the input's decimal and its pattern disagree"
                );
            }

            let pinned = utils_clamp(value, 0.0, 1.0);
            assert_eq!(
                pinned.to_bits(),
                bits64(&case["utils_bits"]),
                "{name}: Utils.Clamp({value}, 0, 1) is not the pin's"
            );
            assert_eq!(
                number(&case["utils"], name).to_bits(),
                bits64(&case["utils_bits"]),
                "{name}: the recorded decimal is not the recorded pattern"
            );

            // The control: what `Util.Clamp<double>` answers.
            let control = bits64(&case["util_bits"]);
            assert_eq!(
                number(&case["util"], name).to_bits(),
                control,
                "{name}: the control's decimal is not its pattern"
            );
            if control != bits64(&case["utils_bits"]) {
                differed += 1;
                differing_bits.push(
                    case["value_bits"]
                        .as_str()
                        .unwrap_or_else(|| panic!("{name}: the case carries no value_bits")),
                );
                assert_ne!(
                    pinned.to_bits(),
                    control,
                    "{name}: the port matches the clamp `SendSound` does not call"
                );
            }
            seen += 1;
        }
        assert_eq!(seen, 20, "every recorded case was read");
        assert_eq!(
            u64::try_from(differed).expect("count"),
            section["differ"].as_u64().expect("number"),
            "the recorded count of cases that tell the two clamps apart"
        );
        assert!(
            differed > 0,
            "the two clamps agree everywhere, so the control proves nothing"
        );
        // The two patterns are the fixture's own for the `-0` and `NaN`
        // inputs — `fixtures/sound/geometry.json` `volume_clamp`, generated at
        // the pin and re-derived by `cargo xtask sound verify` — and they are
        // the two cases F1, the crate's entry and the oracle's comment name.
        differing_bits.sort_unstable();
        assert_eq!(
            differing_bits,
            vec!["8000000000000000", "fff8000000000000"],
            "the cases that tell the two clamps apart are not the two the prose names"
        );
    }

    /// The NaN case on its own, because it is the one a reader of
    /// `Utils.Clamp(volume, 0, 1)` is most likely to get wrong in either
    /// direction: the package answers `max` and the framework's `Util` answers
    /// `min`, and Rust's own `f64::clamp` answers a third thing again.
    #[test]
    fn a_nan_volume_clamps_to_the_limit_and_a_negative_zero_to_positive_zero() {
        assert_eq!(clamp_volume(f64::NAN), 1.0);
        assert_eq!(clamp_volume(f64::INFINITY), 1.0);
        assert_eq!(clamp_volume(f64::NEG_INFINITY), 0.0);
        // `-0.0 <= 0.0` holds, so the pin answers `min`, which is positive
        // zero. `f64::clamp` would hand the negative zero back.
        assert_eq!(clamp_volume(-0.0), 0.0);
        assert!(!clamp_volume(-0.0).is_sign_negative());
        assert_eq!(clamp_volume(-2.0), 0.0);
        assert_eq!(clamp_volume(2.0), 1.0);
        assert_eq!(clamp_volume(0.5), 0.5);
        // Rust's own clamp answers NaN for the NaN, which is neither of the
        // pin's two answers; the difference is why this is not `f64::clamp`.
        assert!(f64::NAN.clamp(0.0, 1.0).is_nan());
    }

    /// `SceneObjectPart.AdjustSoundGain` 2211–2214, the gain change's own
    /// clamp: the two `if`s, which leave a NaN standing where `SendSound`'s
    /// clamp answers 1.
    #[test]
    fn the_gain_clamp_is_the_pins_two_tests_and_keeps_a_nan() {
        assert_eq!(adjust_gain_clamp(0.5), 0.5);
        assert_eq!(adjust_gain_clamp(2.0), 1.0);
        assert_eq!(adjust_gain_clamp(-2.0), 0.0);
        assert_eq!(adjust_gain_clamp(f64::INFINITY), 1.0);
        assert_eq!(adjust_gain_clamp(f64::NEG_INFINITY), 0.0);
        // The divergence: a NaN fails both of the pin's tests and stands.
        assert!(adjust_gain_clamp(f64::NAN).is_nan());
        assert_ne!(
            adjust_gain_clamp(f64::NAN).to_bits(),
            clamp_volume(f64::NAN).to_bits()
        );
        // A negative zero stands too: neither test holds for it. The two
        // answers are compared as patterns, because `-0.0 == 0.0` and a value
        // comparison cannot see the difference between the two clamps.
        assert!(adjust_gain_clamp(-0.0).is_sign_negative());
        assert_eq!(adjust_gain_clamp(-0.0).to_bits(), SIGN_BIT);
        assert_eq!(clamp_volume(-0.0), 0.0);
        assert_ne!(
            adjust_gain_clamp(-0.0).to_bits(),
            clamp_volume(-0.0).to_bits()
        );
    }

    /// `LoopSound` 341–342: a zero `SoundRadius` becomes `MaxDistance` and is
    /// written back; anything else stands, and a radius that is not a number is
    /// not zero. Unlike [`trigger_radius`] nothing narrows — the field is a
    /// `double` and the limit a `float`, so C# widens it.
    #[test]
    fn a_zero_loop_radius_becomes_the_widened_max_distance() {
        assert_eq!(loop_sound_radius(0.0, 100.0), Some(100.0));
        // C# `== 0` is true for -0.0, so the pin writes the limit back.
        assert_eq!(loop_sound_radius(-0.0, 100.0), Some(100.0));
        // A radius that is not a number is not zero, so it stands.
        assert_eq!(loop_sound_radius(f64::NAN, 100.0), None);
        assert_eq!(loop_sound_radius(12.5, 100.0), None);
        // The widening: 42.5f is exact, and a limit the `double` cannot hold
        // exactly still arrives as the `float`'s value widened, not as a
        // `double` the reader picked.
        assert_eq!(loop_sound_radius(0.0, 42.5), Some(f64::from(42.5f32)));
        assert_eq!(
            loop_sound_radius(0.0, 0.1),
            Some(f64::from(0.1f32)),
            "the float's own value, widened"
        );
        assert_ne!(loop_sound_radius(0.0, 0.1), Some(0.1f64));
    }

    /// The private attachment range [docs/found/Q612.md](../../../docs/found/Q612.md)
    /// F9 records, read back from the fixture the sound oracle writes:
    /// `HUDCenter2` through `HUDBottomRight`, and the point the attachment
    /// full-update test marks a part with (4, `RightShoulder`) outside it. The
    /// oracle throws unless the range is non-empty, and this test is what makes
    /// the recorded range load-bearing: a package that moved the endpoints or
    /// added members under the claim turns it red, as `cargo xtask sound
    /// verify` re-runs the C# and requires the same bytes. Q613's private-
    /// attachment rule ports against this section.
    #[test]
    fn the_private_attachment_range_is_recorded_and_the_sound_point_is_outside() {
        let document = recorded();
        let section = &document["attachment_points"];
        assert_eq!(
            section["underlying_type"].as_str().expect("string"),
            "Byte",
            "the enum the pin's AttachmentPoint getter reads"
        );
        let points = section["points"]
            .as_object()
            .unwrap_or_else(|| panic!("the fixture has no attachment_points points"));
        let from = section["private_from"].as_u64().expect("private_from");
        let to = section["private_to"].as_u64().expect("private_to");
        assert!(from <= to, "the recorded private range is empty");
        assert_eq!(
            (from, to),
            (31, 38),
            "F9 records HUDCenter2..HUDBottomRight as 31..38"
        );
        let shoulder = points["RightShoulder"]
            .as_u64()
            .unwrap_or_else(|| panic!("the enum carries no RightShoulder"));
        assert_eq!(shoulder, 4, "the F9 frame test marks with point 4");
        assert!(
            shoulder < from || shoulder > to,
            "the F9 frame test's point is private, so the pin's fan-out half would not apply"
        );
        assert_eq!(
            points.len(),
            58,
            "the enum is recorded whole: every name at the pin's package"
        );
    }

    /// The overload list and binding [docs/found/Q612.md](../../../docs/found/Q612.md)
    /// F1's resolution claim rests on, read back from the same fixture: the
    /// assembly that carries `Utils`, its three `Clamp` overloads, the pin's
    /// own `volume` parameter type reflected off the built `SoundModule` at
    /// both `SendSound` overloads, and the runtime type 380's own argument
    /// spellings bind to. The oracle throws unless the list is three long,
    /// both volume parameters are `Double` and the probe binds `Double`; this
    /// test ties the recorded assembly, argument type and binding to the
    /// claim, so a regeneration from a changed package cannot pass unnoticed
    /// under a document that never reads them.
    #[test]
    fn the_utils_clamp_overload_list_is_the_pins_package_and_the_double_binds() {
        let document = recorded();
        let section = &document["utils_clamp_overloads"];
        let assembly = section["assembly"].as_str().expect("string");
        assert!(
            assembly.starts_with("OpenMetaverse.Types, Version=1.2.0.0"),
            "F1 records the assembly the pin's build resolves: {assembly}"
        );
        let overloads = section["overloads"]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture has no utils_clamp_overloads overloads"));
        assert_eq!(overloads.len(), 3, "F1 recorded three Clamp overloads");
        let mut signatures: Vec<String> = overloads
            .iter()
            .map(|entry| {
                let parameters = entry["parameters"]
                    .as_array()
                    .expect("parameters")
                    .iter()
                    .map(|name| name.as_str().expect("type name").to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                let returns = entry["returns"].as_str().expect("return");
                format!("{parameters}->{returns}")
            })
            .collect();
        signatures.sort();
        assert_eq!(
            signatures,
            [
                "Double,Double,Double->Double",
                "Int32,Int32,Int32->Int32",
                "Single,Single,Single->Single",
            ],
            "the three overloads F1 recorded"
        );
        assert_eq!(
            section["probe_returns"].as_str().expect("string"),
            "Double",
            "380's spellings bind the Double overload"
        );
        assert_eq!(
            number(
                section.get("probe_value").expect("probe_value"),
                "probe_value"
            ),
            0.5,
            "the probe's answer is the input, inside the limits"
        );
        // 380's and 407's own argument, reflected off the pin's built module:
        // both `SendSound` overloads clamp a `double volume`, so the probe's
        // spellings are the pin's and not this oracle's choice.
        let volumes = section["send_sound_volume_parameters"]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture has no send_sound_volume_parameters"));
        assert_eq!(
            volumes.len(),
            2,
            "380 and 407 are the two call sites F1 names"
        );
        for entry in volumes {
            assert_eq!(
                entry.as_str().expect("string"),
                "Double",
                "the pin's SendSound volume is a double at both call sites"
            );
        }
    }

    // ---------------------------------------------------------------------
    // Q613 — P5.73a, attached sound, preload, stop and queue
    // ---------------------------------------------------------------------

    /// `PreloadSound` 280–287 against the document the oracle writes from the
    /// pin: the narrowing, the zero write-back and its widening, and the
    /// limit in the pin's own spelling `radius * (4.0f * radius)`. The two
    /// control spellings the section records — `4.0f * (radius * radius)` and
    /// the whole line in `double` — are replayed too, and where a recorded
    /// case tells them from the pin's the port must answer with the pin's, so
    /// a port that squared first or widened the arithmetic lands red on that
    /// case rather than passing on a document that happened to agree.
    #[test]
    fn the_preload_radius_is_the_pins_spelling_and_writeback() {
        let document = recorded();
        let section = &document["preload_radius"];
        let cases = section["cases"]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture has no preload_radius cases"));
        assert!(!cases.is_empty(), "the recorded cases are empty");
        let mut seen = 0;
        let mut written_count = 0;
        for case in cases {
            let name = case["name"].as_str().unwrap_or("?");
            let part_radius = number(case.get("part_radius").expect("part_radius"), name);
            // The input's decimal and its pattern must agree, the same
            // discipline `volume_clamp` carries: a regeneration in which the
            // two moved apart turns this red instead of replaying a case that
            // names two different numbers. The pin's `float.NaN` carries its
            // sign into every pattern it records (`fff8...` for the input,
            // `ffc00000` for the narrowed radius and the limit), and Rust's
            // parser answers the positive quiet NaN for the same word — the
            // sign is not observable in the radius arithmetic, where `NaN == 0`
            // and `NaN < x` are false against either, which is all 280–290
            // does with a radius — so a NaN side is asserted by kind and not
            // by bits, the discipline the distance replay carries.
            if part_radius.is_nan() {
                assert!(
                    f64::from_bits(bits64(&case["part_radius_bits64"])).is_nan(),
                    "{name}: the recorded input is not a NaN"
                );
            } else {
                assert_eq!(
                    part_radius.to_bits(),
                    bits64(&case["part_radius_bits64"]),
                    "{name}: the input's decimal and its pattern disagree"
                );
            }
            // The property is a `float` (60), so the reader narrows the
            // recorded decimal the way C# does at the call — `as f32`, the
            // round-to-nearest the fixture's `max_distance_bits` records.
            let max_distance = number(case.get("max_distance").expect("max_distance"), name) as f32;
            assert_eq!(
                max_distance.to_bits(),
                bits(&case["max_distance_bits"]),
                "{name}: the limit's decimal and its bits disagree"
            );

            let (limit, written) = preload_radius(part_radius, max_distance);
            if limit.is_nan() {
                assert!(
                    f32::from_bits(bits(&case["limit_bits"])).is_nan(),
                    "{name}: the recorded limit is not a NaN"
                );
            } else {
                assert_eq!(
                    limit.to_bits(),
                    bits(&case["limit_bits"]),
                    "{name}: radius {part_radius} at limit {max_distance}"
                );
            }
            assert_eq!(
                written.is_some(),
                case["written"].as_bool().expect("boolean"),
                "{name}: the zero path fired differently"
            );
            match written {
                Some(writeback) => {
                    written_count += 1;
                    assert_eq!(
                        writeback.to_bits(),
                        bits64(&case["writeback_bits64"]),
                        "{name}: the write-back is not the pin's widened float"
                    );
                    // The widening is the point: a limit whose `float` the
                    // `double` cannot hold exactly still arrives as the
                    // `float`'s own value, and 0.1 is that limit's shape.
                    if max_distance == 0.1 {
                        assert_ne!(
                            writeback, 0.1f64,
                            "{name}: the decimal 0.1 is not the float's value widened"
                        );
                    }
                }
                None => assert_eq!(
                    case["writeback_bits64"].as_str().expect("empty string"),
                    "",
                    "{name}: a part that kept its radius recorded a write-back"
                ),
            }

            // The narrowed radius both controls run from, read back from the
            // document rather than recomputed here. The NaN case's controls
            // are kind-asserted for the same reason as the input above: the
            // recording carries the pin's negative NaN into all three
            // patterns and the port answers the positive one.
            let narrowed = f32::from_bits(bits(&case["narrowed_bits"]));
            if narrowed.is_nan() {
                assert!(
                    f32::from_bits(bits(&case["four_squared_bits"])).is_nan(),
                    "{name}: the recorded square-first control is not a NaN"
                );
                assert!(
                    f64::from_bits(bits64(&case["double_limit_bits64"])).is_nan(),
                    "{name}: the recorded double control is not a NaN"
                );
            } else {
                assert_eq!(
                    (4.0f32 * (narrowed * narrowed)).to_bits(),
                    bits(&case["four_squared_bits"]),
                    "{name}: the recorded square-first control moved"
                );
                let wide = f64::from(narrowed);
                assert_eq!(
                    (wide * (4.0 * wide)).to_bits(),
                    bits64(&case["double_limit_bits64"]),
                    "{name}: the recorded double control moved"
                );
            }
            seen += 1;
        }
        assert_eq!(seen, 11, "every recorded case was read");
        assert_eq!(
            written_count, 4,
            "the zero path fired on the four cases the pin writes back"
        );
    }

    /// `PreloadSound` 290's strict `<` against the recorded boundaries: a
    /// squared distance exactly at the limit is **not** served, one float step
    /// inside is, and a NaN limit serves nobody — C#'s `<` is false against
    /// the NaN. The port's [`distance_squared`] must reproduce the pinned
    /// `Vector3.DistanceSquared` on every pair first, so a port that moved the
    /// geometry lands red here rather than on a boundary it cannot name.
    #[test]
    fn the_preload_test_is_strict_and_false_against_a_nan_limit() {
        let document = recorded();
        let section = &document["preload_radius"];
        let boundaries = section["boundaries"]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture has no preload boundaries"));
        assert!(!boundaries.is_empty(), "the recorded boundaries are empty");
        let mut seen = 0;
        let mut exact_refused = 0;
        for case in boundaries {
            let name = case["name"].as_str().unwrap_or("?");
            let a = vector(&case["a"]);
            let b = vector(&case["b"]);
            let limit = f32::from_bits(bits(&case["limit_bits"]));
            let squared = distance_squared(a, b);
            assert_eq!(
                squared.to_bits(),
                bits(&case["squared_bits"]),
                "{name}: the pinned DistanceSquared moved"
            );
            let served = preload_reaches(squared, limit);
            assert_eq!(
                served,
                case["served"].as_bool().expect("boolean"),
                "{name}: the 290 test"
            );
            // The strictness the section exists for: the exact-limit case is
            // the one a `<=` port serves and the pin refuses.
            if squared.to_bits() == limit.to_bits() {
                assert!(
                    !served,
                    "{name}: a squared distance at the limit was served"
                );
                exact_refused += 1;
            }
            if limit.is_nan() {
                assert!(!served, "{name}: a NaN limit served a presence");
            }
            seen += 1;
        }
        assert_eq!(seen, 5, "every recorded boundary was read");
        assert!(
            exact_refused >= 1,
            "no recorded case sits exactly at the limit, so the strictness is unproved"
        );
    }

    /// TB223 — the throw `PlayAttachedSound` 136 makes, recorded from the pin's
    /// own expression by the oracle: `grp == null | grp.IsDeleted` evaluates
    /// both sides of the non-short-circuit `|`, so a null group still reads
    /// `IsDeleted` off the null reference and throws
    /// `System.NullReferenceException`; the short-circuit `||` control never
    /// evaluates the right side and answers `true`. The decision of 10 December
    /// 2026 (section 5, item 12) routes the pin's throw here and has Ferroan
    /// skip the send when the group is null — and a part with no group cannot
    /// be resolved in this model at all, so the skip rides the lookup's own
    /// refusal (docs/found/Q613.md).
    #[test]
    fn the_null_group_throw_is_the_pins_and_the_short_circuit_is_the_control() {
        let document = recorded();
        let section = &document["null_group_throw"];
        let bit_or = &section["bit_or"];
        assert!(
            bit_or["threw"].as_bool().expect("boolean"),
            "the pin's non-short-circuit or did not throw"
        );
        assert_eq!(
            bit_or["exception"].as_str().expect("string"),
            "System.NullReferenceException",
            "the pin threw something else"
        );
        let short_circuit = &section["bit_or_or"];
        assert!(
            !short_circuit["threw"].as_bool().expect("boolean"),
            "the short-circuit control threw"
        );
        assert!(
            short_circuit["value"].as_bool().expect("boolean"),
            "the short-circuit control did not answer true"
        );
    }
}
