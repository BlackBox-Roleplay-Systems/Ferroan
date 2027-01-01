// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Types/LSLList.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/InWorldz.Phlox/Util/LslConvert.cs.
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.Framework/Scenes/KeyframeMotion.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/InWorldz.Phlox/Types/LSLList.cs
//   Source/InWorldz.Phlox/Util/LslConvert.cs
//   Source/OpenSim.Region.Framework/Scenes/KeyframeMotion.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The frame and option lists of `llSetKeyframedMotion` (Q470, P4.G8.7), read
//! the way the pin's Phlox body reads them: `LSLSystemAPI.cs` 2680-2782 at
//! Pin10 `7dbaf74dd6`, over the list element getters of
//! `InWorldz.Phlox/Types/LSLList.cs` 345-435.
//!
//! The body's rules, in its own order:
//!
//! - both lists empty stops the motion on the part and clears it (2692-2699);
//! - otherwise `dataType` starts at `KFM_ROTATION | KFM_TRANSLATION` (3) and
//!   `mode` at `KFM_FORWARD` (0) (2702-2703), and the option list is read in
//!   pairs, the value of an index past the end being 0 (`LSLList.cs`
//!   414-435). The first pair whose option is `KFM_COMMAND` (0) acts on the
//!   motion already on the part and returns without reading the frame list
//!   (2709-2721); `KFM_MODE` (1) sets the mode and `KFM_DATA` (2) the data
//!   kind, and every other option is skipped (2722-2723);
//! - the stride is three when both data kinds are set and two otherwise
//!   (2726-2728), the frame count is the list length over the stride (2731),
//!   and each frame takes its position, then its rotation, then its time at
//!   the stride's own offsets (2734-2757). A rotation is normalized (2749);
//!   a time is truncated to milliseconds (2754);
//! - the mode is mapped to the engine's `PlayMode` — `KFM_REVERSE` 3 to
//!   Reverse 1, `KFM_LOOP` 1 to Loop 2, `KFM_PING_PONG` 2 to PingPong 3, and
//!   every other value to Forward 0 (2759-2766) — and the data kind to the
//!   engine's `DataFormat` flags, which are the low two bits of what the option
//!   gave (2768-2770). The new motion replaces the running one and is started
//!   (2772-2776).
//!
//! The getters answer a kind's default rather than throwing: an index past the
//! end or an element of another kind gives a zero vector, an identity rotation,
//! a zero float or a zero integer (`LSLList.cs` 347-350, 370-373, 393-396,
//! 416-419), so a bad frame list builds frames of defaults and the body's bare
//! catch (2778-2781) has nothing to catch. That is why a frame list of floats
//! where vectors belong builds frames of default positions and rotations and
//! not a refusal — while each frame's time still comes from the float element
//! the stride lands on, so `[1.0, 2.0, 3.0, 4.0]` at a translation stride
//! records 2000 ms and 4000 ms and not zeros.
//!
//! One divergence is recorded in `docs/found/Q470.md` rather than closed here.
//! Every getter parses a string element: a vector through Halcyon's
//! `Util.Encoding.TryParseLslVector`, a rotation through `TryParseLslRotation`,
//! a time through `CastToFloat` and an option through `CastToInt`
//! (`LSLList.cs` 356-363, 379-386, 406-409, 429-432). Ferroan has no
//! counterpart of those readers on this path, so a text or key element answers
//! the kind's default instead of the value its text holds; no recorded case
//! passes one. Neither reading of a number diverges: the frame time goes
//! through a plain C# cast, which saturates on the runtime the oracle runs on
//! exactly as Rust's does (`LslConvert.cs` 12-27 records both the rule and the
//! change), and the option list's integer goes through `FloatToInteger`, whose
//! NaN and out-of-range answer `integer_item` reproduces.

use crate::{Keyframe, KeyframeMotion};
use ferroan_scripting::ListValue;

/// `KFM_COMMAND` (0): the option whose value is the command.
const KFM_COMMAND: i32 = 0;
/// `KFM_MODE` (1): the option whose value is the play mode.
const KFM_MODE: i32 = 1;
/// `KFM_DATA` (2): the option whose value is the data kind.
const KFM_DATA: i32 = 2;
/// `KFM_ROTATION | KFM_TRANSLATION`, the default data kind (2701).
const DEFAULT_DATA: i32 = KFM_ROTATION | KFM_TRANSLATION;
/// `KFM_FORWARD` (0), the default mode (2702).
const DEFAULT_MODE: i32 = 0;
/// `KFM_ROTATION` (1).
const KFM_ROTATION: i32 = 1;
/// `KFM_TRANSLATION` (2).
const KFM_TRANSLATION: i32 = 2;
/// `KFM_CMD_PLAY` (0), `KFM_CMD_STOP` (1) and `KFM_CMD_PAUSE` (2).
pub(crate) const KFM_CMD_PLAY: i32 = 0;
pub(crate) const KFM_CMD_STOP: i32 = 1;
pub(crate) const KFM_CMD_PAUSE: i32 = 2;

/// `PlayMode.Forward` (0), `Reverse` (1), `Loop` (2), `PingPong` (3)
/// (`KeyframeMotion.cs` 174-180).
pub(crate) const PLAY_FORWARD: i32 = 0;
pub(crate) const PLAY_REVERSE: i32 = 1;
pub(crate) const PLAY_LOOP: i32 = 2;
pub(crate) const PLAY_PING_PONG: i32 = 3;

/// `KeyframeMotion.cs` 183-187: the data format's two flags.
pub(crate) const FORMAT_TRANSLATION: i32 = KFM_TRANSLATION;
pub(crate) const FORMAT_ROTATION: i32 = KFM_ROTATION;

/// What one `llSetKeyframedMotion` call asks the scene to do with the motion
/// on the part.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Call {
    /// Both lists empty: stop the motion and clear it (2692-2699).
    Clear,
    /// The first option pair's option was `KFM_COMMAND`: act on the motion
    /// already on the part with this command and return (2709-2721). A command
    /// the pin's switch has no case for does nothing, and the caller answers as
    /// it answers when the part carries no motion at all.
    Command(i32),
    /// A new motion: the mapped play mode, the data format flags and the frames
    /// the list built.
    Motion {
        mode: i32,
        data: i32,
        keyframes: Vec<Keyframe>,
    },
}

/// Read one call's two lists. `frames` is the frame list and `options` the
/// option list, in the LSL argument order.
pub(crate) fn call(frames: &[ListValue], options: &[ListValue]) -> Call {
    if frames.is_empty() && options.is_empty() {
        return Call::Clear;
    }

    let mut data_type = DEFAULT_DATA;
    let mut mode = DEFAULT_MODE;
    let mut index = 0;
    while index < options.len() {
        let option = integer_item(options, index);
        let value = integer_item(options, index + 1);
        index += 2;
        if option == KFM_COMMAND {
            return Call::Command(value);
        }
        if option == KFM_MODE {
            mode = value;
        } else if option == KFM_DATA {
            data_type = value;
        }
    }

    let has_translation = (data_type & KFM_TRANSLATION) != 0;
    let has_rotation = (data_type & KFM_ROTATION) != 0;
    let stride = if has_translation && has_rotation {
        3
    } else {
        2
    };
    let count = frames.len() / stride;
    let mut keyframes = Vec::with_capacity(count);
    for frame in 0..count {
        let base = frame * stride;
        let mut offset = 0;
        let mut position = None;
        let mut rotation = None;
        if has_translation {
            position = Some(vector_item(frames, base + offset));
            offset += 1;
        }
        if has_rotation {
            rotation = Some(normalize(quaternion_item(frames, base + offset)));
            offset += 1;
        }
        let time = float_item(frames, base + offset);
        keyframes.push(Keyframe {
            position,
            rotation,
            // What the engine's own `new KeyframeMotion.Keyframe()` leaves
            // before a tick walks the list: the start pose is filled by
            // GetNextList (631-728), which a motion no tick has walked has not
            // run.
            start_rotation: [0.0; 4],
            time_ms: milliseconds(time),
            time_total: 0,
            angular_velocity: [0.0; 3],
            start_position: [0.0; 3],
        });
    }

    Call::Motion {
        mode: play_mode(mode),
        data: if has_translation {
            FORMAT_TRANSLATION
        } else {
            0
        } | if has_rotation { FORMAT_ROTATION } else { 0 },
        keyframes,
    }
}

/// The mode the LSL option gives, mapped to the engine's `PlayMode`
/// (2759-2766). Every value the switch has no case for is Forward.
pub(crate) fn play_mode(mode: i32) -> i32 {
    match mode {
        3 /* KFM_REVERSE */ => PLAY_REVERSE,
        1 /* KFM_LOOP */ => PLAY_LOOP,
        2 /* KFM_PING_PONG */ => PLAY_PING_PONG,
        _ => PLAY_FORWARD,
    }
}

/// The motion a new call builds, anchored where the part is: the pin's
/// constructor takes the group's absolute position and rotation
/// (`KeyframeMotion.cs` 438-454), and `Start` runs it when it has frames and
/// leaves it stopped when it has none (527-551).
pub(crate) fn new_motion(
    mode: i32,
    data: i32,
    keyframes: Vec<Keyframe>,
    base_position: [f32; 3],
    base_rotation: [f32; 4],
) -> KeyframeMotion {
    let running = !keyframes.is_empty();
    KeyframeMotion {
        serialized_position: base_position,
        base_position,
        base_rotation,
        current_frame: Keyframe {
            position: None,
            rotation: None,
            start_rotation: [0.0; 4],
            time_ms: 0,
            time_total: 0,
            angular_velocity: [0.0; 3],
            start_position: [0.0; 3],
        },
        frames: Vec::new(),
        keyframes: Some(keyframes),
        mode,
        data,
        running,
        iterations: 0,
        skip_loops: 0,
    }
}

/// `LSLList.GetVector3Item` (`LSLList.cs` 345-366): the element itself when it
/// is a vector, and a zero vector past the end or of another kind.
fn vector_item(list: &[ListValue], index: usize) -> [f32; 3] {
    match list.get(index) {
        Some(ListValue::Vector(vector)) => *vector,
        _ => [0.0; 3],
    }
}

/// `LSLList.GetQuaternionItem` (`LSLList.cs` 368-389): the element itself when
/// it is a rotation, and the identity rotation past the end or of another kind.
fn quaternion_item(list: &[ListValue], index: usize) -> [f32; 4] {
    match list.get(index) {
        Some(ListValue::Rotation(rotation)) => *rotation,
        _ => [0.0, 0.0, 0.0, 1.0],
    }
}

/// `LSLList.GetLSLFloatItem` (`LSLList.cs` 391-412): a float as it is, an
/// integer widened, and a zero float past the end or of another kind.
fn float_item(list: &[ListValue], index: usize) -> f32 {
    match list.get(index) {
        Some(ListValue::Float(value)) => *value,
        Some(ListValue::Int(value)) => *value as f32,
        _ => 0.0,
    }
}

/// `LSLList.GetLSLIntegerItem` (`LSLList.cs` 414-435): an integer as it is, a
/// float through `Util.LslConvert.FloatToInteger` — which its own comment
/// records as giving -2147483648 for NaN and for an out-of-range value — and a
/// zero integer past the end or of another kind.
fn integer_item(list: &[ListValue], index: usize) -> i32 {
    match list.get(index) {
        Some(ListValue::Int(value)) => *value,
        Some(ListValue::Float(value)) => float_to_integer(*value),
        _ => 0,
    }
}

/// `Util.LslConvert.FloatToInteger` (`LslConvert.cs` 22-27): NaN and out of
/// range give -2147483648, and the rest truncate toward zero.
fn float_to_integer(value: f32) -> i32 {
    if value.is_nan() || !(-2147483648.0..2147483648.0).contains(&value) {
        return i32::MIN;
    }
    value as i32
}

/// `kf.TimeMS = (int)(time * 1000)` (2754): the float product, truncated. This
/// is a plain C# cast and not `FloatToInteger`, so its out-of-range answer is
/// the runtime's own: `LslConvert.cs` 17-18 records that from .NET 9 on x64 it
/// saturates — NaN to 0 and +inf to 2147483647 — which is what Rust's cast
/// does, so the two agree on the runtime the oracle runs on. On .NET Framework
/// x64 the same cast is `cvttss2si`, which gives -2147483648 for both; no
/// recorded case reaches either.
fn milliseconds(time: f32) -> i32 {
    (time * 1000.0) as i32
}

/// `rot.Normalize()` (2749), the unit-length scaling OpenMetaverse's quaternion
/// carries: the reciprocal of the square root of the summed squares, applied to
/// all four components, when the sum is strictly positive — a sum that
/// overflowed to infinity scales every component to zero, and an infinite
/// component then answers NaN, both as plain IEEE arithmetic does and as the
/// probe recorded. A zero or NaN sum has no direction to scale, and the pinned
/// library answers the identity for those rather than the input or an infinity:
/// the probe reads `0 0 0 1` off the assembly the pin resolves for both
/// `<0,0,0,0>` and `<0,0,nan,0>`, and `docs/found/Q470.md` carries it. The
/// guard this replaces left a zero-length rotation as it was; the probe
/// falsified that reading.
fn normalize(rotation: [f32; 4]) -> [f32; 4] {
    let sum = rotation[0] * rotation[0]
        + rotation[1] * rotation[1]
        + rotation[2] * rotation[2]
        + rotation[3] * rotation[3];
    // The pin's own guard shape: a sum that is not strictly positive — zero,
    // or a NaN sum that compares false against every bound — takes the
    // identity, and a strictly positive sum scales. A negative sum is
    // unreachable, every term being a square. An infinite sum is strictly
    // positive and scales by one over infinity, which is zero.
    if sum > 0.0 {
        let scale = 1.0 / sum.sqrt();
        [
            rotation[0] * scale,
            rotation[1] * scale,
            rotation[2] * scale,
            rotation[3] * scale,
        ]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vector(x: f32, y: f32, z: f32) -> ListValue {
        ListValue::Vector([x, y, z])
    }

    fn rotation(x: f32, y: f32, z: f32, w: f32) -> ListValue {
        ListValue::Rotation([x, y, z, w])
    }

    #[test]
    fn both_lists_empty_is_the_clear() {
        assert_eq!(call(&[], &[]), Call::Clear);
    }

    #[test]
    fn the_default_options_read_a_stride_of_three() {
        // Both data kinds: position, rotation, time per frame.
        let frames = vec![
            vector(1.0, 0.0, 0.0),
            rotation(0.0, 0.0, 2.0, 0.0),
            ListValue::Float(1.0),
        ];
        let built = call(&frames, &[]);
        let Call::Motion {
            mode,
            data,
            keyframes,
        } = built
        else {
            panic!("the default options build a motion, got {built:?}");
        };
        assert_eq!(mode, PLAY_FORWARD);
        assert_eq!(data, FORMAT_TRANSLATION | FORMAT_ROTATION);
        assert_eq!(keyframes.len(), 1);
        assert_eq!(keyframes[0].position, Some([1.0, 0.0, 0.0]));
        // <0, 0, 2, 0> has length two, so its normalization is exact.
        assert_eq!(keyframes[0].rotation, Some([0.0, 0.0, 1.0, 0.0]));
        assert_eq!(keyframes[0].time_ms, 1000);
    }

    #[test]
    fn one_data_kind_reads_a_stride_of_two() {
        let frames = vec![
            vector(1.0, 0.0, 0.0),
            ListValue::Float(2.5),
            vector(2.0, 0.0, 0.0),
            ListValue::Float(0.5),
        ];
        let built = call(
            &frames,
            &[ListValue::Int(KFM_DATA), ListValue::Int(KFM_TRANSLATION)],
        );
        let Call::Motion {
            mode,
            data,
            keyframes,
        } = built
        else {
            panic!("the translation option builds a motion, got {built:?}");
        };
        assert_eq!(mode, PLAY_FORWARD);
        assert_eq!(data, FORMAT_TRANSLATION);
        assert_eq!(keyframes.len(), 2);
        assert_eq!(keyframes[0].rotation, None);
        assert_eq!(keyframes[0].time_ms, 2500);
        assert_eq!(keyframes[1].time_ms, 500);
    }

    #[test]
    fn no_data_kind_reads_no_position_and_no_rotation() {
        // Six elements at a stride of two gives three frames, every one of them
        // reading a float past a vector element and answering zero.
        let frames = vec![
            vector(1.0, 0.0, 0.0),
            rotation(0.0, 0.0, 1.0, 0.0),
            vector(2.0, 0.0, 0.0),
            rotation(0.0, 0.0, 1.0, 0.0),
            vector(3.0, 0.0, 0.0),
            rotation(0.0, 0.0, 1.0, 0.0),
        ];
        let built = call(&frames, &[ListValue::Int(KFM_DATA), ListValue::Int(0)]);
        let Call::Motion {
            data, keyframes, ..
        } = built
        else {
            panic!("a data kind of none builds a motion, got {built:?}");
        };
        assert_eq!(data, 0);
        assert_eq!(keyframes.len(), 3);
        assert!(
            keyframes
                .iter()
                .all(|kf| kf.position.is_none() && kf.rotation.is_none())
        );
        assert!(keyframes.iter().all(|kf| kf.time_ms == 0));
    }

    #[test]
    fn a_list_shorter_than_its_stride_builds_no_frame() {
        let built = call(
            &[vector(1.0, 0.0, 0.0)],
            &[ListValue::Int(KFM_DATA), ListValue::Int(KFM_TRANSLATION)],
        );
        let Call::Motion { keyframes, .. } = built else {
            panic!("a short list builds a motion, got {built:?}");
        };
        assert!(keyframes.is_empty());
    }

    #[test]
    fn a_frame_list_of_the_wrong_kinds_builds_the_getters_defaults() {
        // Floats where vectors belong: the position is the getter's zero
        // vector, and the time still reads the float at the stride's own
        // offset, so the frames are not zero-timed.
        let frames: Vec<ListValue> = [1.0f32, 2.0, 3.0, 4.0]
            .iter()
            .copied()
            .map(ListValue::Float)
            .collect();
        let built = call(
            &frames,
            &[ListValue::Int(KFM_DATA), ListValue::Int(KFM_TRANSLATION)],
        );
        let Call::Motion { keyframes, .. } = built else {
            panic!("a wrong-kind list builds a motion, got {built:?}");
        };
        assert_eq!(keyframes.len(), 2);
        assert_eq!(keyframes[0].position, Some([0.0; 3]));
        assert_eq!(keyframes[0].time_ms, 2000);
        assert_eq!(keyframes[1].time_ms, 4000);
    }

    /// The engine's own numbers, asserted against the literals the pin prints
    /// (`KeyframeMotion.cs` 174-187) and not against each other. Every other
    /// test in this module compares the port against the constants above, so a
    /// swapped `PLAY_LOOP` and `PLAY_REVERSE`, or a wrong `FORMAT_*`, would
    /// leave all of them green; this one is the only place the numbers are
    /// pinned to the pin.
    #[test]
    fn the_engine_numbers_are_the_pins_own() {
        assert_eq!(PLAY_FORWARD, 0);
        assert_eq!(PLAY_REVERSE, 1);
        assert_eq!(PLAY_LOOP, 2);
        assert_eq!(PLAY_PING_PONG, 3);
        assert_eq!(FORMAT_ROTATION, 1);
        assert_eq!(FORMAT_TRANSLATION, 2);
        assert_eq!(KFM_CMD_PLAY, 0);
        assert_eq!(KFM_CMD_STOP, 1);
        assert_eq!(KFM_CMD_PAUSE, 2);
        assert_eq!(DEFAULT_DATA, 3);
        assert_eq!(DEFAULT_MODE, 0);
    }

    #[test]
    fn every_mode_maps_the_way_the_pin_maps_it() {
        assert_eq!(play_mode(0), PLAY_FORWARD);
        assert_eq!(play_mode(1), PLAY_LOOP);
        assert_eq!(play_mode(2), PLAY_PING_PONG);
        assert_eq!(play_mode(3), PLAY_REVERSE);
        // Every value the switch has no case for is Forward.
        assert_eq!(play_mode(9), PLAY_FORWARD);
        assert_eq!(play_mode(-1), PLAY_FORWARD);
        assert_eq!(play_mode(i32::MIN), PLAY_FORWARD);
    }

    #[test]
    fn the_first_command_pair_returns_before_the_frame_list_is_read() {
        // A command with frames present still acts on the part's motion and
        // leaves the frame list unread (2709-2721).
        let frames = vec![vector(1.0, 0.0, 0.0), ListValue::Float(1.0)];
        assert_eq!(
            call(
                &frames,
                &[ListValue::Int(KFM_COMMAND), ListValue::Int(KFM_CMD_PAUSE)]
            ),
            Call::Command(KFM_CMD_PAUSE)
        );
        // An unknown command is reported as one; the caller's switch has no case
        // for it and does nothing, as the pin's does.
        assert_eq!(
            call(&frames, &[ListValue::Int(KFM_COMMAND), ListValue::Int(7)]),
            Call::Command(7)
        );
    }

    #[test]
    fn an_option_past_the_end_reads_zero() {
        // A lone KFM_MODE: its value is the integer past the end, 0, so the mode
        // stays Forward and the data kind stays the default.
        let frames = vec![
            vector(1.0, 0.0, 0.0),
            rotation(0.0, 0.0, 1.0, 0.0),
            ListValue::Float(1.0),
        ];
        let built = call(&frames, &[ListValue::Int(KFM_MODE)]);
        let Call::Motion {
            mode,
            data,
            keyframes,
        } = built
        else {
            panic!("a truncated option pair builds a motion, got {built:?}");
        };
        assert_eq!(mode, PLAY_FORWARD);
        assert_eq!(data, FORMAT_TRANSLATION | FORMAT_ROTATION);
        assert_eq!(keyframes.len(), 1);
    }

    #[test]
    fn an_option_after_the_command_is_not_read() {
        // The command pair returns from the loop, so a KFM_DATA behind it never
        // reaches the data kind.
        let frames = vec![vector(1.0, 0.0, 0.0), ListValue::Float(1.0)];
        let built = call(
            &frames,
            &[ListValue::Int(KFM_COMMAND), ListValue::Int(KFM_CMD_PLAY)],
        );
        assert_eq!(built, Call::Command(KFM_CMD_PLAY));
    }

    #[test]
    fn an_unknown_option_is_skipped_and_the_pair_after_it_is_read() {
        // Option 9 is neither mode nor data nor command, so both its value and
        // the next pair are read: the loop steps by two either way.
        let frames = vec![vector(1.0, 0.0, 0.0), ListValue::Float(1.0)];
        let built = call(
            &frames,
            &[
                ListValue::Int(9),
                ListValue::Int(KFM_CMD_STOP),
                ListValue::Int(KFM_DATA),
                ListValue::Int(KFM_TRANSLATION),
            ],
        );
        let Call::Motion {
            data, keyframes, ..
        } = built
        else {
            panic!("the skipped option leaves a motion, got {built:?}");
        };
        assert_eq!(data, FORMAT_TRANSLATION);
        assert_eq!(keyframes.len(), 1);
    }

    #[test]
    fn a_float_option_widens_and_an_out_of_range_one_gives_the_pins_minimum() {
        // KFM_DATA given as a float: the getter widens it, so the data kind is
        // translation. NaN and the value past the range give the integer the
        // pin's own comment records.
        let frames = vec![vector(1.0, 0.0, 0.0), ListValue::Float(1.0)];
        let built = call(&frames, &[ListValue::Int(KFM_DATA), ListValue::Float(2.0)]);
        let Call::Motion { data, .. } = built else {
            panic!("a float data option builds a motion, got {built:?}");
        };
        assert_eq!(data, FORMAT_TRANSLATION);
        assert_eq!(float_to_integer(f32::NAN), i32::MIN);
        assert_eq!(float_to_integer(1.0e30), i32::MIN);
        assert_eq!(float_to_integer(-1.0e30), i32::MIN);
        assert_eq!(float_to_integer(-2.5), -2);
        // 2147483647 is not an f32: the grid below 2^31 has a spacing of 128, so
        // the literal is 2^31 and the pin's own `f >= 2147483648.0` sends it to
        // -2147483648 too. The largest f32 under the bound is the one that
        // survives.
        assert_eq!(float_to_integer(2147483647.0), i32::MIN);
        assert_eq!(2147483647.0f32.to_bits(), 2147483648.0f32.to_bits());
        assert_eq!(float_to_integer(2147483520.0), 2147483520);
    }

    #[test]
    fn a_zero_length_rotation_answers_the_identity() {
        // The pinned library's own answers, read off the assembly the pin
        // resolves (UtopiaSkye.OpenMetaverse.Types 1.2.9, net10.0) by the
        // probe recorded in docs/found/Q470.md: a zero sum and a NaN sum both
        // answer the identity, and the two controls are the recorded
        // rotations, whose scalings are exact in binary floating point. The
        // recording's `zero_rotation` and `nan_rotation` cases tie the first
        // two answers to the engine's own.
        assert_eq!(normalize([0.0; 4]), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(normalize([0.0, 0.0, f32::NAN, 0.0]), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(normalize([0.0, 0.0, 2.0, 0.0]), [0.0, 0.0, 1.0, 0.0]);
        assert_eq!(normalize([0.0, 0.0, 1.0, 0.0]), [0.0, 0.0, 1.0, 0.0]);
    }

    #[test]
    fn an_overflowed_sum_scales_to_zero() {
        // The probe's overflow rows: a sum past the float range is infinity,
        // one over infinity is zero, and the components scale to zero rather
        // than answering the identity, which only a zero or NaN sum takes.
        // The recording's `overflow_rotation` case ties the zero to the
        // engine's own for the same input.
        assert_eq!(normalize([1e30, 0.0, 0.0, 0.0]), [0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_new_motion_runs_only_when_it_has_frames() {
        let moving = new_motion(
            PLAY_LOOP,
            FORMAT_TRANSLATION,
            vec![Keyframe {
                position: Some([1.0, 0.0, 0.0]),
                rotation: None,
                start_rotation: [0.0; 4],
                time_ms: 1000,
                time_total: 0,
                angular_velocity: [0.0; 3],
                start_position: [0.0; 3],
            }],
            [12.5, 40.0, 23.0],
            [0.0, 0.0, 0.0, 1.0],
        );
        assert!(moving.running);
        assert_eq!(moving.mode, PLAY_LOOP);
        assert_eq!(moving.data, FORMAT_TRANSLATION);
        assert_eq!(moving.base_position, [12.5, 40.0, 23.0]);
        assert!(moving.frames.is_empty());
        assert_eq!(moving.iterations, 0);

        let still = new_motion(
            PLAY_FORWARD,
            FORMAT_ROTATION,
            Vec::new(),
            [0.0; 3],
            [0.0, 0.0, 0.0, 1.0],
        );
        assert!(!still.running);
    }
}
