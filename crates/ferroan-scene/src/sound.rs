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
//     (TriggerSound 163-209, TriggerSoundLimited 427-454)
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
        // type name; recorded so P5.73a ports the gate against the same text.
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
        // are recorded; the gate itself is P5.73a.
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
}
