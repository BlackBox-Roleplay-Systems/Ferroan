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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework/PrimitiveBaseShape.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The extra-parameter values the stored blob does not carry exactly.
//!
//! Tranquillity keeps every flexi and light property as a real field on
//! `PrimitiveBaseShape` and renders the extra-parameters byte blob only when it
//! needs bytes (`ExtraParamsToBytes`, 918, whose flexi and light branches are
//! 990-1020). Two things follow from that, and this struct holds both.
//!
//! Eight of the fields are held in the blob as single bytes, so a value decoded
//! out of a blob has been through a quantiser: `tension`, `drag` and `wind` on a
//! `byte / 10.0` grid (997-998 and 1000), `gravity` on the same grid shifted up
//! by ten (999), and the light colour's three channels and the intensity on a
//! `byte * (1 / 255)` grid (1012-1015). The softness is worse than quantised:
//! `ExtraParamsToBytes` packs only its two lowest bits into the high bits of the
//! tension and drag bytes (997-998) and the decoder reads those two bits back
//! (1266), so a softness above three does not survive a round trip through the
//! blob.
//!
//! The other six — the three force floats (1001-1003) and the light's radius,
//! cutoff and falloff (1017-1019) — are exact in the blob. They are stored
//! anyway, because the pin's fields outlive the entry: `ReadInUpdateExtraParam`
//! switches on the kind and, when the entry is going away (`!inUse`), flips only
//! the bool and returns (1098-1102 for flexi, 1107-1111 for light), leaving
//! every field as it was. Both getters read the fields rather than the entry, so
//! a light turned off still reads back the radius and falloff it was last given.
//! A blob that no longer carries the kind must not zero them here.
//!
//! `_lightColorA` (128) is the one flexi or light field not stored: the blob
//! does not carry it, the pin's own reader resets it to `1f` on every light read
//! (1299 and 1311), and no rule this row ports touches it.
//!
//! Ferroan stores only the blob and decodes it on demand, so a script that sets
//! `PRIM_FLEXIBLE`'s tension and reads it back would get the quantised value
//! where the pin gives the one it was handed. These fifteen values sit beside the
//! blob on [`ObjectShape`](crate::objects::ObjectShape) and hold them at the
//! precision the pin holds them.
//!
//! The fifteen move only with the kind that carries them. The pin's
//! `ReadInUpdateExtraParam` (1084-1158) writes only the switched kind's
//! properties, so an edit to a sculpt, a projection, the mesh flags, a probe or
//! the materials leaves the flexi and light fields untouched. Ferroan refreshes
//! these from the blob on the same two kinds only: `0x10` for flexi and `0x20`
//! for light, and only when the new blob still carries that kind. A script write
//! sets the values it computed and re-encodes the blob from the decoded entry,
//! so the other entries pass through unchanged.
//!
//! Checked against Tranquillity
//! `Source/OpenSim.Framework/PrimitiveBaseShape.cs` 114-122 (the eight flexi
//! fields) and 124-132 (the eight light fields), all `[XmlIgnore]`, with
//! `_lightIntensity = 1.0f` at 132 and its alpha companion at 128 the only
//! non-zero initialisers among them; 670-674 (`FlexiSoftness`, an `int` passed
//! through with no clamp), 676-698 (`FlexiTension`, `FlexiDrag`, `FlexiGravity`,
//! `FlexiWind`), 700-716 (`FlexiForceX`, `Y`, `Z`), 718-758 (`LightColorR`,
//! `LightColorG`, `LightColorB`, each setter clamping to `[0, 1]`), 774-790
//! (`LightRadius`, `LightCutoff`, `LightFalloff`, plain fields with no clamp) and
//! 792-796 (`LightIntensity`); 918 (`ExtraParamsToBytes`), 1084-1158
//! (`ReadInUpdateExtraParam`), 1260-1320 (`ReadFlexiData` and `ReadLightData`,
//! whose short-payload branches at 1276-1288 and 1308-1319 do zero every field
//! — the load path, not the `!inUse` path), at OpenSim-NGC/OpenSim-Tranquillity
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. No C# source text is copied.

/// The extra-parameter values a blob round trip does not carry exactly.
///
/// Held beside [`ObjectShape::extra_params`](crate::objects::ObjectShape) at
/// full precision, where the pin holds them as fields on `PrimitiveBaseShape`.
/// The sculpt, projection, mesh flags, probe and materials entries are exact in
/// the blob and are not repeated here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeFloats {
    /// `FlexiSoftness`, an `int` the blob keeps only two bits of. Not a float,
    /// but it does not survive a round trip either, so it is stored with the
    /// eight.
    pub softness: i32,
    /// `FlexiTension`, the blob's `byte / 10.0`.
    pub tension: f32,
    /// `FlexiDrag`, the blob's `byte / 10.0`.
    pub drag: f32,
    /// `FlexiGravity`, the blob's `byte / 10.0` less ten.
    pub gravity: f32,
    /// `FlexiWind`, the blob's `byte / 10.0`.
    pub wind: f32,
    /// `FlexiForceX`, `FlexiForceY` and `FlexiForceZ`. Exact in the blob, and
    /// stored anyway because the entry's bool outlives it.
    pub force: [f32; 3],
    /// `LightColorR`, `LightColorG` and `LightColorB`, each the blob's
    /// `byte * (1 / 255)`.
    pub light: [f32; 3],
    /// `LightIntensity`, the blob's `byte * (1 / 255)`. The default is `1.0`
    /// because the pin's own field initialiser is
    /// (`PrimitiveBaseShape.cs` 132); every other field there starts at zero.
    pub intensity: f32,
    /// `LightRadius`. Exact in the blob, and stored for the same reason as the
    /// force: `PRIM_POINT_LIGHT` sets it whether or not the light is enabled, and
    /// the getter reads the field, so a light turned off still reads its radius
    /// back.
    pub radius: f32,
    /// `LightCutoff`. No rule this row ports writes it, so a light write leaves
    /// the stored one standing and the next entry re-encode carries it, as the
    /// pin's field does.
    pub cutoff: f32,
    /// `LightFalloff`, stored with `radius` for the same reason.
    pub falloff: f32,
}

impl Default for ShapeFloats {
    fn default() -> Self {
        // Every field the pin declares starts at zero except `_lightIntensity`
        // (132), whose companion `_lightColorA` (128) this struct does not hold.
        Self {
            softness: 0,
            tension: 0.0,
            drag: 0.0,
            gravity: 0.0,
            wind: 0.0,
            force: [0.0; 3],
            light: [0.0; 3],
            intensity: 1.0,
            radius: 0.0,
            cutoff: 0.0,
            falloff: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ShapeFloats;
    use crate::objects::default_box;
    use crate::xml::{apply_extra_param, decode_shape_floats};

    /// The sixteen bytes a flexi entry carries, built here rather than through
    /// `crate::xml`'s own encoder so these tests witness the wire's quantiser
    /// and not Ferroan's codec. The two softness bits share the first two bytes
    /// with the tension and drag bytes.
    fn flexi_payload(
        softness: i32,
        tension: f32,
        drag: f32,
        gravity: f32,
        wind: f32,
        force: [f32; 3],
    ) -> [u8; 16] {
        let mut data = [0u8; 16];
        data[0] = (((softness & 2) as u8) << 6) | ((tension * 10.01) as u8 & 0x7f);
        data[1] = (((softness & 1) as u8) << 7) | ((drag * 10.01) as u8 & 0x7f);
        data[2] = ((gravity + 10.0) * 10.01) as u8;
        data[3] = (wind * 10.01) as u8;
        data[4..8].copy_from_slice(&force[0].to_le_bytes());
        data[8..12].copy_from_slice(&force[1].to_le_bytes());
        data[12..16].copy_from_slice(&force[2].to_le_bytes());
        data
    }

    /// The sixteen bytes a light entry carries. Its radius, cutoff and falloff
    /// are three little-endian floats and are exact in the blob; they are stored
    /// beside it anyway, because the pin's fields outlive the entry.
    fn light_payload(
        light: [f32; 3],
        radius: f32,
        cutoff: f32,
        falloff: f32,
        intensity: f32,
    ) -> [u8; 16] {
        let mut data = [0u8; 16];
        data[0] = (light[0] * 255.0) as u8;
        data[1] = (light[1] * 255.0) as u8;
        data[2] = (light[2] * 255.0) as u8;
        data[3] = (intensity * 255.0) as u8;
        data[4..8].copy_from_slice(&radius.to_le_bytes());
        data[8..12].copy_from_slice(&cutoff.to_le_bytes());
        data[12..16].copy_from_slice(&falloff.to_le_bytes());
        data
    }

    /// The blob's entries as `(kind, payload)` pairs, walked the way the wire
    /// lays them out: a count byte, then per entry a kind, two zero bytes, a
    /// little-endian `u32` length and that many payload bytes.
    fn entries(blob: &[u8]) -> Vec<(u8, Vec<u8>)> {
        let mut out = Vec::new();
        let Some(&count) = blob.first() else {
            return out;
        };
        let mut index = 1usize;
        for _ in 0..count {
            let Some(&kind) = blob.get(index) else {
                break;
            };
            let Ok(len_bytes) = <[u8; 4]>::try_from(blob.get(index + 2..index + 6).unwrap_or(&[]))
            else {
                break;
            };
            let Some(end) = index
                .checked_add(6)
                .and_then(|start| start.checked_add(u32::from_le_bytes(len_bytes) as usize))
            else {
                break;
            };
            let Some(payload) = blob.get(index + 6..end) else {
                break;
            };
            out.push((kind, payload.to_vec()));
            index = end;
        }
        out
    }

    /// The fifteen values above, the eight quantised ones every one of them off
    /// its grid. The six the blob carries exactly are written as little-endian
    /// floats, which is what keeps them exact.
    fn precise() -> ShapeFloats {
        ShapeFloats {
            softness: 0,
            tension: 0.123,
            drag: 0.456,
            gravity: -1.789,
            wind: 0.234,
            force: [0.5, -0.25, 1.75],
            light: [0.111, 0.222, 0.333],
            intensity: 0.444,
            radius: 3.25,
            cutoff: 0.125,
            falloff: 1.5,
        }
    }

    #[test]
    fn the_default_is_what_an_empty_blob_decodes_to() {
        // The four blank sites build their shape from a literal `vec![0]`
        // instead of decoding it. This is what keeps the two from drifting.
        assert_eq!(ShapeFloats::default(), decode_shape_floats(&[0]));
        assert_eq!(ShapeFloats::default(), decode_shape_floats(&[]));
        assert_eq!(default_box().shape_floats, ShapeFloats::default());
    }

    #[test]
    fn a_softness_above_three_survives_the_store_where_the_blob_collapses_it() {
        // The pin holds `FlexiSoftness` as an `int`, sets it with no clamp
        // (`LSLSystemAPI.cs` 8103 and 8113) and its getter returns the live
        // field, so a script that sets softness 9 reads back 9. The entry the
        // blob carries keeps only the two lowest bits, so decoding the same
        // entry gives 1 and only the stored field keeps what the script asked
        // for. Remove `softness` from `ShapeFloats` and this stops compiling.
        let mut shape = default_box();
        let flexi = apply_extra_param(
            &shape.extra_params,
            0x10,
            true,
            &flexi_payload(9, 0.0, 0.0, -10.0, 0.0, [0.0; 3]),
        )
        .expect("a sixteen-byte flexi payload");

        assert_eq!(
            decode_shape_floats(&flexi).softness,
            1,
            "the blob carries only the two lowest bits"
        );

        shape.extra_params = flexi;
        // What the `PRIM_FLEXIBLE` arm stores beside the blob: the softness the
        // script handed over, where the entry kept two bits of it.
        shape.shape_floats = ShapeFloats {
            softness: 9,
            ..shape.shape_floats
        };
        assert_eq!(decode_shape_floats(&shape.extra_params).softness, 1);
        assert_eq!(shape.shape_floats.softness, 9);
    }

    #[test]
    fn a_script_write_survives_a_read_back_at_full_precision() {
        // What a script write stores: the blob, quantised because that is the
        // wire's own form, and the fifteen beside it at the precision it was
        // handed. Reading the blob alone gives the quantised grid for the eight
        // and the exact floats for the six the entry carries in full.
        let want = precise();
        let mut shape = default_box();
        shape.shape_floats = want;
        let flexi = apply_extra_param(
            &shape.extra_params,
            0x10,
            true,
            &flexi_payload(
                1,
                want.tension,
                want.drag,
                want.gravity,
                want.wind,
                want.force,
            ),
        )
        .expect("a sixteen-byte flexi payload");
        shape.extra_params = apply_extra_param(
            &flexi,
            0x20,
            true,
            &light_payload(
                want.light,
                want.radius,
                want.cutoff,
                want.falloff,
                want.intensity,
            ),
        )
        .expect("a sixteen-byte light payload");

        assert_eq!(
            decode_shape_floats(&shape.extra_params),
            ShapeFloats {
                softness: 1,
                tension: f32::from(1u8) / 10.0,
                drag: f32::from(4u8) / 10.0,
                gravity: f32::from(82u8) / 10.0 - 10.0,
                wind: f32::from(2u8) / 10.0,
                force: want.force,
                light: [
                    f32::from(28u8) * (1.0f32 / 255.0),
                    f32::from(56u8) * (1.0f32 / 255.0),
                    f32::from(84u8) * (1.0f32 / 255.0),
                ],
                intensity: f32::from(113u8) * (1.0f32 / 255.0),
                radius: want.radius,
                cutoff: want.cutoff,
                falloff: want.falloff,
            },
            "the blob is the wire's form: eight quantised, six exact"
        );
        assert_ne!(decode_shape_floats(&shape.extra_params), shape.shape_floats);
        assert_eq!(shape.shape_floats, want, "the stored fifteen are precise");
    }

    #[test]
    fn a_light_turned_off_keeps_the_radius_and_falloff_it_was_given() {
        // `ReadInUpdateExtraParam`'s `!inUse` branch (`PrimitiveBaseShape.cs`
        // 1107-1111) flips only `LightEntry` and returns, so every field stands,
        // and the `PRIM_POINT_LIGHT` getter (`LSLSystemAPI.cs` 9309) reads the
        // fields rather than the entry. A light turned off must still read back
        // the radius and falloff the last write carried, which is what the
        // oracle's `light_off` case asks for. The blob no longer carries them, so
        // only the store beside it can answer.
        let mut shape = default_box();
        shape.extra_params = apply_extra_param(
            &shape.extra_params,
            0x20,
            true,
            &light_payload([0.0; 3], 1.0, 0.5, 0.1, 0.0),
        )
        .expect("a sixteen-byte light payload");
        // What the arm stores beside it: the values it was handed, and the entry
        // it is about to drop.
        shape.shape_floats = ShapeFloats {
            radius: 1.0,
            cutoff: 0.5,
            falloff: 0.1,
            ..shape.shape_floats
        };

        shape.extra_params = apply_extra_param(&shape.extra_params, 0x20, false, &[])
            .expect("clearing an entry the wire carries");
        assert!(
            !entries(&shape.extra_params)
                .iter()
                .any(|(kind, _)| *kind == 0x20),
            "the light entry is gone from the blob"
        );
        assert_eq!(
            decode_shape_floats(&shape.extra_params).radius,
            0.0,
            "the blob alone answers zero"
        );
        assert_eq!(shape.shape_floats.radius, 1.0, "the field stands");
        assert_eq!(shape.shape_floats.cutoff, 0.5);
        assert_eq!(shape.shape_floats.falloff, 0.1);
    }

    #[test]
    fn the_other_entries_pass_a_flexi_and_a_light_write_through_unchanged() {
        // A sculpt, a projection, mesh flags, a probe and one material entry
        // written first must still be in the blob after either of the two
        // quantising kinds is written, byte for byte.
        let sculpt = [7u8; 17];
        let projection = [9u8; 28];
        let flags = 0x00aa_bbccu32.to_le_bytes();
        let probe = [3u8; 9];
        let mut materials = vec![1u8, 4];
        materials.extend(std::iter::repeat_n(0x5au8, 16));

        let mut existing = vec![0u8];
        for (kind, payload) in [
            (0x30u8, &sculpt[..]),
            (0x40, &projection[..]),
            (0x70, &flags[..]),
            (0x90, &probe[..]),
            (0x80, &materials[..]),
        ] {
            existing = apply_extra_param(&existing, u16::from(kind), true, payload)
                .expect("an entry the wire carries");
        }
        let before = entries(&existing);
        assert_eq!(before.len(), 5, "the five entries were written");

        let after = apply_extra_param(
            &existing,
            0x10,
            true,
            &flexi_payload(0, 0.3, 0.0, -10.0, 0.0, [0.0; 3]),
        )
        .expect("a sixteen-byte flexi payload");
        let after = apply_extra_param(
            &after,
            0x20,
            true,
            &light_payload([1.0, 1.0, 1.0], 0.0, 0.0, 0.0, 1.0),
        )
        .expect("a sixteen-byte light payload");

        let after_entries = entries(&after);
        // The encoder writes flexi and light first, then the other five in its
        // own order, so the seven are all there and none lost a byte.
        assert_eq!(
            after_entries
                .iter()
                .map(|(kind, _)| *kind)
                .collect::<Vec<u8>>(),
            vec![0x10, 0x20, 0x30, 0x40, 0x70, 0x90, 0x80],
            "the entry kinds"
        );
        for (kind, payload) in &before {
            assert!(
                after_entries.contains(&(*kind, payload.clone())),
                "kind {kind:#04x} did not survive its payload"
            );
        }
    }
}
