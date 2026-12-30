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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SOPMaterial.cs
//     (FaceMaterial 103-334: the eight byte, ten float and three UUID field
//       declarations 106-134, the copy constructor 139-163, the OSDMap
//       constructor 165-193, genID 195-200, GetHashCode 202-223, Equals
//       225-252, toOSD 254-285 and toLLSDxml 287-333)
//   Source/OpenSim.Region.OptionalModules/Materials/MaterialsModule.cs
//     (GetPutEmptyResponseBytes 68, MakeAsset 735-744, ZCompressOSD 796-803
//       and ZDecompressBytesToOsd 805-813)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q923's legacy materials: the `FaceMaterial` record the pin carries per
//! texture-entry face, its two encodings, the content hash that ids it, and the
//! zlib-wrapped LLSD the `RenderMaterials` capability sends.
//!
//! This is the *older* material system, not PBR. A legacy material is a
//! normal map and a specular map over one face, stored as an `osmaterial`
//! asset whose bytes are the material's own LLSD XML, and referenced per face
//! by [`ferroan_types::TextureFaceSet::material_id`]. The `RenderMaterials`
//! column of `PrimitiveBaseShape` and the GLTF overrides beside it are a
//! different store, already ported, and nothing here touches them.
//!
//! Three things in here are byte-exactness traps the pin sets and this file
//! reproduces rather than fixes, each recorded in
//! [docs/found/Q923.md](../../../docs/found/Q923.md):
//!
//! * The two encodings of the same floats disagree. `toOSD` (254-285) writes
//!   `(int)(scale * value)`, which truncates toward zero; `toLLSDxml` (287-333)
//!   writes `(int)(scale * value + 0.5f)`, which rounds. For `-1.2` the first
//!   answers `-12000` and the second `-11999`. [`FaceMaterial::to_osd`] and
//!   [`FaceMaterial::to_llsd_xml`] therefore take different paths over one
//!   key list, and [`to_osd_value`] and [`to_asset_value`] are the two.
//! * The two XML writers disagree on zero. `to_llsd_xml` goes through
//!   `LLSDxmlEncode2`, whose `AddElem` writes `<integer />`, `<uuid />` and
//!   `<binary />` for an empty value; the cap's own reply goes through
//!   `OSDParser.SerializeLLSDXmlToBytes`, whose writer emits
//!   `<integer>0</integer>` and a full `<uuid>` element. That is
//!   [`ferroan_llsd::to_xml_builder`] against [`ferroan_llsd::to_xml`], and
//!   the material's id is the MD5 of the *builder* form, so the asset bytes
//!   and the reply bytes are not interchangeable.
//! * The id is the content hash. `genID` (195-200) MD5s `toLLSDxml()`'s bytes
//!   and takes the digest as the UUID, so the asset UUID *is* the material's
//!   identity and two equal materials share one asset. `MakeAsset` (735-744)
//!   names the asset with that same UUID.
//!
//! Rust has no `FaceMaterial::get_hash_code`: the method is deliberately not
//! ported. The pin's `GetHashCode` (202-223) is an `unsafe` walk over twelve
//! `int` words of the struct's raw layout from `DiffuseAlphaMode` on, XORed
//! with the two UUID hashes; it exists only to key the module's private
//! `m_changed` dictionary, its value is not observable on any wire, and
//! AGENTS.md section 2 forbids unsafe code outside the two native crates.
//! [`crate::materials_store::MaterialsStore`] keys `changed` by material id
//! instead, which is the same set of materials in the same order and answers
//! the same question the dictionary asks.

use std::io::{Read, Write};

use ferroan_llsd::{Llsd, Map, from_binary, from_xml, to_binary, to_xml};
use flate2::{Compression, write::ZlibEncoder};
use md5::{Digest, Md5};
use uuid::Uuid;

/// The `float scale = 10000f` of `toOSD` (257) and the `const float scale =
/// 10000f` of `toLLSDxml` (289), and its inverse `const float scale = 0.0001f`
/// of the OSDMap constructor (169).
///
/// The wire carries the offsets, the repeats and the rotation multiplied by
/// this, so a face's normal repeat of `1.0` travels as `10000`.
const WIRE_SCALE: f32 = 10000.0;
const LOAD_SCALE: f32 = 0.0001;

/// `GetPutEmptyResponseBytes` (68), the fixed reply the PUT cap answers with at
/// 732. The GET cap's `CacheGet ?? GetPutEmptyResponseBytes` (780) reads like a
/// second reader and is not one: 756-779 assigns `CacheGet` on every path that
/// reaches 780, so the `??` never fires and what a first GET on an empty store
/// answers is the document 773-778 computes. That document is these same bytes —
/// the payload is a twelve-byte zlib stream, `78 da 8b 66 00 82 58 00 02 85 00
/// b9`, which inflates to `5b 00 00 00 00 5d`: a zero-length LLSD binary array
/// with no `<?llsd/binary?>` header — and `empty-array` in
/// `fixtures/materials-cap/cases.json` records the pin compressing one, so the
/// agreement is measured and not read off the constant. The constant itself is
/// quoted from the pin and not derived, because the pin ships it as text and a
/// viewer that has seen it once sees the same 74 bytes every time.
pub const EMPTY_MATERIALS_RESPONSE: &[u8] =
    b"<llsd><map><key>Zipped</key><binary>eNqLZgCCWAAChQC5</binary></map></llsd>";

/// One face's legacy material: `FaceMaterial` (`SOPMaterial.cs` 103-334).
///
/// The field names and their defaults are the pin's own. `specular_light_color_a`
/// is carried because the pin carries it, and is **dead**: no method reads or
/// writes it (106-134 declares it, 139-163's copy constructor omits it, 165-193
/// does not assign it, and both encodings write a literal `255` as `SpecColor`'s
/// fourth element, 277 and 317). It stays at its initialiser, 255, for the life of the record.
// `Eq` is not derived: the ten floats are `f32`, and a record that holds
// one cannot be an `Eq`. The pin's `Equals` (225-252) compares the same fields
// and ignores `ID`, the dead alpha and the two hash fields; this compares all
// twenty-one, which is a stricter rule than the pin's and is used only by the
// tests and by the store's own equality checks, never as a dictionary key.
#[derive(Clone, PartialEq, Debug)]
pub struct FaceMaterial {
    /// `DiffuseAlphaMode`, default 1 (106). The pin's no-op test (831, 414,
    /// 654) is this being 1 with both map ids nil, which is "an ordinary
    /// diffuse face" and never becomes an asset.
    pub diffuse_alpha_mode: u8,
    /// `AlphaMaskCutoff`, default 0 (107).
    pub alpha_mask_cutoff: u8,
    /// `SpecularLightExponent`, default 51 (108) — SL's specular power.
    pub specular_light_exponent: u8,
    /// `EnvironmentIntensity`, default 0 (109).
    pub environment_intensity: u8,
    /// `NormalOffsetX`, default 0 (111).
    pub normal_offset_x: f32,
    /// `NormalOffsetY`, default 0 (112).
    pub normal_offset_y: f32,
    /// `NormalRepeatX`, default 1 (113).
    pub normal_repeat_x: f32,
    /// `NormalRepeatY`, default 1 (114).
    pub normal_repeat_y: f32,
    /// `NormalRotation`, default 0 (115).
    pub normal_rotation: f32,
    /// `SpecularOffsetX`, default 0 (117).
    pub specular_offset_x: f32,
    /// `SpecularOffsetY`, default 0 (118).
    pub specular_offset_y: f32,
    /// `SpecularRepeatX`, default 1 (119).
    pub specular_repeat_x: f32,
    /// `SpecularRepeatY`, default 1 (120).
    pub specular_repeat_y: f32,
    /// `SpecularRotation`, default 0 (121).
    pub specular_rotation: f32,
    /// `SpecularLightColorR`, default 255 (123).
    pub specular_light_color_r: u8,
    /// `SpecularLightColorG`, default 255 (124).
    pub specular_light_color_g: u8,
    /// `SpecularLightColorB`, default 255 (125).
    pub specular_light_color_b: u8,
    /// `SpecularLightColorA`, default 255 (126). Dead — see the struct note.
    pub specular_light_color_a: u8,
    /// `NormalMapID`, default the nil UUID (128). The `osmaterial` asset id of
    /// the face's normal map, or nil for none.
    pub normal_map_id: Uuid,
    /// `SpecularMapID`, default the nil UUID (129).
    pub specular_map_id: Uuid,
    /// `ID`, default the nil UUID (132): the material's own id, which is the
    /// MD5 of its asset bytes and therefore also the UUID of its asset.
    pub id: Uuid,
}

impl Default for FaceMaterial {
    fn default() -> Self {
        Self {
            diffuse_alpha_mode: 1,
            alpha_mask_cutoff: 0,
            specular_light_exponent: 51,
            environment_intensity: 0,
            normal_offset_x: 0.0,
            normal_offset_y: 0.0,
            normal_repeat_x: 1.0,
            normal_repeat_y: 1.0,
            normal_rotation: 0.0,
            specular_offset_x: 0.0,
            specular_offset_y: 0.0,
            specular_repeat_x: 1.0,
            specular_repeat_y: 1.0,
            specular_rotation: 0.0,
            specular_light_color_r: 255,
            specular_light_color_g: 255,
            specular_light_color_b: 255,
            specular_light_color_a: 255,
            normal_map_id: Uuid::nil(),
            specular_map_id: Uuid::nil(),
            id: Uuid::nil(),
        }
    }
}

impl FaceMaterial {
    /// `FaceMaterial(FaceMaterial other)` (139-163): the pin's copy
    /// constructor, which null-checks and then copies nineteen fields.
    ///
    /// It omits `SpecularLightColorA`, which keeps 255, and it omits `ID`, so
    /// **a copy always answers the nil UUID** and every caller that means to
    /// keep the identity re-assigns it (`GetMaterialCopy`'s three callers in
    /// `LSL_Api.cs` 11529, 11586 and 11653 do). It also omits the two private
    /// hash fields. [`crate::materials_store::MaterialsStore::get_copy`] is the
    /// one place this is offered, because the pin's own `GetMaterialCopy`
    /// (822-827) is `new FaceMaterial(fm)`.
    pub fn from_copy(other: &FaceMaterial) -> FaceMaterial {
        FaceMaterial {
            diffuse_alpha_mode: other.diffuse_alpha_mode,
            alpha_mask_cutoff: other.alpha_mask_cutoff,
            specular_light_exponent: other.specular_light_exponent,
            environment_intensity: other.environment_intensity,
            normal_offset_x: other.normal_offset_x,
            normal_offset_y: other.normal_offset_y,
            normal_repeat_x: other.normal_repeat_x,
            normal_repeat_y: other.normal_repeat_y,
            normal_rotation: other.normal_rotation,
            specular_offset_x: other.specular_offset_x,
            specular_offset_y: other.specular_offset_y,
            specular_repeat_x: other.specular_repeat_x,
            specular_repeat_y: other.specular_repeat_y,
            specular_rotation: other.specular_rotation,
            specular_light_color_r: other.specular_light_color_r,
            specular_light_color_g: other.specular_light_color_g,
            specular_light_color_b: other.specular_light_color_b,
            // The copy constructor does not assign it: 255 stays (126).
            specular_light_color_a: 255,
            normal_map_id: other.normal_map_id,
            specular_map_id: other.specular_map_id,
            // The copy constructor does not assign it: the nil UUID stays (132).
            id: Uuid::nil(),
        }
    }

    /// `FaceMaterial(OSDMap mat)` (165-193): the material an `osmaterial`
    /// asset's LLSD XML, or a cap's `Material` map, describes.
    ///
    /// An absent key does **not** fail. `OSDMap`'s indexer answers a fresh
    /// `OSD` of type `Unknown` for a key the map does not hold, and every
    /// `As*` accessor has a non-throwing default branch, so a short document
    /// reads as the zeros below rather than as an error. `OSD`, `OSDMap` and
    /// `Color4` come from the `UtopiaSkye.OpenMetaverse.StructuredData` and
    /// `.Types` 1.2.9 packages `Directory.Build.props` 30-35 references, and
    /// neither package is in the pin's tree. Two consequences follow, and they
    /// are witnessed differently:
    ///
    /// * a missing `SpecColor` reads `Color4.Black`, so the three colour bytes
    ///   become **0** and not their 255 defaults, while `specular_light_color_a`
    ///   keeps 255 because the constructor never assigns it. **This one is a
    ///   reading of the package and not a measurement**: no recorded asset
    ///   omits `SpecColor`, because `toLLSDxml` always writes it (313-318), so
    ///   this crate's own test is the only witness and `docs/found/Q923.md`
    ///   names it as one;
    /// * `scale` is `0.0001f` against `toOSD`'s `10000f`, but `toOSD` truncated
    ///   on the way out, so the round trip is lossy and a material that went
    ///   out as `-1.2` comes back as `-1.19999...`. The recording measures
    ///   this: `two` and `negative` carry `round_trip_is_lossy` true, and
    ///   `stored_osd`'s `NormOffsetX` of `-11998` against `osd`'s `-12000`.
    ///
    /// The only failure is a document that is not a map at all, and the caller
    /// decides what that means: `GetStoredMaterialInFace` (402-410) catches it
    /// and returns false, while `RenderMaterialsPutCap` (615, 646-650) reads
    /// `as OSDMap` and takes the null as "the viewer is removing this material".
    pub fn from_osd_map(mat: &Map) -> FaceMaterial {
        // `mat["SpecColor"].AsColor4()` (184): an array of four reals, or
        // `Color4.Black`. A length other than four is Black, so the three
        // bytes this stores are 0 and not the 255 defaults.
        let colour = match mat.get("SpecColor") {
            Some(Llsd::Array(items)) if items.len() == 4 => [
                items[0].as_f32(),
                items[1].as_f32(),
                items[2].as_f32(),
                items[3].as_f32(),
            ],
            _ => [0.0; 4],
        };

        // One literal and not a default-then-assign, which
        // `field_reassign_with_default` refuses; the pin's own constructor
        // (165-193) assigns field by field and this says the same nineteen.
        // Two are **deliberately absent** and take their initialiser:
        // `specular_light_color_a`, which no method at the pin reads or writes
        // and which stays 255 exactly as it does there, and `id`, which the
        // document does not carry and which `GetStoredMaterialInFace` assigns
        // from the asset's own uuid at 422 and not from the map.
        FaceMaterial {
            normal_map_id: mat.get("NormMap").map_or(Uuid::nil(), Llsd::as_uuid),
            normal_offset_x: scaled(mat, "NormOffsetX"),
            normal_offset_y: scaled(mat, "NormOffsetY"),
            normal_repeat_x: scaled(mat, "NormRepeatX"),
            normal_repeat_y: scaled(mat, "NormRepeatY"),
            normal_rotation: scaled(mat, "NormRotation"),
            specular_map_id: mat.get("SpecMap").map_or(Uuid::nil(), Llsd::as_uuid),
            specular_offset_x: scaled(mat, "SpecOffsetX"),
            specular_offset_y: scaled(mat, "SpecOffsetY"),
            specular_repeat_x: scaled(mat, "SpecRepeatX"),
            specular_repeat_y: scaled(mat, "SpecRepeatY"),
            specular_rotation: scaled(mat, "SpecRotation"),
            specular_light_color_r: byte_of(colour[0]),
            specular_light_color_g: byte_of(colour[1]),
            specular_light_color_b: byte_of(colour[2]),
            specular_light_exponent: byte_of_uint(mat.get("SpecExp")),
            environment_intensity: byte_of_uint(mat.get("EnvIntensity")),
            diffuse_alpha_mode: byte_of_uint(mat.get("DiffuseAlphaMode")),
            alpha_mask_cutoff: byte_of_uint(mat.get("AlphaMaskCutoff")),
            ..FaceMaterial::default()
        }
    }

    /// The no-op test, at its three sites: `AddNewMaterial` (831),
    /// `GetStoredMaterialInFace` (414) and `GetLegacyStoredMaterialsInPart`
    /// (316). A material that is an ordinary diffuse face — alpha mode 1 with
    /// neither map — is not stored and its face's `MaterialID` goes back to the
    /// nil UUID, so a default [`FaceMaterial`] never becomes an asset.
    pub fn is_noop(&self) -> bool {
        self.diffuse_alpha_mode == 1 && self.normal_map_id.is_nil() && self.specular_map_id.is_nil()
    }

    /// `genID()` (195-200): MD5 over the material's own asset bytes, taken as
    /// the UUID.
    ///
    /// `new UUID(byte[] source, int pos)` is byte-identity with `ToBytes` on
    /// little-endian, so the sixteen digest bytes are the UUID's sixteen bytes
    /// in order and [`Uuid::as_bytes`] answers exactly what the pin writes into
    /// the asset table and into a `Zipped` element's raw UUID. The digest is
    /// over the **builder** form of the XML, `<integer />` and `<uuid />` and
    /// all; hashing the [`to_xml`] form instead would id
    /// every material differently and no asset would ever be found.
    ///
    /// `AddNewMaterial` (837) calls this **outside** the store's lock (839) and
    /// it mutates the caller's record, so a caller that keeps the record sees
    /// its id appear. On a content-hash collision the incoming record is
    /// discarded and only the refcount rises (841-842); the stored record keeps
    /// its identity.
    pub fn gen_id(&mut self) {
        let digest = Md5::digest(self.to_llsd_xml());
        // `Md5::digest` answers exactly sixteen bytes for every input, so the
        // conversion cannot fail; the fallback keeps this free of an `unwrap`
        // (AGENTS.md §6) on a value no outside input reaches.
        let bytes: [u8; 16] = digest.as_slice().try_into().unwrap_or_default();
        self.id = Uuid::from_bytes(bytes);
    }

    /// `toOSD()` (254-285): the map the two caps send, in the pin's key order.
    ///
    /// `SpecColor`'s fourth element is the literal `255` (277), not
    /// `SpecularLightColorA`, which is dead. The ten floats go out
    /// multiplied by [`WIRE_SCALE`] and **truncated** (260-271), which is the
    /// first of the two encodings' disagreements. The two caps call it at 511
    /// and 767 and nothing else does.
    pub fn to_osd(&self) -> Llsd {
        Llsd::Map(to_osd_value(self))
    }

    /// `toLLSDxml()` (287-333) with no `osUTF8` appended: the `osmaterial`
    /// asset's bytes, and the input to [`FaceMaterial::gen_id`].
    ///
    /// `LLSDxmlEncode2.Start(1024, false)` writes no XML declaration, so the
    /// document is `<llsd>` … `</llsd>` with no whitespace anywhere and no
    /// trailing newline, and an empty value collapses to its self-closing
    /// empty tag. [`ferroan_llsd::to_xml_builder`] is that family;
    /// [`ferroan_llsd::to_xml`] is the cap's encoder and is **not** the same
    /// bytes for a zero.
    pub fn to_llsd_xml(&self) -> Vec<u8> {
        ferroan_llsd::to_xml_builder(&Llsd::Map(to_asset_value(self)))
    }

    /// `MakeAsset`'s (735-744) `Data`: the asset bytes, which are
    /// [`FaceMaterial::to_llsd_xml`].
    ///
    /// The asset's own UUID is the material's, its name is the literal
    /// `osmaterial`, its type is `AssetType.OSMaterial` (`-2`, read as the
    /// signed byte `-2` and on the wire as `-258`), its creator id is all
    /// zeros and `Local` is false at both call sites (192, 203).
    pub fn to_asset_bytes(&self) -> Vec<u8> {
        self.to_llsd_xml()
    }
}

/// One float of the wire map: `LOAD_SCALE * (float)value.AsReal()` (171-182,
/// the scale at 169), with an absent or wrongly typed key reading `0`.
fn scaled(mat: &Map, key: &str) -> f32 {
    mat.get(key).map_or(0.0, |v| LOAD_SCALE * v.as_f32())
}

/// `(byte)Colour.R` and its two peers (185-187), the CLI's truncate-then-mask:
/// the fractional part goes and the result keeps its low eight bits, so `300`
/// answers `44` as it does in C# and not the `255` a saturating cast would.
fn byte_of(value: f32) -> u8 {
    (value as i32) as u8
}

/// `(Byte)mat[key].AsUInteger()` (189-192). `AsUInteger` of an integer is its
/// bits, of a real a truncation, of a string a parsed whole number and of
/// anything else `0`, which is [`Llsd::as_u32`]; the `(byte)` then masks.
fn byte_of_uint(value: Option<&Llsd>) -> u8 {
    value.map_or(0, Llsd::as_u32) as u8
}

/// The ten float keys [`to_osd_value`] and [`to_asset_value`] write, scaled by
/// `toOSD`'s `10000f` (257) with the truncating cast (260-271) and by
/// `toLLSDxml`'s with the rounding one (289, 300-311).
///
/// `round` is the whole of the difference between the two: `(int)(scale * x)`
/// against `(int)(scale * x + 0.5f)`. Both truncate toward zero, so on a
/// negative value the rounding form answers one larger — `-1.2` is `-12000`
/// here and `-11999` in the asset bytes.
///
/// The cast is checked by neither language, and the two saturate the same way.
/// What the pin answers is recorded and not transcribed: the materials-cap
/// oracle's `casts` group takes eleven inputs through `float.Parse` on .NET 10 —
/// the framework the pinned tree declares in its `Directory.Build.props` — and
/// reads each one's two answers back out of the `OSDMap` `toOSD` built and the
/// document `toLLSDxml` wrote. `an_out_of_range_float_saturates_alike` parses
/// that group out of `fixtures/materials-cap/cases.json` and asserts Rust's
/// saturating `as` answers all eleven, which is `int.MaxValue` above the range,
/// `int.MinValue` below it and `0` for NaN, in both the truncating and the
/// rounding form.
///
/// The reach is real: a field need not have come off a wire map.
/// `MaterialsStore::decode_asset` (`materials_store.rs` 311-342) parses an
/// `osmaterial` asset out of the asset service and [`scaled`] reads whatever
/// [`Llsd`] the document holds under the key, so a `<real>` arrives at this
/// cast as an arbitrary float and not as an `i32` divided by [`WIRE_SCALE`].
/// What makes that safe is the agreement above and not the input's origin.
fn wire_int(value: f32, round: bool) -> i32 {
    let product = WIRE_SCALE * value;
    if round {
        (product + 0.5) as i32
    } else {
        product as i32
    }
}

/// The seventeen keys with `toOSD`'s truncating floats, for a cap's reply.
fn to_osd_value(face: &FaceMaterial) -> Map {
    let mut map = Map::new();
    map.insert("NormMap".to_owned(), Llsd::Uuid(face.normal_map_id));
    map.insert(
        "NormOffsetX".to_owned(),
        Llsd::Integer(wire_int(face.normal_offset_x, false)),
    );
    map.insert(
        "NormOffsetY".to_owned(),
        Llsd::Integer(wire_int(face.normal_offset_y, false)),
    );
    map.insert(
        "NormRepeatX".to_owned(),
        Llsd::Integer(wire_int(face.normal_repeat_x, false)),
    );
    map.insert(
        "NormRepeatY".to_owned(),
        Llsd::Integer(wire_int(face.normal_repeat_y, false)),
    );
    map.insert(
        "NormRotation".to_owned(),
        Llsd::Integer(wire_int(face.normal_rotation, false)),
    );
    map.insert("SpecMap".to_owned(), Llsd::Uuid(face.specular_map_id));
    map.insert(
        "SpecOffsetX".to_owned(),
        Llsd::Integer(wire_int(face.specular_offset_x, false)),
    );
    map.insert(
        "SpecOffsetY".to_owned(),
        Llsd::Integer(wire_int(face.specular_offset_y, false)),
    );
    map.insert(
        "SpecRepeatX".to_owned(),
        Llsd::Integer(wire_int(face.specular_repeat_x, false)),
    );
    map.insert(
        "SpecRepeatY".to_owned(),
        Llsd::Integer(wire_int(face.specular_repeat_y, false)),
    );
    map.insert(
        "SpecRotation".to_owned(),
        Llsd::Integer(wire_int(face.specular_rotation, false)),
    );
    // `carray.Add(SpecularLightColorR)` and its three peers (274-277): a byte
    // is an `OSDInteger`, and the fourth element is the literal 255 (277)
    // whatever `SpecularLightColorA` holds.
    map.insert(
        "SpecColor".to_owned(),
        Llsd::Array(vec![
            Llsd::Integer(i32::from(face.specular_light_color_r)),
            Llsd::Integer(i32::from(face.specular_light_color_g)),
            Llsd::Integer(i32::from(face.specular_light_color_b)),
            Llsd::Integer(255),
        ]),
    );
    map.insert(
        "SpecExp".to_owned(),
        Llsd::Integer(i32::from(face.specular_light_exponent)),
    );
    map.insert(
        "EnvIntensity".to_owned(),
        Llsd::Integer(i32::from(face.environment_intensity)),
    );
    map.insert(
        "DiffuseAlphaMode".to_owned(),
        Llsd::Integer(i32::from(face.diffuse_alpha_mode)),
    );
    map.insert(
        "AlphaMaskCutoff".to_owned(),
        Llsd::Integer(i32::from(face.alpha_mask_cutoff)),
    );
    map
}

/// The seventeen keys with `toLLSDxml`'s rounding floats, for the asset bytes.
///
/// Same key list and same order as [`to_osd_value`]. `LLSDxmlEncode2` is in the
/// `UtopiaSkye.OpenMetaverse.StructuredData` 1.2.9 package and not in the pin's
/// tree, so whether it renders a `byte` element (314-317, 320-323) differently
/// from an `int` one (300-311) is not read here; it is measured. Every value
/// this map holds is an [`Llsd::Integer`], which [`ferroan_llsd::to_xml_builder`]
/// renders through one `<integer>` element, and the recording's `stored_asset`
/// for all three faces is the bytes this produces.
fn to_asset_value(face: &FaceMaterial) -> Map {
    let mut map = Map::new();
    map.insert("NormMap".to_owned(), Llsd::Uuid(face.normal_map_id));
    map.insert(
        "NormOffsetX".to_owned(),
        Llsd::Integer(wire_int(face.normal_offset_x, true)),
    );
    map.insert(
        "NormOffsetY".to_owned(),
        Llsd::Integer(wire_int(face.normal_offset_y, true)),
    );
    map.insert(
        "NormRepeatX".to_owned(),
        Llsd::Integer(wire_int(face.normal_repeat_x, true)),
    );
    map.insert(
        "NormRepeatY".to_owned(),
        Llsd::Integer(wire_int(face.normal_repeat_y, true)),
    );
    map.insert(
        "NormRotation".to_owned(),
        Llsd::Integer(wire_int(face.normal_rotation, true)),
    );
    map.insert("SpecMap".to_owned(), Llsd::Uuid(face.specular_map_id));
    map.insert(
        "SpecOffsetX".to_owned(),
        Llsd::Integer(wire_int(face.specular_offset_x, true)),
    );
    map.insert(
        "SpecOffsetY".to_owned(),
        Llsd::Integer(wire_int(face.specular_offset_y, true)),
    );
    map.insert(
        "SpecRepeatX".to_owned(),
        Llsd::Integer(wire_int(face.specular_repeat_x, true)),
    );
    map.insert(
        "SpecRepeatY".to_owned(),
        Llsd::Integer(wire_int(face.specular_repeat_y, true)),
    );
    map.insert(
        "SpecRotation".to_owned(),
        Llsd::Integer(wire_int(face.specular_rotation, true)),
    );
    map.insert(
        "SpecColor".to_owned(),
        Llsd::Array(vec![
            Llsd::Integer(i32::from(face.specular_light_color_r)),
            Llsd::Integer(i32::from(face.specular_light_color_g)),
            Llsd::Integer(i32::from(face.specular_light_color_b)),
            Llsd::Integer(255),
        ]),
    );
    map.insert(
        "SpecExp".to_owned(),
        Llsd::Integer(i32::from(face.specular_light_exponent)),
    );
    map.insert(
        "EnvIntensity".to_owned(),
        Llsd::Integer(i32::from(face.environment_intensity)),
    );
    map.insert(
        "DiffuseAlphaMode".to_owned(),
        Llsd::Integer(i32::from(face.diffuse_alpha_mode)),
    );
    map.insert(
        "AlphaMaskCutoff".to_owned(),
        Llsd::Integer(i32::from(face.alpha_mask_cutoff)),
    );
    map
}

/// Why a `Zipped` payload could not be read, or why the cap will not read one.
#[derive(Debug, thiserror::Error)]
pub enum ZippedError {
    /// The element's bytes are not a zlib stream.
    #[error("the zipped payload is not zlib: {0}")]
    Zlib(#[from] std::io::Error),
    /// The stream inflated past [`crate::materials_store::MAX_ZIPPED_BYTES`]. A
    /// 100-byte `Zipped` element can
    /// carry a gigabyte, so the cap is on the inflated size and not on the
    /// compressed one, and it is reported before the LLSD parse sees a byte.
    #[error("the zipped payload inflates past {0} bytes")]
    TooLarge(usize),
    /// The inflated bytes are not LLSD binary.
    #[error("the zipped payload is not LLSD binary: {0}")]
    Binary(#[from] ferroan_llsd::LlsdError),
}

/// `ZCompressOSD(inOsd, useHeader)` (796-803) and `ZDecompressBytesToOsd`
/// (805-813), the two halves of the cap's envelope.
///
/// `useHeader` is false at both live call sites (544, 775); a third at 728 is
/// commented out. So the LLSD binary carries **no** `<?llsd/binary?>` magic and
/// no newline: [`ferroan_llsd::to_binary`] is the headerless form, and
/// [`ferroan_llsd::from_binary`] reads one. The recording measures both halves:
/// every `zip` row carries `use_header` false and a `binary` with no magic, and
/// [`z_decompress_to_osd`] parses it.
///
/// `ZLibStream(sink, CompressionLevel.SmallestSize, true)` is zlib with the
/// best compression and `leaveOpen`, which is a `0x78 0xda` header and
/// [`Compression::best()`] in `flate2`. The two agree byte for byte on the
/// empty array — the twelve bytes of [`EMPTY_MATERIALS_RESPONSE`] — and
/// **disagree on every larger document**, by three bytes of stream on the one-row
/// reply and fifteen on each of the two larger ones the recording holds — four and
/// twenty bytes of XML once the stream is base64 (382 against 378, 494 against
/// 474, 522 against 502), the envelope being the same 41 bytes throughout — while
/// the inflated document between them is the same bytes. A viewer inflates
/// before it reads, so the stream is not reproduced and the test that measures
/// this asserts the disagreement rather than hiding it. The decompressor is a
/// plain `ZLibStream(CompressionMode.Decompress)` — zlib, not raw deflate and
/// not gzip.
///
/// `cap` is the largest inflated size this process will build for one element.
/// It is Ferroan's bound and the pin has none; the caller passes the limit it
/// reports, and a stream past it answers [`ZippedError::TooLarge`] before a
/// single LLSD node exists.
pub fn z_compress_osd(value: &Llsd) -> std::io::Result<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&to_binary(value))?;
    encoder.finish()
}

/// Inflate one `Zipped` element and parse it, bounded by `cap` inflated bytes.
pub fn z_decompress_to_osd(bytes: &[u8], cap: usize) -> Result<Llsd, ZippedError> {
    let mut decoder = flate2::read::ZlibDecoder::new(bytes);
    let mut plain = Vec::new();
    // Read one byte past the cap rather than filling to it, so a stream exactly
    // at the cap is accepted and a stream one byte over is refused instead of
    // being truncated into a document that parses as something else.
    decoder
        .by_ref()
        .take(cap as u64 + 1)
        .read_to_end(&mut plain)?;
    if plain.len() > cap {
        return Err(ZippedError::TooLarge(cap));
    }
    let (value, _read) = from_binary(&plain)?;
    Ok(value)
}

/// Parse the XML body of a cap request: `OSDParser.DeserializeLLSDXml` (478,
/// 558), whose failure both handlers turn into HTTP 400 (482, 562).
pub fn parse_request(body: &[u8]) -> Result<Llsd, ferroan_llsd::LlsdError> {
    from_xml(body)
}

/// Encode one cap reply.
///
/// The two caps do not name the same entry point, and neither is the
/// `LLSDHelpers` serialiser the world map's handler uses: `RenderMaterialsGetCap`
/// (778) writes OpenMetaverse's `OSDParser.SerializeLLSDXmlToBytes(resp)`, which
/// is [`to_xml`], and `RenderMaterialsPostCap` (546) writes
/// `Encoding.UTF8.GetBytes` of `OSDParser.SerializeLLSDXmlString(resp)`, which
/// is [`ferroan_llsd::to_xml_spaced`]. At this pin the two differ on one point
/// only — the
/// spacing of an **undef** element, `<undef/>` against `<undef />`
/// (`crates/ferroan-llsd/src/xml_llsd.rs` 1364 and 1369, the one test of the
/// form; 1560 is the one call that passes it) — and neither reply can carry an
/// undef: a
/// document is `<map>` of one `Zipped` key whose value is a binary, and a binary
/// is never undef. So one encoder serves both, and
/// `both_reply_encoders_agree_on_every_materials_reply` witnesses it over the
/// two documents this file builds rather than leaving it to the reading.
///
/// Both are the informal form: no XML declaration, no trailing newline. The
/// module calls the one-argument `SerializeLLSDXmlToBytes` and
/// [`to_xml`] mirrors the two-argument `(value, false)` overload
/// (`crates/ferroan-llsd/src/xml_llsd.rs` 1345), so the recording's `verbs`
/// rows carry the bytes the one-argument call actually wrote and the region's
/// door test compares them rather than leaving the equivalence to the reading.
pub fn encode_reply(value: &Llsd) -> Vec<u8> {
    to_xml(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `toLLSDxml()` over a default record: the seventeen keys with every zero
    /// collapsed to its self-closing empty tag, the two repeats at `10000`,
    /// `SpecExp` at 51 and `DiffuseAlphaMode` at 1.
    const DEFAULT_ASSET_XML: &str = concat!(
        "<llsd><map><key>NormMap</key><uuid />",
        "<key>NormOffsetX</key><integer /><key>NormOffsetY</key><integer />",
        "<key>NormRepeatX</key><integer>10000</integer>",
        "<key>NormRepeatY</key><integer>10000</integer>",
        "<key>NormRotation</key><integer />",
        "<key>SpecMap</key><uuid />",
        "<key>SpecOffsetX</key><integer /><key>SpecOffsetY</key><integer />",
        "<key>SpecRepeatX</key><integer>10000</integer>",
        "<key>SpecRepeatY</key><integer>10000</integer>",
        "<key>SpecRotation</key><integer />",
        "<key>SpecColor</key><array><integer>255</integer><integer>255</integer>",
        "<integer>255</integer><integer>255</integer></array>",
        "<key>SpecExp</key><integer>51</integer><key>EnvIntensity</key><integer />",
        "<key>DiffuseAlphaMode</key><integer>1</integer>",
        "<key>AlphaMaskCutoff</key><integer /></map></llsd>"
    );

    #[test]
    fn the_default_record_writes_the_pins_asset_bytes() {
        assert_eq!(
            FaceMaterial::default().to_llsd_xml(),
            DEFAULT_ASSET_XML.as_bytes()
        );
    }

    #[test]
    fn the_default_record_is_a_no_op_and_never_becomes_an_asset() {
        // `AddNewMaterial` 831, `GetStoredMaterialInFace` 414 and
        // `GetLegacyStoredMaterialsInPart` 316 all short-circuit this shape.
        assert!(FaceMaterial::default().is_noop());
        let mut face = FaceMaterial {
            normal_map_id: Uuid::from_bytes([3; 16]),
            ..FaceMaterial::default()
        };
        assert!(!face.is_noop());
        face.specular_map_id = Uuid::from_bytes([4; 16]);
        face.diffuse_alpha_mode = 2;
        assert!(!face.is_noop());
        face.diffuse_alpha_mode = 1;
        assert!(!face.is_noop(), "only the triple predicate clears it");
    }

    #[test]
    fn the_id_is_the_md5_of_the_asset_bytes() {
        let mut face = FaceMaterial {
            normal_map_id: Uuid::from_bytes([1; 16]),
            specular_map_id: Uuid::from_bytes([2; 16]),
            normal_repeat_x: 2.5,
            specular_light_color_r: 12,
            specular_light_exponent: 7,
            ..FaceMaterial::default()
        };
        face.gen_id();
        // The same bytes hashed a second time, and the same sixteen bytes read
        // back as the UUID: `new UUID(md5.ComputeHash(data), 0)` is byte
        // identity with `ToBytes`, so the digest *is* the asset UUID.
        let digest = Md5::digest(face.to_llsd_xml());
        assert_eq!(face.id.as_bytes(), digest.as_slice());
        assert_eq!(face.id.to_string().len(), 36);
        assert!(!face.id.is_nil());
    }

    #[test]
    fn to_osd_truncates_where_to_llsd_xml_rounds() {
        // The two encodings' one disagreement, at a negative value: `toOSD`
        // (260) casts `(int)(10000f * -1.2)` to -12000 and `toLLSDxml` (300)
        // casts `(int)(10000f * -1.2 + 0.5f)` to -11999.
        let face = FaceMaterial {
            normal_offset_x: -1.2,
            ..FaceMaterial::default()
        };
        let wire = face.to_osd();
        let asset = ferroan_llsd::from_xml(&face.to_llsd_xml()).unwrap();
        assert_eq!(wire.get("NormOffsetX").as_i32(), -12000);
        assert_eq!(asset.get("NormOffsetX").as_i32(), -11999);
    }

    /// The `casts` group of the materials-cap recording, embedded so that a
    /// fixture which moved fails the build and not a path at run time, as
    /// `sound.rs`'s `recorded()` does for its own.
    fn cast_rows() -> Vec<serde_json::Value> {
        let text = include_str!("../../../fixtures/materials-cap/cases.json");
        let document: serde_json::Value =
            serde_json::from_str(text).expect("the materials-cap fixture parses");
        document["casts"]
            .as_array()
            .cloned()
            .expect("the recording carries a casts group")
    }

    /// One recorded answer, read back as the integer it is: the pin's
    /// `SerializeLLSDXmlString` of the `OSDMap` value `toOSD` stored, or of the
    /// element `toLLSDxml` wrote.
    fn recorded_integer(row: &serde_json::Value, field: &str) -> i32 {
        let xml = row[field]
            .as_str()
            .unwrap_or_else(|| panic!("{field} is not a string"));
        ferroan_llsd::from_xml(xml.as_bytes())
            .unwrap_or_else(|error| panic!("{xml}: {error}"))
            .as_i32()
    }

    /// Both casts over the range, and the numbers come out of the recording
    /// rather than out of a comment: each row is an input the oracle took through
    /// `float.Parse` — so nothing folded at compile time — set on a fresh
    /// `FaceMaterial`, and `to_osd` and `asset` are what `(int)(10000f * x)` and
    /// `(int)(10000f * x + 0.5f)` answered on .NET 10, the framework the pinned
    /// tree declares. This drives the same two encodings the oracle drove rather
    /// than [`wire_int`] alone, so a cast that stopped being reached by either
    /// encoding reddens here too.
    ///
    /// Rust's saturating `as` answers all eleven the same — `i32::MAX` above the
    /// range, `i32::MIN` below it, `0` for NaN — which is what lets a `<real>` key
    /// in a grid-supplied asset reach [`wire_int`] without the two caps parting
    /// company. The rows separate the three ways the range is exceeded: a finite
    /// product past the `int` range (`1e6`, `1e30`), a product that overflowed the
    /// float into an infinity before the cast saw it (`1e35`) and an input that
    /// was already an infinity. `-1.2` is the one row that does not saturate and
    /// the one where the two encodings disagree with each other.
    #[test]
    fn an_out_of_range_float_saturates_alike() {
        let rows = cast_rows();
        // A group that lost its rows would iterate over nothing and pass.
        assert_eq!(rows.len(), 11, "the recording's casts group moved");
        for row in &rows {
            let input = row["input"].as_str().expect("an input");
            assert_eq!(row["field"].as_str(), Some("NormOffsetX"), "{input}");
            let value: f32 = input
                .parse()
                .unwrap_or_else(|error| panic!("the recorded input {input:?}: {error}"));
            let face = FaceMaterial {
                normal_offset_x: value,
                ..FaceMaterial::default()
            };
            let wire = face.to_osd().get("NormOffsetX").as_i32();
            assert_eq!(wire, recorded_integer(row, "to_osd"), "toOSD on {input}");
            let asset = ferroan_llsd::from_xml(&face.to_llsd_xml())
                .expect("the asset parses")
                .get("NormOffsetX")
                .as_i32();
            assert_eq!(
                asset,
                recorded_integer(row, "asset"),
                "toLLSDxml on {input}"
            );
        }
    }

    #[test]
    fn a_record_survives_the_wire_map() {
        let face = FaceMaterial {
            normal_map_id: Uuid::from_bytes([1; 16]),
            specular_map_id: Uuid::from_bytes([2; 16]),
            normal_repeat_x: 3.0,
            specular_offset_y: 0.25,
            specular_light_color_g: 200,
            specular_light_exponent: 30,
            environment_intensity: 9,
            diffuse_alpha_mode: 2,
            alpha_mask_cutoff: 128,
            ..FaceMaterial::default()
        };

        let back = FaceMaterial::from_osd_map(face.to_osd().as_map().unwrap());
        // The round trip is lossy by construction: `toOSD` scaled by 10000 and
        // truncated, so `0.25` comes back exactly and `-1.2` would not.
        assert_eq!(back.normal_map_id, face.normal_map_id);
        assert_eq!(back.specular_map_id, face.specular_map_id);
        assert_eq!(back.normal_repeat_x, 3.0);
        assert_eq!(back.specular_offset_y, 0.25);
        assert_eq!(back.specular_light_color_g, 200);
        assert_eq!(back.specular_light_exponent, 30);
        assert_eq!(back.environment_intensity, 9);
        assert_eq!(back.diffuse_alpha_mode, 2);
        assert_eq!(back.alpha_mask_cutoff, 128);
        // `SpecColor`'s fourth element is the literal 255 and the record's own
        // alpha is dead, so a round trip leaves 255 there.
        assert_eq!(back.specular_light_color_a, 255);
        assert_eq!(back.id, Uuid::nil(), "to_osd does not carry the id");
    }

    #[test]
    fn a_short_map_reads_zeros_and_a_missing_colour_reads_black() {
        // `OSDMap`'s indexer answers `Unknown` for an absent key and every `As*`
        // has a non-throwing default (165-193), so a document missing keys is
        // not an error: the floats read 0 and `SpecColor` reads `Color4.Black`,
        // which makes the three colour bytes 0 and not their 255 defaults.
        let mut map = Map::new();
        map.insert("DiffuseAlphaMode".to_owned(), Llsd::Integer(2));
        let face = FaceMaterial::from_osd_map(&map);
        assert_eq!(face.diffuse_alpha_mode, 2);
        assert_eq!(face.normal_repeat_x, 0.0, "the default 1 is overwritten");
        assert_eq!(face.specular_light_color_r, 0);
        assert_eq!(face.specular_light_color_g, 0);
        assert_eq!(face.specular_light_color_b, 0);
        assert_eq!(face.specular_light_color_a, 255, "never assigned");
        assert_eq!(face.specular_light_exponent, 0);

        // A `SpecColor` of the wrong length is Black too.
        let mut map = Map::new();
        map.insert(
            "SpecColor".to_owned(),
            Llsd::Array(vec![Llsd::Integer(9), Llsd::Integer(9), Llsd::Integer(9)]),
        );
        assert_eq!(FaceMaterial::from_osd_map(&map).specular_light_color_r, 0);
    }

    #[test]
    fn the_copy_constructor_drops_the_id_and_the_alpha() {
        let face = FaceMaterial {
            id: Uuid::from_bytes([9; 16]),
            specular_light_color_r: 40,
            ..FaceMaterial::default()
        };
        let copy = FaceMaterial::from_copy(&face);
        // 139-163 copies nineteen fields and omits `SpecularLightColorA` and
        // `ID`, so a copy always answers the nil UUID and keeps alpha at 255.
        assert_eq!(copy.id, Uuid::nil());
        assert_eq!(copy.specular_light_color_a, 255);
        assert_eq!(copy.specular_light_color_r, 40);
    }

    #[test]
    fn the_empty_response_constant_inflates_to_an_empty_array() {
        // `GetPutEmptyResponseBytes` 68, quoted as text by the pin and answered
        // by the PUT cap at 732. The GET cap quotes it again at 780 as the `??`
        // fallback, which 756-779 makes unreachable: a first GET on an empty
        // store answers the document 773-778 computes instead. That the two are
        // the same bytes is measured over the door, in the `empty-get` row of
        // `crates/ferroan-region/tests/materials_cap.rs`; what is measured here
        // is the constant's own payload and the compressor's.
        let body = ferroan_llsd::from_xml(EMPTY_MATERIALS_RESPONSE).unwrap();
        let zipped = body.get("Zipped").as_binary().to_vec();
        let inner = z_decompress_to_osd(&zipped, 1024).unwrap();
        assert!(inner.is_array());
        assert!(inner.as_array().is_empty());
        // And the same twelve bytes come back out of `flate2` unchanged. That
        // agreement does not extend to a larger document: see the note on
        // `z_compress_osd` above and the `zip` rows the recording holds.
        assert_eq!(
            z_compress_osd(&Llsd::Array(vec![])).unwrap(),
            vec![
                0x78, 0xda, 0x8b, 0x66, 0x00, 0x82, 0x58, 0x00, 0x02, 0x85, 0x00, 0xb9
            ]
        );
    }

    #[test]
    fn a_zipped_payload_past_its_cap_is_refused_before_it_parses() {
        // The pin has no bound here and a small element can carry a great
        // deal, so the cap is on the inflated size and not on the compressed.
        let plain = to_binary(&Llsd::String("x".repeat(4096)));
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&plain).unwrap();
        let zipped = encoder.finish().unwrap();
        assert!(zipped.len() < 200, "the stream is small: {}", zipped.len());
        assert!(matches!(
            z_decompress_to_osd(&zipped, 64),
            Err(ZippedError::TooLarge(64))
        ));
        assert!(z_decompress_to_osd(&zipped, 64 * 1024).is_ok());
        // Not zlib at all is a refusal too, not a panic.
        assert!(matches!(
            z_decompress_to_osd(b"not zlib", 4096),
            Err(ZippedError::Zlib(_))
        ));
    }

    #[test]
    fn the_reply_encoder_and_the_asset_encoder_disagree_on_zero() {
        // `SerializeLLSDXmlToBytes` writes `<integer>0</integer>` and a full
        // `<uuid>` element; `LLSDxmlEncode2.AddElem` writes `<integer />` and
        // `<uuid />`. The cap's reply uses the first and the asset uses the
        // second, and the material's id is the MD5 of the second.
        let mut map = Map::new();
        map.insert("N".to_owned(), Llsd::Integer(0));
        map.insert("U".to_owned(), Llsd::Uuid(Uuid::nil()));
        let value = Llsd::Map(map);
        assert_eq!(
            encode_reply(&value),
            b"<llsd><map><key>N</key><integer>0</integer><key>U</key><uuid>00000000-0000-0000-0000-000000000000</uuid></map></llsd>"
        );
        assert_eq!(
            ferroan_llsd::to_xml_builder(&value),
            b"<llsd><map><key>N</key><integer /><key>U</key><uuid /></map></llsd>"
        );
    }

    #[test]
    fn both_reply_encoders_agree_on_every_materials_reply() {
        // `encode_reply` answers the GET cap's `SerializeLLSDXmlToBytes` (778)
        // and the POST cap's `SerializeLLSDXmlString` (546) with one encoder.
        // That holds because the two differ only on an undef, and neither reply
        // can carry one. The last assert is the other half of the claim: on a
        // document that does hold an undef the two encoders part company, so
        // the agreement above is measured and not assumed.
        // The empty store's own document: `ZCompressOSD` of an empty array
        // (775), which is the twelve bytes the pin quotes inside its constant.
        let empty = Llsd::Map({
            let mut map = Map::new();
            map.insert(
                "Zipped".to_owned(),
                Llsd::Binary(z_compress_osd(&Llsd::Array(vec![])).unwrap()),
            );
            map
        });
        assert_eq!(
            ferroan_llsd::to_xml_spaced(&empty),
            encode_reply(&empty),
            "the empty store's reply"
        );
        assert_eq!(
            encode_reply(&empty),
            EMPTY_MATERIALS_RESPONSE,
            "and it is the constant the pin quotes at 68"
        );

        let mut row = Map::new();
        row.insert(
            "ID".to_owned(),
            Llsd::Binary(Uuid::from_bytes([11; 16]).as_bytes().to_vec()),
        );
        row.insert("Material".to_owned(), FaceMaterial::default().to_osd());
        let mut filled = Map::new();
        filled.insert("Zipped".to_owned(), Llsd::Binary(vec![0x78, 0xda]));
        filled.insert("Rows".to_owned(), Llsd::Array(vec![Llsd::Map(row)]));
        assert_eq!(
            ferroan_llsd::to_xml_spaced(&Llsd::Map(filled.clone())),
            encode_reply(&Llsd::Map(filled)),
            "a document over every material key"
        );

        let undef = Llsd::Map({
            let mut map = Map::new();
            map.insert("N".to_owned(), Llsd::Undef);
            map
        });
        assert_ne!(
            ferroan_llsd::to_xml_spaced(&undef),
            ferroan_llsd::to_xml(&undef),
            "<undef /> against <undef/>"
        );
    }

    #[test]
    fn a_zipped_payload_round_trips_through_the_headerless_binary_form() {
        // `ZCompressOSD` passes `useHeader: false` at all three call sites, so
        // the payload carries no `<?llsd/binary?>` magic and the reader
        // tolerates its absence.
        let mut map = Map::new();
        map.insert(
            "ID".to_owned(),
            Llsd::Binary(Uuid::from_bytes([7; 16]).as_bytes().to_vec()),
        );
        map.insert("Material".to_owned(), FaceMaterial::default().to_osd());
        let value = Llsd::Array(vec![Llsd::Map(map)]);
        let zipped = z_compress_osd(&value).unwrap();
        let back = z_decompress_to_osd(&zipped, 64 * 1024).unwrap();
        assert_eq!(back, value);
        // The headerless form is what `to_binary` writes; the framed one is not.
        assert!(!zipped.starts_with(b"\x78\xda<?llsd"));
        assert_eq!(to_binary(&Llsd::Integer(0))[0], b'i');
    }
}
