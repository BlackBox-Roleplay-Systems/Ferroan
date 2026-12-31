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
//   Source/OpenSim.Framework.Serialization/External/LandDataSerializer.cs
//     (Serialize 183–267)
//   Source/OpenSim.Framework.Serialization/External/RegionSettingsSerializer.cs
//     (Serialize 282–362)
//   Source/OpenSim.Framework.Serialization/ArchiveConstants.cs
//     (SETTINGS_PATH, LANDDATA_PATH, CreateOarLandDataPath)
//   Source/OpenSim.Framework/LandData.cs (the field types and their defaults)
//   Source/OpenSim.Framework/RegionSettings.cs (the field types, SpawnPoint 32–78)
//   Source/OpenSim.Framework/EstateSettings.cs (the two flags the Estate
//     element reads: AllowDirectTeleport 148, AllowEnvironmentOverride 242)
//   Source/OpenSim.Framework.Serialization/TarArchiveWriter.cs (WriteFile 70–73)
//   Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveWriteRequest.cs
//     (Save 579–601)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `settings/` and `landdata/` member bodies a saved OAR holds (P5.66).
//!
//! [`crate::oar::save_oar`] takes a body for each planned member from the
//! caller; these are the two this row's members take, and together they are the
//! whole of `ArchiveWriteRequest.Save`'s first half (579–601): the region
//! settings, environment and estate settings as one `settings/` member, then one
//! `landdata/` member per parcel in `LandChannel.AllParcels()` order.
//! [`crate::oar::member_plan`] names them; this file writes them.
//!
//! Both are an `XmlTextWriter` over a `StringWriter`, so [`TextWriter`] below is
//! the port of that pair and the two bodies differ only in the formatting mode
//! they put on it: `RegionSettingsSerializer.Serialize` sets `Formatting.Indented`,
//! a line feed and two spaces per level before every element and none after the
//! document's last, and `LandDataSerializer.Serialize` sets `Formatting.None`,
//! which writes neither. The prologue declares `utf-16` in both because a `StringWriter`'s
//! encoding is UTF-16 whatever the archive's members are written as —
//! `TarArchiveWriter.WriteFile(string, string)` (70–73) encodes the returned text
//! with `Util.UTF8NoBomEncoding`, so the bytes in the tar are UTF-8 without a byte
//! order mark and the declaration inside them is not.
//!
//! Three rules of `XmlTextWriter` the bodies depend on, each measured on .NET 10
//! rather than reasoned about, and each witnessed in the pin's own recorded
//! output: an element that receives no content is written `<name />` in both
//! modes, which is how the recorded `<Description />`, `<MediaURL />`,
//! `<MusicURL />`, `<MediaDesc />`, `<ParcelAccessList />` and a zero-telehub
//! `<Telehub />` come out; `Convert.ToString(bool)` and `Boolean.ToString()`
//! spell `True` and `False` with a capital, unlike the object XML's own lowercase
//! `true`; and the escaping is `&`, `<`, `>`, the control ranges `0x00`–`0x08`,
//! `0x0B`, `0x0C` and `0x0E`–`0x1F` and the two non-characters U+FFFE and U+FFFF
//! as `&#xNN;`, with quotes, the tab, the line feed, the carriage return, DEL,
//! U+0085, U+00AD, U+2028, U+2029 and U+FEFF and every other character passing
//! through raw — which is `crate::xml::escape`'s rule exactly, so this module
//! reuses it rather than carrying a second copy.
//!
//! `Convert.ToString(float)` is `Single.ToString()` and not the widened `double`'s:
//! `0.1f` writes `0.1`, not `0.10000000149011612`. [`single_text`] and
//! [`double_text`] are the two spellings, each `ferroan-format`'s rendering of one
//! `Value::Single` or `Value::Float`, which is .NET 10's own text for the three
//! non-finite values too — `NaN`, `∞` and `-∞`.
//!
//! What the pin leaves out follows the pin. `RegionSettings.Sandbox` is never
//! written, so a sandbox region's archive carries no trace of it and a reload
//! reads the field's default; `LandData.EnvironmentVersion` is never written
//! either; and the three parcel booleans `SeeAVs`, `AnyAVSnds` and `GrpAVSnds` are
//! `1` and `0` while `IsGroupOwned`, `MediaLoop` and `ObscureMOAP` are `True` and
//! `False`, the two spellings the pin's own reader accepts. The `wipe-owners`
//! option is read for its **presence** and never for its value (200, 203, 225), so
//! `--publish-`, which puts the key in the dictionary with `false` beside it, still
//! writes the zero ids — which is why
//! [`SaveOarOptions::wipe_owners`] keeps the `Option`'s
//! shape rather than a `bool`.
//!
//! The parcel environment is the one field the two sides do not share a type for.
//! The pin's `LandData.Environment` is a parsed `ViewerEnvironment` and it writes
//! `ToOSDString` of that, so the text a member carries is the environment's own
//! encoding and not the archive's: an input of `{'day_length':i14400}` comes back
//! out carrying the day cycle, offset, flags, version and altitude track the
//! parser filled in. [`Parcel::environment`] — the parcel's own field —
//! holds the text, so [`land_data_body`] re-encodes through
//! [`crate::ViewerEnvironment::from_osd_string`], and text it cannot parse is left
//! out. The pin leaves it out for the same reason and not the one the `try { }
//! catch { }` at 254–259 suggests: `FromOSDString` (`ViewerEnvironment.cs`
//! 513–526) catches its own parse errors and returns null, so the reader at
//! `LandDataSerializer.cs` 113–117 stores null and the `Environment != null`
//! guard at 252 skips the whole block. The `catch` is unreachable, because
//! `ToOSDString` (528–540) catches its own errors and returns `String.Empty`
//! rather than throwing, so an environment that failed to *encode* is written as
//! an empty `<Environment />` and not omitted.
//!
//! Neither body bounds itself. The pin caps nothing: `Serialize` returns the whole
//! `StringWriter` whatever it spans. A body's size is bounded where the archive
//! charges it, `oar.save-member-bytes` in
//! `save_oar_at_cap`, and the figures this crate's own readers
//! enforce — `oar.parcel-xml-bytes`, `oar.settings-bytes` — are the ones that cap
//! is built to admit, so this row adds no limit id of its own.

use std::sync::Arc;

use uuid::Uuid;

use crate::RegionSettings;
use crate::StoredEstate;
use crate::ViewerEnvironment;
use crate::parcels::Parcel;
use crate::xml::{base64, escape};

use super::save_console::SaveOarOptions;

/// `UUID.Zero`, which `wipe-owners` writes in place of the group and the owner
/// (`LandDataSerializer.cs` 200 and 225) so that a later reload loads every parcel
/// with the estate owner as its owner.
const ZERO: Uuid = Uuid::nil();

/// One parcel the save writes a `landdata/` member for: the parcel's own fields
/// and the `Bitmap` bytes that member carries.
///
/// `ArchiveWriteRequest.Save` (594–601) takes `lo.LandData` off
/// `scene.LandChannel.AllParcels()` and hands it to `LandDataSerializer.Serialize`
/// with nothing else, so the writer takes a parcel and not a scene. The picture
/// of the region is resolved once, by whichever caller builds these, and the
/// bytes cannot move between [`crate::oar::member_plan`] naming the member
/// and the writer writing it; that is also what keeps the write off the frame
/// loop, since a body is a pure function of a snapshot and holds no lock and no
/// live scene.
///
/// `bitmap` is the one field not on [`Parcel`]. `LandData.Bitmap` defaults to
/// `new byte[512]` (`LandData.cs` 57) and a parcel's own bytes come from one of
/// two places: the land row's `Bitmap` column, which
/// [`ParcelMap::stored_bitmap`](crate::parcels::ParcelMap::stored_bitmap) answers,
/// or the parcel's own cells encoded, which
/// [`ParcelMap::cells_bitmap`](crate::parcels::ParcelMap::cells_bitmap) answers
/// for a parcel `fill_unclaimed` generated with no row. A caller
/// resolves the two the way a store write does — the row's when the parcel has
/// one, the cells otherwise — and hands the bytes here.
#[derive(Clone, Debug)]
pub struct SaveParcel {
    /// `lo.LandData`: the parcel's own fields, every one of them a field
    /// `LandDataSerializer.Serialize` reads or the pin's guard skips.
    pub land: Parcel,
    /// `LandData.Bitmap`, the bytes `Convert.ToBase64String` encodes.
    pub bitmap: Arc<[u8]>,
}

/// An `XmlTextWriter` over a `StringWriter`, the two formatting modes the pin's
/// two serializers put on it.
///
/// `WriteStartDocument` has already run by the time a body starts and writes
/// the declaration alone. Under `Formatting.Indented` the writer's rule, each
/// measured on .NET 10 against a document of this shape and not reasoned
/// about, is that the line feed and the indent belong to the element that
/// *follows* them: [`gap`] puts one before every start tag, every end tag and
/// every [`element`], two spaces to a level, and nothing is written after the
/// document's last element — so a `settings/` body ends `</RegionSettings>`
/// with no line feed after it, which is also what `Formatting.None` gives and
/// the one spelling the two modes share. `XmlTextWriter.Close` flushes and
/// appends nothing.
struct TextWriter {
    text: String,
    /// `Formatting.Indented` for `settings/`, `Formatting.None` for `landdata/`.
    indented: bool,
    /// The depth the next element opens at, one past every open element.
    depth: u32,
}

impl TextWriter {
    /// `new XmlTextWriter(new StringWriter())` with `Formatting` set and
    /// `WriteStartDocument` run.
    fn new(indented: bool) -> Self {
        Self {
            text: String::from("<?xml version=\"1.0\" encoding=\"utf-16\"?>"),
            indented,
            depth: 0,
        }
    }

    /// The line feed and the two spaces per level `Formatting.Indented` writes
    /// before an element, and nothing under `Formatting.None`.
    fn gap(&mut self) {
        if self.indented {
            self.text.push('\n');
            for _ in 0..self.depth {
                self.text.push_str("  ");
            }
        }
    }

    /// `WriteStartElement`: the open tag at this depth, its children one deeper.
    fn start(&mut self, name: &str) {
        self.gap();
        self.text.push('<');
        self.text.push_str(name);
        self.text.push('>');
        self.depth += 1;
    }

    /// `WriteEndElement`: the close tag at the depth the element opened at.
    fn end(&mut self, name: &str) {
        self.depth = self.depth.saturating_sub(1);
        self.gap();
        self.text.push_str("</");
        self.text.push_str(name);
        self.text.push('>');
    }

    /// `WriteStartElement` followed at once by `WriteEndElement`: `<name />`.
    ///
    /// Both modes spell it this way, so a `<Telehub />` for a region with no
    /// telehub object is the same shape as the `<ParcelAccessList />` a parcel
    /// with no entries writes.
    fn empty(&mut self, name: &str) {
        self.gap();
        self.text.push('<');
        self.text.push_str(name);
        self.text.push_str(" />");
    }

    /// `WriteElementString(name, text)`: one element, its content escaped.
    ///
    /// Text this has none of writes `<name />`, which is what an empty
    /// `WriteElementString` writes in both modes and what every one of the
    /// parcel's string fields can reach — the pin's own recording carries
    /// `<Description />`, `<MediaURL />`, `<MusicURL />` and `<MediaDesc />` for a
    /// parcel whose region holds those four empty.
    fn element(&mut self, name: &str, text: &str) {
        self.gap();
        self.text.push('<');
        self.text.push_str(name);
        if text.is_empty() {
            self.text.push_str(" />");
        } else {
            self.text.push('>');
            escape(text, &mut self.text);
            self.text.push_str("</");
            self.text.push_str(name);
            self.text.push('>');
        }
    }
}

/// `RegionSettingsSerializer.Serialize` (`RegionSettingsSerializer.cs` 282–362):
/// the `settings/<region name>.xml` member.
///
/// `environment` is the pin's `RegionEnv`, `scene.RegionEnvironment`, which
/// `ArchiveWriteRequest.Save` passes at 588 and which is null when the region has
/// no environment stored: the `<Environment>` element is then left out altogether
/// rather than written empty. `estate` is `scene.RegionInfo.EstateSettings`, never
/// null on the pin's side — a region with no estate row carries the defaults — and
/// only its two flags are read.
///
/// The element order is the pin's and is not a grouping one would choose:
/// `<General>` carries `MaturityRating` for the field `Maturity` and
/// `BlockLandShowInSearch` for `BlockShowInSearch`, `<GroundTextures>` puts the
/// four PBR ids after the four textures and the eight corner elevations after
/// both, and `<Telehub>` writes its children only inside the
/// `!settings.TelehubObject.IsZero()` guard, so a region with a telehub and no
/// spawn points carries the object and none of the points, and a region with
/// spawn points and a zero telehub object carries neither.
pub fn settings_body(
    settings: &RegionSettings,
    environment: Option<&ViewerEnvironment>,
    estate: &StoredEstate,
) -> String {
    let mut out = TextWriter::new(true);
    out.start("RegionSettings");

    // `<General>`. `settings.AllowDamage.ToString()` and its eleven siblings are
    // `Boolean.ToString()`, so `True` and `False` with a capital.
    out.start("General");
    out.element("AllowDamage", &bool_text(settings.allow_damage));
    out.element("AllowLandResell", &bool_text(settings.allow_land_resell));
    out.element(
        "AllowLandJoinDivide",
        &bool_text(settings.allow_land_join_divide),
    );
    out.element("BlockFly", &bool_text(settings.block_fly));
    out.element(
        "BlockLandShowInSearch",
        &bool_text(settings.block_show_in_search),
    );
    out.element("BlockTerraform", &bool_text(settings.block_terraform));
    out.element("DisableCollisions", &bool_text(settings.disable_collisions));
    out.element("DisablePhysics", &bool_text(settings.disable_physics));
    out.element("DisableScripts", &bool_text(settings.disable_scripts));
    out.element("MaturityRating", &settings.maturity.to_string());
    out.element("RestrictPushing", &bool_text(settings.restrict_pushing));
    out.element("AgentLimit", &settings.agent_limit.to_string());
    out.element("ObjectBonus", &double_text(settings.object_bonus));
    out.end("General");

    // `<GroundTextures>`. The serializer writes the eight ids as they stand: a
    // `RegionSettings` the database has not filled carries four zero textures and
    // four zero PBR ids, and the pin's own round-trip recording holds all eight as
    // `00000000-0000-0000-0000-000000000000` rather than the shipped defaults the
    // terrain module would substitute. `Elevation1*` is the low corner and
    // `Elevation2*` the high, each pair south-west, north-west, south-east,
    // north-east.
    out.start("GroundTextures");
    for (index, texture) in settings.terrain_textures.iter().enumerate() {
        out.element(&format!("Texture{}", index + 1), &texture.to_string());
    }
    for (index, pbr) in settings.terrain_pbr.iter().enumerate() {
        out.element(&format!("PBR{}", index + 1), &pbr.to_string());
    }
    for (name, height) in [
        ("ElevationLowSW", settings.terrain_start_heights[0]),
        ("ElevationLowNW", settings.terrain_start_heights[1]),
        ("ElevationLowSE", settings.terrain_start_heights[2]),
        ("ElevationLowNE", settings.terrain_start_heights[3]),
    ] {
        out.element(name, &double_text(height));
    }
    for (name, height) in [
        ("ElevationHighSW", settings.terrain_height_ranges[0]),
        ("ElevationHighNW", settings.terrain_height_ranges[1]),
        ("ElevationHighSE", settings.terrain_height_ranges[2]),
        ("ElevationHighNE", settings.terrain_height_ranges[3]),
    ] {
        out.element(name, &double_text(height));
    }
    out.end("GroundTextures");

    // `<Terrain>`.
    out.start("Terrain");
    out.element("WaterHeight", &double_text(settings.water_height));
    out.element(
        "TerrainRaiseLimit",
        &double_text(settings.terrain_raise_limit),
    );
    out.element(
        "TerrainLowerLimit",
        &double_text(settings.terrain_lower_limit),
    );
    out.element("UseEstateSun", &bool_text(settings.use_estate_sun));
    out.element("FixedSun", &bool_text(settings.fixed_sun));
    out.element("SunPosition", &double_text(settings.sun_position));
    out.end("Terrain");

    // `<Telehub>`, written always and its children only inside the guard.
    if settings.telehub_object.is_nil() {
        out.empty("Telehub");
    } else {
        out.start("Telehub");
        out.element("TelehubObject", &settings.telehub_object.to_string());
        // `SpawnPoint.ToString()` (`RegionSettings.cs` 75–78) is
        // `string.Format("{0},{1},{2}", Yaw, Pitch, Distance)` over three `float`s:
        // three numbers separated by commas and no spaces anywhere.
        for point in &settings.spawn_points {
            out.element(
                "SpawnPoint",
                &format!(
                    "{},{},{}",
                    single_text(point.yaw),
                    single_text(point.pitch),
                    single_text(point.distance)
                ),
            );
        }
        out.end("Telehub");
    }

    // `<Environment>`, only when the region has one.
    if let Some(environment) = environment {
        out.start("Environment");
        out.element("data", &environment.to_osd_string());
        out.end("Environment");
    }

    // `<Estate>`. `Sandbox` is among the fields the serializer never writes.
    out.start("Estate");
    out.element(
        "AllowDirectTeleport",
        &bool_text(estate.allow_direct_teleport),
    );
    out.element(
        "AllowEnvironmentOverride",
        &bool_text(estate.allow_environment_override),
    );
    out.end("Estate");

    out.end("RegionSettings");
    out.text
}

/// `LandDataSerializer.Serialize` (`LandDataSerializer.cs` 183–267): the
/// `landdata/<global id>.xml` member, one per parcel.
///
/// `parcel` is the snapshot [`SaveParcel`] holds: the parcel's own fields and the
/// bitmap the member carries, resolved when the picture of the region was taken
/// and not here, so the bytes cannot move between the plan naming the member and
/// this writing it. `options` is `m_options`, read only for the presence of
/// `wipe-owners`.
///
/// The element order is the pin's and is alphabetical only at a distance:
/// `Category` and `ClaimDate` come after `AuthBuyerID` and before `ClaimPrice`,
/// `MediaDesc` for `MediaDescription` sits between `MediaType` and `MediaH`, and
/// `MediaH` — the height — is written before `MediaW`, the width. `<Dwell>` is the
/// literal `0` at 245 and `land.dwell` is never read: the pin does not save the
/// dwell, so an archive round trip does not carry it and a reload reads the
/// field's default.
pub fn land_data_body(parcel: &SaveParcel, options: &SaveOarOptions) -> String {
    let land = &parcel.land;
    // `options.ContainsKey("wipe-owners")` at 200, 203 and 225. The value beside
    // the key is never read, so `Some(false)` wipes exactly as `Some(true)` does;
    // see `SaveOarOptions::wipe_owners`.
    let wipe = options.wipe_owners.is_some();
    let mut out = TextWriter::new(false);
    out.start("LandData");

    out.element("Area", &land.area.to_string());
    out.element("AuctionID", &land.auction.to_string());
    out.element("AuthBuyerID", &land.auth_buyer.to_string());
    out.element("Category", &sbyte_text(land.category));
    out.element("ClaimDate", &land.claim_date.to_string());
    out.element("ClaimPrice", &land.claim_price.to_string());
    out.element("GlobalID", &land.id.to_string());
    out.element("GroupID", &if wipe { ZERO } else { land.group }.to_string());
    out.element(
        "IsGroupOwned",
        &bool_text(if wipe { false } else { land.group_owned }),
    );
    // `Convert.ToBase64String(landData.Bitmap)`. The field defaults to
    // `new byte[512]` (`LandData.cs` 57) and is never null on the pin's side,
    // where a null would throw `ArgumentNullException` out of the save; the
    // snapshot resolves the same bytes a store write carries, the stored row's
    // when the parcel has one and the parcel's own cells otherwise. An empty
    // bitmap writes `<Bitmap />`, the empty-element rule above.
    out.element("Bitmap", &base64(&parcel.bitmap));
    out.element("Description", &land.description);
    out.element("Flags", &land.flags.to_string());
    out.element("LandingType", &land.landing_type.to_string());
    out.element("Name", &land.name);
    out.element("Status", &sbyte_text(land.status));
    out.element("LocalID", &land.local_id.to_string());
    out.element("MediaAutoScale", &land.media_auto_scale.to_string());
    out.element("MediaID", &land.media_id.to_string());
    out.element("MediaURL", &land.media_url);
    out.element("MusicURL", &land.music_url);
    out.element("MediaType", &land.media_type);
    out.element("MediaDesc", &land.media_description);
    out.element("MediaH", &land.media_size[1].to_string());
    out.element("MediaW", &land.media_size[0].to_string());
    out.element("MediaLoop", &bool_text(land.media_loop));
    out.element("ObscureMOAP", &bool_text(land.obscure_media));
    out.element("OwnerID", &if wipe { ZERO } else { land.owner }.to_string());

    // `<ParcelAccessList>`, empty as `<ParcelAccessList />`. `Time` is
    // `pal.Expires.ToString()`, an `int`, and `AccessList` is
    // `Convert.ToString((uint)pal.Flags)`.
    if land.access.is_empty() {
        out.empty("ParcelAccessList");
    } else {
        out.start("ParcelAccessList");
        for entry in &land.access {
            out.start("ParcelAccessEntry");
            out.element("AgentID", &entry.agent.to_string());
            out.element("Time", &entry.expires.to_string());
            out.element("AccessList", &entry.flags.to_string());
            out.end("ParcelAccessEntry");
        }
        out.end("ParcelAccessList");
    }

    out.element("PassHours", &single_text(land.pass_hours));
    out.element("PassPrice", &land.pass_price.to_string());
    out.element("SalePrice", &land.sale_price.to_string());
    out.element("SnapshotID", &land.snapshot.to_string());
    // `Vector3.ToString()`, `<10.5, 20.25, 30>`: the angle brackets are part of
    // the text and the writer escapes them, so the element reads
    // `&lt;10.5, 20.25, 30&gt;`.
    out.element("UserLocation", &vector3_text(land.location));
    out.element("UserLookAt", &vector3_text(land.look_at));
    // `"0"` at 245, a literal. The parcel's own dwell is not saved.
    out.element("Dwell", "0");
    out.element("OtherCleanTime", &land.other_clean_time.to_string());
    // The three that are `1` and `0` rather than `True` and `False`.
    out.element("SeeAVs", one_zero(land.see_avs));
    out.element("AnyAVSnds", one_zero(land.any_av_sounds));
    out.element("GrpAVSnds", one_zero(land.group_av_sounds));

    if let Some(text) = parcel_environment_text(land) {
        out.element("Environment", &text);
    }

    out.end("LandData");
    out.text
}

/// The parcel's `<Environment>` text, or `None` for the element the pin leaves
/// out.
///
/// `LandDataSerializer.cs` 252–260 guards on a non-null `Environment`, and that
/// guard is what leaves the element out: `FromOSDString` (`ViewerEnvironment.cs`
/// 513–526) catches its own parse errors and returns null, so the pin's reader at
/// 113–117 stores null and the guard at 252 skips the write. The `try { }
/// catch { }` at 254–259 is unreachable — `ToOSDString` (528–540) returns
/// `String.Empty` rather than throwing — so an environment the pin could not
/// *encode* is written as an empty element and not dropped. Ferroan's parcel holds
/// the text and not the parsed value, so the parse is this side's: text
/// [`crate::ViewerEnvironment::from_osd_string`] cannot read is left out here,
/// which is the same answer the pin's guard reaches.
fn parcel_environment_text(land: &Parcel) -> Option<String> {
    let stored = land.environment.as_deref()?;
    ViewerEnvironment::from_osd_string(stored).map(|environment| environment.to_osd_string())
}

/// `Vector3.ToString()`: `<X, Y, Z>`, three `float`s separated by `, ` and the
/// angle brackets part of the text.
///
/// The witness is the pin's own recorded `<UserLocation>` and `<UserLookAt>`
/// elements in `fixtures/oar-parcels/parcels.json` — `&lt;10.5, 20.25, 30&gt;` and
/// `&lt;0, 0, 0&gt;` — and the parse half of the same text is
/// `crate::parcels::vector_text`, measured against the 1.2.9 assemblies the pin
/// ships and recorded in `docs/found/Q569a.md`. No libopenmetaverse checkout is on
/// this host, so the write half is not read from its source.
fn vector3_text(value: [f32; 3]) -> String {
    format!(
        "<{}, {}, {}>",
        single_text(value[0]),
        single_text(value[1]),
        single_text(value[2])
    )
}

/// `Convert.ToString(bool)` and `Boolean.ToString()`: `True` and `False`.
fn bool_text(value: bool) -> String {
    if value {
        "True".to_owned()
    } else {
        "False".to_owned()
    }
}

/// `"1"` and `"0"`, the three parcel booleans the pin writes as digits
/// (`LandDataSerializer.cs` 260–262).
fn one_zero(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

/// `Convert.ToString((sbyte)value)`, for the two fields the pin's enums carry as
/// signed bytes (`Category` at 194, `Status` at 211).
///
/// Ferroan holds both as an `i32`, because its reader parses the same `sbyte` and
/// rejects anything outside the range (`parcels/oar/land_xml.rs`). A value that
/// got there anyway — a row, a caller, a test — wraps here as the pin's cast
/// wraps it, so 200 writes `-56` and not `200`.
fn sbyte_text(value: i32) -> String {
    (value as i8).to_string()
}

/// `Convert.ToString(float)`: `Single.ToString()` in the console culture's general
/// format, and not the widened `double`'s — `0.1f` writes `0.1` and not
/// `0.10000000149011612`, `1e-7f` writes `1E-07` and `1e9f` writes `1E+09`.
///
/// The three non-finite values need no special case here: `ferroan-format` is the
/// port of .NET 10's number formatting that [fixtures/format-numbers] records, and
/// it prints `NaN`, `∞` and `-∞` for them, which is what `Convert.ToString` answers
/// on that runtime — measured on .NET 10.0.114 for this row and recorded in that
/// fixture's own corpus, where "a non-finite float prints `NaN`, `∞` or `-∞`".
/// `wind_volumes::dotnet_float_text` spells the same three as `Infinity`,
/// `-Infinity` and `NaN`; that is the wind console's own reading and not this
/// writer's, and the archiver does not import it because a wind-domain module is
/// not the archiver's to depend on.
fn single_text(value: f32) -> String {
    render(ferroan_format::Value::Single(value), value)
}

/// `Convert.ToString(double)`: `Double.ToString()` in the same general format.
/// The pin's region settings carry seven of them — `ObjectBonus`, the eight corner
/// elevations, `WaterHeight`, `TerrainRaiseLimit`, `TerrainLowerLimit` and
/// `SunPosition` — and `2.25` writes `2.25`, `33` writes `33` and `0` writes `0`.
/// A negative zero writes `-0`, as `ferroan-format` does.
fn double_text(value: f64) -> String {
    render(ferroan_format::Value::Float(value), value)
}

/// `ferroan-format`'s rendering of one value through the constant `"{0}"` format,
/// whose one argument can neither fail to parse nor fail to render.
///
/// The fallback keeps a future regression in the log and prints Rust's own digits
/// rather than panicking or printing another culture's text, the shape
/// `wind_volumes::dotnet_general_text` takes for the same reason.
fn render(value: ferroan_format::Value, fallback: impl std::fmt::Display) -> String {
    let Ok(parsed) = ferroan_format::parse(Some("{0}")) else {
        tracing::error!("ferroan-scene: the constant \"{{0}}\" format failed to parse");
        return format!("{fallback}");
    };
    match ferroan_format::render(&parsed, &[value]) {
        Ok(text) => text,
        Err(error) => {
            tracing::error!("ferroan-scene: an archive number failed to render: {error}");
            format!("{fallback}")
        }
    }
}
#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::oar::save::MemberKind;
    use crate::oar::save::{SaveRegion, save_oar_to_file};
    use crate::oar::save_console::SaveOarParse;
    use crate::parcels::LandAccess;
    use crate::settings::SpawnPoint;

    /// One fixture, read whole. Every figure a test below compares against was
    /// written by an oracle under `tools/` running the pinned C#, never by this
    /// crate.
    fn fixture(name: &str) -> serde_json::Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(name);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("{}: {error}", path.display());
        });
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// A differing pair of bodies, reported at the first byte that differs.
    fn assert_same(label: &str, got: &str, expected: &str) {
        if got == expected {
            return;
        }
        let at = got
            .bytes()
            .zip(expected.bytes())
            .position(|(left, right)| left != right)
            .unwrap_or(got.len().min(expected.len()));
        let window = 200;
        panic!(
            "{label} differs at byte {at} (got {}, expected {})\n got {:?}\n exp {:?}",
            got.len(),
            expected.len(),
            got.get(at..got.len().min(at + window)).unwrap_or(""),
            expected
                .get(at..expected.len().min(at + window))
                .unwrap_or("")
        );
    }

    fn id(tail: &str) -> Uuid {
        Uuid::parse_str(&format!("00000000-0000-4000-8000-{tail:0>12}")).unwrap()
    }

    // ------------------------------------------------------------- landdata

    /// `LandData.cs`'s field initialisers, which is what `new LandData { … }`
    /// leaves where the oracle's `Land` helper does not assign one. The witness
    /// is `fixtures/oar-parcels/parcels.json`'s `no-land` file: a bare `Land`
    /// call and nothing else, so every element it carries is a default.
    fn land(
        tail: &str,
        name: &str,
        owner: Uuid,
        group: Uuid,
        group_owned: bool,
        bitmap: Vec<u8>,
    ) -> Parcel {
        let area = 16 * bitmap.iter().map(|byte| byte.count_ones()).sum::<u32>() as i32;
        Parcel {
            id: id(tail),
            local_id: i32::from_str_radix(&tail[tail.len() - 1..], 16).unwrap(),
            owner,
            group,
            group_owned,
            name: name.to_owned(),
            description: String::new(),
            area,
            simwide_area: 0,
            auction: 0,
            category: 0,
            claim_date: 0,
            claim_price: 0,
            sale_price: 0,
            status: 0,
            // `LandData`'s own initialiser, the value `Parcel::estate_land`
            // carries into a fresh parcel too.
            flags: 1 | 2 | 8 | 64 | (1 << 13) | (1 << 27) | (1 << 29),
            landing_type: 2,
            media_auto_scale: 0,
            media_id: Uuid::nil(),
            media_url: String::new(),
            music_url: Arc::from(""),
            pass_hours: 0.0,
            pass_price: 0,
            snapshot: Uuid::nil(),
            dwell: 0.0,
            media_type: "none/none".to_owned(),
            media_description: String::new(),
            media_size: [0; 2],
            media_loop: false,
            obscure_media: false,
            obscure_music: false,
            see_avs: true,
            any_av_sounds: true,
            group_av_sounds: true,
            location: [0.0; 3],
            look_at: [0.0; 3],
            aabb_min: [0.0; 3],
            aabb_max: [0.0; 3],
            auth_buyer: Uuid::nil(),
            other_clean_time: 0,
            environment: None,
            environment_version: -1,
            access: Vec::new(),
            stored_bitmap: None,
        }
    }

    /// `Bits(side, on)` in `tools/oar-parcels-oracle/Program.cs`: rows from the
    /// south, LSB first, one bit per cell.
    fn bits(side: usize, on: impl Fn(usize, usize) -> bool) -> Vec<u8> {
        let mut out = vec![0u8; side * side / 8];
        for y in 0..side {
            for x in 0..side {
                if on(x, y) {
                    let n = y * side + x;
                    out[n / 8] |= 1u8 << (n % 8);
                }
            }
        }
        out
    }

    fn entry(agent: Uuid, flags: u32) -> LandAccess {
        LandAccess {
            agent,
            flags,
            expires: 1234,
        }
    }

    /// The `local` file's parcel: `Land("1a", "West & field", Local1, Group1,
    /// false, Bits(64, (x, _) => x < 32), …)` and the thirty assignments that
    /// follow it in the oracle's `Files()`, which is the one case with every
    /// field the writer reads set to something other than its default.
    fn local_parcel() -> Parcel {
        let mut parcel = land(
            "1a",
            "West & field",
            id("a1"),
            id("f1"),
            false,
            bits(64, |x, _| x < 32),
        );
        parcel.access = vec![
            entry(id("a2"), 1),
            entry(id("b1"), 2),
            entry(Uuid::nil(), 1),
        ];
        parcel.description = "first <parcel>".to_owned();
        parcel.auction = 7;
        parcel.auth_buyer = id("a2");
        parcel.category = 3;
        parcel.claim_date = 1_700_000_000;
        parcel.claim_price = 10;
        parcel.flags = 0x4000_0001;
        parcel.landing_type = 1;
        parcel.media_auto_scale = 1;
        parcel.media_id = id("3a");
        parcel.media_url = "http://media.example/a".to_owned();
        parcel.music_url = Arc::from("http://music.example/a");
        parcel.media_type = "text/html".to_owned();
        parcel.media_description = "media".to_owned();
        parcel.media_size = [640, 480];
        parcel.media_loop = true;
        parcel.obscure_media = true;
        parcel.pass_hours = 1.5;
        parcel.pass_price = 25;
        parcel.sale_price = 100;
        parcel.snapshot = id("3b");
        parcel.location = [10.5, 20.25, 30.0];
        parcel.look_at = [1.0, 0.0, 0.0];
        parcel.other_clean_time = 5;
        parcel.see_avs = false;
        parcel.any_av_sounds = false;
        parcel.status = 1;
        parcel
    }

    /// One recorded parcel file and the `LandData` the oracle built for it.
    fn written_parcels() -> Vec<(&'static str, SaveParcel)> {
        let local = local_parcel();
        let mut with_env = land(
            "19",
            "Sky",
            id("a2"),
            Uuid::nil(),
            false,
            bits(64, |_, y| y == 20),
        );
        with_env.environment =
            Some("<llsd><map><key>env_version</key><integer>42</integer></map></llsd>".to_owned());
        with_env.environment_version = 42;
        vec![
            (
                "local",
                SaveParcel {
                    land: local,
                    bitmap: Arc::from(bits(64, |x, _| x < 32).into_boxed_slice()),
                },
            ),
            (
                "stranger",
                SaveParcel {
                    land: land(
                        "1b",
                        "South east",
                        id("b1"),
                        id("f2"),
                        false,
                        bits(64, |x, y| x >= 32 && y < 32),
                    ),
                    bitmap: Arc::from(bits(64, |x, y| x >= 32 && y < 32).into_boxed_slice()),
                },
            ),
            (
                "group-owned",
                SaveParcel {
                    land: land(
                        "1c",
                        "North east",
                        id("b2"),
                        id("f1"),
                        true,
                        bits(64, |x, y| x >= 32 && y >= 32),
                    ),
                    bitmap: Arc::from(bits(64, |x, y| x >= 32 && y >= 32).into_boxed_slice()),
                },
            ),
            (
                "unknown-group-owned",
                SaveParcel {
                    land: land(
                        "1d",
                        "Corner",
                        id("a1"),
                        id("f2"),
                        true,
                        bits(64, |x, y| x == 63 && y == 63),
                    ),
                    bitmap: Arc::from(bits(64, |x, y| x == 63 && y == 63).into_boxed_slice()),
                },
            ),
            (
                "zero",
                SaveParcel {
                    land: land(
                        "1e",
                        "Nobody",
                        Uuid::nil(),
                        Uuid::nil(),
                        false,
                        bits(64, |x, y| x == 0 && y == 63),
                    ),
                    bitmap: Arc::from(bits(64, |x, y| x == 0 && y == 63).into_boxed_slice()),
                },
            ),
            (
                "no-land",
                SaveParcel {
                    land: land("1f", "Empty", id("a1"), Uuid::nil(), false, vec![0; 512]),
                    bitmap: Arc::from(vec![0u8; 512].into_boxed_slice()),
                },
            ),
            (
                "environment",
                SaveParcel {
                    land: with_env,
                    bitmap: Arc::from(bits(64, |_, y| y == 20).into_boxed_slice()),
                },
            ),
            (
                "legacy-512",
                SaveParcel {
                    land: land(
                        "2a",
                        "From a 512",
                        id("a1"),
                        Uuid::nil(),
                        false,
                        bits(128, |x, y| (60..70).contains(&x) && y < 4),
                    ),
                    bitmap: Arc::from(
                        bits(128, |x, y| (60..70).contains(&x) && y < 4).into_boxed_slice(),
                    ),
                },
            ),
            (
                "tiny",
                SaveParcel {
                    land: land("2b", "Tiny", id("a1"), Uuid::nil(), false, vec![0x01]),
                    bitmap: Arc::from(vec![0x01u8].into_boxed_slice()),
                },
            ),
            // Three bytes, not a whole number of 256 m cells: the pin's
            // `Area` is `16 * BitCount` over whatever the array holds, so a
            // legacy or a truncated bitmap writes an area its byte count does
            // not suggest.
            (
                "past-the-square",
                SaveParcel {
                    land: land(
                        "2c",
                        "Past the square",
                        id("a1"),
                        Uuid::nil(),
                        false,
                        vec![0x00, 0x00, 0xff],
                    ),
                    bitmap: Arc::from(vec![0x00u8, 0x00, 0xff].into_boxed_slice()),
                },
            ),
        ]
    }

    /// The `settings/` member text `tools/oar-settings-oracle` recorded for its
    /// `serialize-round-trip` case, whose region settings, environment and
    /// estate are the three the archive test builds beside it.
    fn pin_settings_text() -> String {
        let doc = fixture("oar-settings/load.json");
        doc["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"].as_str() == Some("serialize-round-trip"))
            .expect("the fixture holds no serialize-round-trip case")["members"][0]["text"]
            .as_str()
            .expect("the case holds no member text")
            .to_owned()
    }

    /// One `landdata/` member text `tools/oar-parcels-oracle` recorded under an
    /// empty options dictionary, which is what `save oar` writes.
    fn pin_file_text(name: &str) -> String {
        fixture("oar-parcels/parcels.json")["files"][name]
            .as_str()
            .unwrap_or_else(|| panic!("the fixture holds no {name} file"))
            .to_owned()
    }

    fn options(line: &[&str]) -> SaveOarOptions {
        match crate::oar::save_console::parse_save_oar(line) {
            SaveOarParse::Ready(options) => options,
            other => panic!("the line did not parse: {other:?}"),
        }
    }

    /// The ten `landdata/` texts `tools/oar-parcels-oracle` recorded at Pin10
    /// by calling `LandDataSerializer.Serialize` over the parcels above, each
    /// compared byte for byte.
    ///
    /// The inputs are the ones the oracle's `Files()` builds and the outputs are
    /// the bytes it stored, so a wrong element order, a `true` where the pin
    /// writes `1`, a widened `double` where the pin writes a `Single`, a
    /// `MediaW`/`MediaH` swap or a dropped `<ParcelAccessList />` each moves a
    /// byte and turns this red. `no-land` is the parcel with no field set and
    /// `local` the one with every field set.
    #[test]
    fn a_land_data_body_matches_the_text_the_pin_wrote() {
        let doc = fixture("oar-parcels/parcels.json");
        let plain = options(&["save", "oar"]);
        let mut checked = 0;
        for (name, parcel) in written_parcels() {
            let expected = doc["files"][name]
                .as_str()
                .unwrap_or_else(|| panic!("the fixture holds no {name} file"));
            assert_same(
                &format!("landdata/{name}"),
                &land_data_body(&parcel, &plain),
                expected,
            );
            checked += 1;
        }
        assert_eq!(checked, 10, "the fixture's parcel files changed");
    }

    /// A parcel whose stored environment text the parser cannot read writes no
    /// `<Environment>` element. The pin reaches that answer once and not twice:
    /// its `Environment != null` guard at `LandDataSerializer.cs` 252, which the
    /// recorded `no-land` file above witnesses, the null having come from
    /// `FromOSDString` (`ViewerEnvironment.cs` 513–526) catching its own parse
    /// errors. The `try { } catch { }` at 254–259 is unreachable for every input
    /// and not merely for the ones the oracle builds, because `ToOSDString`
    /// (528–540) catches its own errors and returns `String.Empty` rather than
    /// throwing, so an unencodable environment would be written as an empty
    /// element. Ferroan's parcel holds the text and not the parsed value, so the
    /// parse is this side's and the text is the oracle's own `UnreadableEnvironment`
    /// constant — the one its `bad-environment` load case puts in a member.
    ///
    /// The first assertion is what keeps this from passing vacuously: a text the
    /// parser reads would write the element, and the second half is the same
    /// parcel with a text it reads, so the absence is the text's and not the
    /// writer's.
    #[test]
    fn a_parcel_environment_the_parser_cannot_read_writes_no_element() {
        let unreadable = concat!(
            "<llsd><map><key>env_version</key><integer>3</integer>",
            "<key>day_cycle</key><map><key>frames</key>",
            "<map><key>bad</key><integer>7</integer></map></map></map></llsd>",
        );
        assert!(
            ViewerEnvironment::from_osd_string(unreadable).is_none(),
            "the text parses, so this test would witness nothing"
        );
        let saved = |environment: Option<&str>, version: i32| {
            let mut parcel = land(
                "19",
                "Sky",
                id("a2"),
                Uuid::nil(),
                false,
                bits(64, |_, y| y == 20),
            );
            parcel.environment = environment.map(str::to_owned);
            parcel.environment_version = version;
            SaveParcel {
                land: parcel,
                bitmap: Arc::from(bits(64, |_, y| y == 20).into_boxed_slice()),
            }
        };
        let body = land_data_body(&saved(Some(unreadable), 3), &options(&["save", "oar"]));
        assert!(
            !body.contains("<Environment>"),
            "the body carries an element for an environment the parser cannot read"
        );
        let readable = "<llsd><map><key>env_version</key><integer>42</integer></map></llsd>";
        let body = land_data_body(&saved(Some(readable), 42), &options(&["save", "oar"]));
        assert!(
            body.contains("<Environment>"),
            "the same parcel with an environment the parser reads carries no element"
        );
    }

    // ------------------------------------------------------------- settings

    /// A `RegionSettings` at its C# initialisers, which is what the oracle's two
    /// new cases build: `new RegionSettings { RegionUUID = RegionId, TelehubObject = … }`
    /// sets nothing else, so `AllowDamage` is false (148), `AgentLimit` 40 (183),
    /// `ObjectBonus` 1.0 (190), `Maturity` 0 (197), the elevations 10 and 60
    /// (286–335), `WaterHeight` 20 (342), the raise and lower limits 100 and -100
    /// (349, 356), `UseEstateSun` true (363) and `Sandbox` false (370). The four
    /// terrain texture ids read back zero rather than their `DEFAULT_`
    /// constants because only the *setter* substitutes (230), and a constructed
    /// object never goes through it.
    fn default_settings(telehub: Uuid, spawns: &[(f32, f32, f32)]) -> RegionSettings {
        RegionSettings {
            region_id: id("222"),
            block_terraform: false,
            block_fly: false,
            allow_damage: false,
            restrict_pushing: false,
            allow_land_resell: true,
            allow_land_join_divide: true,
            block_show_in_search: false,
            agent_limit: 40,
            object_bonus: 1.0,
            maturity: 0,
            disable_scripts: false,
            disable_collisions: false,
            disable_physics: false,
            terrain_textures: [Uuid::nil(); 4],
            terrain_pbr: [Uuid::nil(); 4],
            terrain_start_heights: [10.0; 4],
            terrain_height_ranges: [60.0; 4],
            water_height: 20.0,
            terrain_raise_limit: 100.0,
            terrain_lower_limit: -100.0,
            use_estate_sun: true,
            sandbox: false,
            sun_vector: [0.0; 3],
            fixed_sun: false,
            sun_position: 0.0,
            covenant: Uuid::nil(),
            covenant_datetime: 0,
            map_tile_id: Uuid::nil(),
            telehub_object: telehub,
            parcel_tile_id: Uuid::nil(),
            god_block_search: false,
            casino: false,
            cache_id: None,
            loaded_creation_datetime: 0,
            loaded_creation_id: String::new(),
            spawn_points: spawns
                .iter()
                .map(|&(yaw, pitch, distance)| SpawnPoint {
                    yaw,
                    pitch,
                    distance,
                })
                .collect(),
        }
    }

    /// The `RegionSettings` the oracle's `serialize-round-trip` case builds: the
    /// initialisers above with eight fields set (`Program.cs` 249–261), `Sandbox`
    /// among them, and every other field left at its C# initialiser, which
    /// `read_any_row`'s defaults carry too.
    fn round_trip_settings(telehub: Uuid, spawns: &[(f32, f32, f32)]) -> RegionSettings {
        RegionSettings {
            allow_damage: true,
            agent_limit: 66,
            object_bonus: 2.25,
            maturity: 5,
            terrain_start_heights: [21.0, 10.0, 10.0, 10.0],
            terrain_height_ranges: [71.0, 60.0, 60.0, 60.0],
            water_height: 33.0,
            sandbox: true,
            ..default_settings(telehub, spawns)
        }
    }

    /// The pin's `RegionSettingsSerializer.Serialize` text, recorded by
    /// `tools/oar-settings-oracle`'s `serialize-round-trip` case as the
    /// `settings/round-trip.xml` member it then loaded at Pin10.
    ///
    /// Every element the writer can write is in it but one: `Sandbox` is set on
    /// the pin's object and the serializer never writes it, which is the
    /// absence this test also witnesses — the recorded text has no `<Sandbox>`
    /// element anywhere in it.
    #[test]
    fn a_settings_body_matches_the_text_the_pin_wrote() {
        let doc = fixture("oar-settings/load.json");
        let case = doc["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"].as_str() == Some("serialize-round-trip"))
            .expect("the fixture holds no serialize-round-trip case");
        let expected = case["members"][0]["text"]
            .as_str()
            .expect("the case holds no member text");

        let telehub = Uuid::parse_str("abcdef01-2345-6789-abcd-ef0123456789").unwrap();
        let settings = round_trip_settings(telehub, &[(5.0, 6.0, 7.0), (8.0, 9.0, 10.0)]);
        let environment =
            ViewerEnvironment::from_osd_string("<? llsd/notation ?>{'day_length':i14400}")
                .expect("the pin's environment parses");
        let estate = crate::estate_store::default_stored(1);
        assert!(estate.allow_direct_teleport);
        assert!(!estate.allow_environment_override);

        let body = settings_body(&settings, Some(&environment), &estate);
        assert_same("settings/round-trip.xml", &body, expected);
        assert!(
            !body.contains("Sandbox"),
            "the pin never writes RegionSettings.Sandbox"
        );
    }

    /// A region with no telehub object writes `<Telehub />` and no spawn
    /// points, and one with no stored environment writes no `<Environment>`
    /// element at all. Both branches are the pin's own guards and neither is
    /// reachable from the recorded case above, so both are pinned here against
    /// the same writer: the shape is the one `ArchiveWriteRequest.Save`'s input
    /// produces for a region `Scene.Init` left alone.
    #[test]
    fn a_bare_region_settings_body_omits_the_telehub_children_and_the_environment() {
        let settings = round_trip_settings(Uuid::nil(), &[(1.0, 2.0, 3.0)]);
        let estate = crate::estate_store::default_stored(1);
        let body = settings_body(&settings, None, &estate);
        assert!(
            body.contains("  <Telehub />\n"),
            "a zero telehub object writes the empty element: {body}"
        );
        assert!(
            !body.contains("SpawnPoint"),
            "the spawn points sit inside the guard: {body}"
        );
        assert!(
            !body.contains("<Environment>"),
            "a null region environment writes no element: {body}"
        );
        // The document still opens and closes the same way, and ends without a
        // line feed, which is the one spelling both formatting modes share.
        assert!(body.starts_with("<?xml version=\"1.0\" encoding=\"utf-16\"?>\n<RegionSettings>"));
        assert!(body.ends_with("</RegionSettings>"));
    }

    /// The thirteen booleans [`settings_body`] writes that a case can move, in
    /// its own order: ten in `<General>`, `UseEstateSun` in `<Terrain>` and the
    /// estate's two in `<Estate>`, which the serializer reads off the estate
    /// object at 352-353 and from nowhere else.
    ///
    /// `FixedSun` is the fourteenth boolean the writer emits and is absent here
    /// on purpose. The pin's `RegionSettings.cs` 397-401 is `get { return false; }
    /// set { }`, so the property is inert: no case can move it and the recorded
    /// text reads `<FixedSun>False</FixedSun>` down all four.
    /// `SunPosition` at 403-407 is inert the same way, and
    /// [`settings_body`] writes both from the struct it is given. The
    /// oracle assigns `rs.SunPosition = 2.75` and leaves `FixedSun`
    /// unassigned; the empty setter swallows the first, so the object
    /// answers `false` and `0` whatever a caller hands over, and the
    /// four cases read those two elements the same down all four.
    /// `SunVector` at 377-381 is a third inert property but not a third
    /// element: `<Terrain>` writes six at 327-332, the reader takes back
    /// the same three sun elements at 194-201, and neither names
    /// `SunVector`, so it is not part of the member and no value exists
    /// for the writer to emit. The divergence the two do leave for a
    /// caller that hands over a loaded struct is recorded in
    /// `docs/found/Q681.md`.
    #[derive(Clone, Copy)]
    struct DistinctFlags {
        allow_damage: bool,
        allow_land_resell: bool,
        allow_land_join_divide: bool,
        block_fly: bool,
        block_land_show_in_search: bool,
        block_terraform: bool,
        disable_collisions: bool,
        disable_physics: bool,
        disable_scripts: bool,
        restrict_pushing: bool,
        use_estate_sun: bool,
        allow_direct_teleport: bool,
        allow_environment_override: bool,
    }

    /// The four `serialize-distinct-*` cases the oracle records, each with the
    /// column of thirteen booleans it carries. The columns are `0001` through
    /// `1101` — thirteen of the fourteen four-bit patterns that are not constant,
    /// `1110` left over — read left to right one bit per case, so each boolean is
    /// true in some case and false in some, which is what a writer putting a
    /// constant in it loses, and no two share a column, which is what a writer
    /// reading its neighbour's field loses. Two cases cannot do both: a column
    /// would be two bits wide, there are four two-bit patterns and thirteen
    /// booleans do not fit in four.
    const DISTINCT_CASES: [(&str, DistinctFlags); 4] = [
        (
            "serialize-distinct-a",
            DistinctFlags {
                allow_damage: false,
                allow_land_resell: false,
                allow_land_join_divide: false,
                block_fly: false,
                block_land_show_in_search: false,
                block_terraform: false,
                disable_collisions: false,
                disable_physics: true,
                disable_scripts: true,
                restrict_pushing: true,
                use_estate_sun: true,
                allow_direct_teleport: true,
                allow_environment_override: true,
            },
        ),
        (
            "serialize-distinct-b",
            DistinctFlags {
                allow_damage: false,
                allow_land_resell: false,
                allow_land_join_divide: false,
                block_fly: true,
                block_land_show_in_search: true,
                block_terraform: true,
                disable_collisions: true,
                disable_physics: false,
                disable_scripts: false,
                restrict_pushing: false,
                use_estate_sun: false,
                allow_direct_teleport: true,
                allow_environment_override: true,
            },
        ),
        (
            "serialize-distinct-c",
            DistinctFlags {
                allow_damage: false,
                allow_land_resell: true,
                allow_land_join_divide: true,
                block_fly: false,
                block_land_show_in_search: false,
                block_terraform: true,
                disable_collisions: true,
                disable_physics: false,
                disable_scripts: false,
                restrict_pushing: true,
                use_estate_sun: true,
                allow_direct_teleport: false,
                allow_environment_override: false,
            },
        ),
        (
            "serialize-distinct-d",
            DistinctFlags {
                allow_damage: true,
                allow_land_resell: false,
                allow_land_join_divide: true,
                block_fly: false,
                block_land_show_in_search: true,
                block_terraform: false,
                disable_collisions: true,
                disable_physics: false,
                disable_scripts: true,
                restrict_pushing: false,
                use_estate_sun: true,
                allow_direct_teleport: false,
                allow_environment_override: true,
            },
        ),
    ];

    /// The `RegionSettings` the oracle's four `serialize-distinct-*` cases build:
    /// `WithDistinctFields` for every field that is not one of the thirteen and
    /// the case's own row for those. Every value here is one no constructor
    /// default and no other recorded writer case holds, the eight ids being
    /// eight and not four pairs, the eight corners eight and not four pairs, and
    /// the two limits differing from each other and from the defaults.
    fn distinct_settings(flags: &DistinctFlags, spawns: &[(f32, f32, f32)]) -> RegionSettings {
        RegionSettings {
            allow_damage: flags.allow_damage,
            allow_land_resell: flags.allow_land_resell,
            allow_land_join_divide: flags.allow_land_join_divide,
            block_fly: flags.block_fly,
            block_show_in_search: flags.block_land_show_in_search,
            block_terraform: flags.block_terraform,
            disable_collisions: flags.disable_collisions,
            disable_physics: flags.disable_physics,
            disable_scripts: flags.disable_scripts,
            restrict_pushing: flags.restrict_pushing,
            use_estate_sun: flags.use_estate_sun,
            // The pin's `FixedSun` is inert (`RegionSettings.cs` 397-401) and
            // `SunPosition` is inert at 403-407, so the object a case builds
            // answers `false` and `0.0` whatever it was assigned and the
            // serializer writes those two elements down all four cases. See
            // `DistinctFlags` for what that leaves open for a caller.
            fixed_sun: false,
            sun_position: 0.0,
            agent_limit: 77,
            object_bonus: 3.5,
            maturity: 2,
            terrain_textures: [
                Uuid::parse_str("00000000-0000-0000-0000-000000000f01").unwrap(),
                Uuid::parse_str("00000000-0000-0000-0000-000000000f02").unwrap(),
                Uuid::parse_str("00000000-0000-0000-0000-000000000f03").unwrap(),
                Uuid::parse_str("00000000-0000-0000-0000-000000000f04").unwrap(),
            ],
            terrain_pbr: [
                Uuid::parse_str("00000000-0000-0000-0000-000000000f05").unwrap(),
                Uuid::parse_str("00000000-0000-0000-0000-000000000f06").unwrap(),
                Uuid::parse_str("00000000-0000-0000-0000-000000000f07").unwrap(),
                Uuid::parse_str("00000000-0000-0000-0000-000000000f08").unwrap(),
            ],
            terrain_start_heights: [21.0, 22.0, 23.0, 24.0],
            terrain_height_ranges: [71.0, 72.0, 73.0, 74.0],
            water_height: 44.0,
            terrain_raise_limit: 137.5,
            terrain_lower_limit: -142.25,
            sandbox: true,
            ..default_settings(
                Uuid::parse_str("abcdef01-2345-6789-abcd-ef0123456789").unwrap(),
                spawns,
            )
        }
    }

    /// The pin's `RegionSettingsSerializer.Serialize` text for all four cases
    /// above, each compared byte for byte with the member the oracle then loaded.
    ///
    /// [`a_settings_body_matches_the_text_the_pin_wrote`] compares one case, and
    /// measured over the three cases recorded before these four, ten of the
    /// thirteen movable booleans sit at one value throughout — `AllowLandResell`,
    /// `AllowLandJoinDivide` and `UseEstateSun` true and the other seven false —
    /// all eight ids are zero, the NW, SE and NE corners are 10 low and 60 high,
    /// and `TerrainRaiseLimit` and `TerrainLowerLimit` are 100 and -100. A writer
    /// that put a constant in any of them, wrote `BlockFly` from
    /// `disable_physics`, wrote `Texture1`-`4` from the PBR ids in reverse,
    /// swapped `ElevationLowNW` and `ElevationLowSE` or wrote `ElevationHighNE`
    /// from the NW corner answered those cases as well as this one, and would
    /// lose or swap an operator's region settings on save and reload with a green
    /// build. `Sandbox` is set on all four and the serializer never writes it, so
    /// the absence is asserted here too.
    ///
    /// `FixedSun` and `SunPosition` are not among the thirteen and their reading
    /// one value down all four cases is not a gap in the design: both are inert
    /// at the pin (`RegionSettings.cs` 397-401 and 403-407), so the serializer
    /// writes the constant whatever a case assigns and a writer that puts `False`
    /// and `0` in them answers all four and is right to.
    #[test]
    fn a_settings_body_matches_the_text_the_pin_wrote_for_every_distinct_case() {
        let doc = fixture("oar-settings/load.json");
        let cases = doc["cases"].as_array().unwrap();
        let environment =
            ViewerEnvironment::from_osd_string("<? llsd/notation ?>{'day_length':i14400}")
                .expect("the pin's environment parses");
        let mut checked = 0;
        for (name, flags) in DISTINCT_CASES {
            let case = cases
                .iter()
                .find(|case| case["name"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("the fixture holds no {name} case"));
            let expected = case["members"][0]["text"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: the case holds no member text"));

            let settings = distinct_settings(&flags, &[(11.0, 12.0, 13.0), (14.0, 15.0, 16.0)]);
            let mut estate = crate::estate_store::default_stored(1);
            estate.allow_direct_teleport = flags.allow_direct_teleport;
            estate.allow_environment_override = flags.allow_environment_override;

            let body = settings_body(&settings, Some(&environment), &estate);
            assert_same(name, &body, expected);
            assert!(
                !body.contains("Sandbox"),
                "{name}: the pin never writes RegionSettings.Sandbox"
            );
            checked += 1;
        }
        assert_eq!(checked, 4, "the fixture's distinct writer cases changed");
    }

    // ------------------------------------------------------------- numbers

    /// The four spellings a body carries that this crate's own readers never
    /// produce: a `Single` that is not a `double`, the two boolean cases, the
    /// signed-byte wrap and the vector's angle brackets.
    #[test]
    fn the_number_and_boolean_spellings_are_the_pins() {
        assert_eq!(single_text(0.1), "0.1");
        assert_eq!(single_text(1.5), "1.5");
        assert_eq!(single_text(20.25), "20.25");
        assert_eq!(single_text(1e-7), "1E-07");
        assert_eq!(single_text(1e9), "1E+09");
        assert_eq!(single_text(-0.0), "-0");
        assert_eq!(single_text(f32::NAN), "NaN");
        assert_eq!(single_text(f32::INFINITY), "∞");
        assert_eq!(single_text(f32::NEG_INFINITY), "-∞");
        assert_eq!(double_text(2.25), "2.25");
        assert_eq!(double_text(33.0), "33");
        assert_eq!(double_text(0.0), "0");
        assert_eq!(double_text(-0.0), "-0");
        assert_eq!(double_text(f64::NAN), "NaN");
        assert_eq!(double_text(f64::INFINITY), "∞");
        assert_eq!(bool_text(true), "True");
        assert_eq!(bool_text(false), "False");
        assert_eq!(one_zero(true), "1");
        assert_eq!(one_zero(false), "0");
        // `Convert.ToString((sbyte)200)` wraps where the cast wraps.
        assert_eq!(sbyte_text(200), "-56");
        assert_eq!(sbyte_text(-1), "-1");
        assert_eq!(sbyte_text(127), "127");
        assert_eq!(vector3_text([10.5, 20.25, 30.0]), "<10.5, 20.25, 30>");
    }

    /// The escaping the two members share with the object XML, over the
    /// characters the brief names: markup, and characters outside ASCII.
    #[test]
    fn escaping_covers_markup_and_characters_outside_ascii() {
        let mut out = String::new();
        escape("a & b < c > d \"e\" 'f'", &mut out);
        assert_eq!(out, "a &amp; b &lt; c &gt; d \"e\" 'f'");
        out.clear();
        escape("café 漢字 \u{1f600}", &mut out);
        assert_eq!(out, "café 漢字 \u{1f600}");
        out.clear();
        escape("line\nbreak\ttab", &mut out);
        assert_eq!(out, "line\nbreak\ttab");
    }

    // --------------------------------------------------- the writer's options

    /// The parcels `Writers()` in `tools/oar-parcels-oracle/Program.cs` builds,
    /// each with the console line whose dictionary it was written under. The two
    /// `publish` lines are the shapes `save oar --publish` and
    /// `save oar --publish-` leave in the delegate dictionary, the plain line is
    /// the one every case in the `files` block ran under, and the three
    /// `booleans-*` lines are that plain dictionary over three parcels differing
    /// in nothing but the five booleans [`land_data_body`] writes.
    fn writer_cases() -> Vec<(&'static str, Vec<&'static str>, SaveParcel)> {
        let published_bitmap = bits(64, |x, y| x < 32 && y < 32);
        let mut published = land(
            "3a",
            "Publish",
            id("a1"),
            id("f1"),
            true,
            published_bitmap.clone(),
        );
        published.access = vec![entry(id("a2"), 1)];
        published.description = "published <parcel> & \"field\"".to_owned();

        let mut marked = land(
            "3b",
            "West & field <b>\"q\" 's'",
            id("a1"),
            id("f1"),
            false,
            bits(64, |_, y| y < 32),
        );
        marked.description = "a < parcel > & \"b\"".to_owned();
        marked.media_url = "http://media.example/a?x=1&y=2".to_owned();
        marked.music_url = Arc::from("http://music.example/<m>");
        marked.media_type = "text/html&more".to_owned();

        let mut wide = land(
            "3c",
            "Ünïcøde 漢字 \u{1f600} café",
            id("a1"),
            id("f1"),
            false,
            bits(64, |x, y| x == y),
        );
        wide.description = "café à la 漢字".to_owned();
        wide.media_description = "\u{201c}quoted\u{201d} émoticon \u{1f600}".to_owned();

        let mut controlled = land(
            "3d",
            "ctl\u{0}\u{7}\u{8}\u{b}\u{c}\u{1f}",
            id("a1"),
            id("f1"),
            false,
            bits(64, |_, y| y == 1),
        );
        controlled.description =
            "\u{7f}\u{85}\u{ad}\u{2028}\u{2029}\u{feff}\u{fffe}\u{ffff}e9 done".to_owned();

        let parcel_of = |bitmap: Vec<u8>, land: Parcel| SaveParcel {
            bitmap: Arc::from(bitmap.into_boxed_slice()),
            land,
        };
        // The five booleans `land_data_body` writes, the oracle's three
        // `booleans-*` cases in the order and with the values its column table
        // gives. Everything else in the three is the same and `media_auto_scale`
        // is at `LandData`'s own default of 0 in all of them, so the only
        // elements that move between them are these five.
        let boolean_case = |tail: &str,
                            name: &str,
                            media_loop: bool,
                            obscure_media: bool,
                            see_avs: bool,
                            any_av_sounds: bool,
                            group_av_sounds: bool| {
            let mut parcel = land(
                tail,
                name,
                id("a1"),
                id("f1"),
                false,
                bits(64, |_, y| y < 16),
            );
            parcel.media_loop = media_loop;
            parcel.obscure_media = obscure_media;
            parcel.see_avs = see_avs;
            parcel.any_av_sounds = any_av_sounds;
            parcel.group_av_sounds = group_av_sounds;
            parcel
        };
        vec![
            (
                "wipe-owners-false",
                vec!["save", "oar", "--publish-"],
                parcel_of(published_bitmap.clone(), published.clone()),
            ),
            (
                "wipe-owners-true",
                vec!["save", "oar", "--publish"],
                parcel_of(published_bitmap, published),
            ),
            (
                "markup",
                vec!["save", "oar"],
                parcel_of(bits(64, |_, y| y < 32), marked),
            ),
            (
                "non-ascii",
                vec!["save", "oar"],
                parcel_of(bits(64, |x, y| x == y), wide),
            ),
            (
                "controls",
                vec!["save", "oar"],
                parcel_of(bits(64, |_, y| y == 1), controlled),
            ),
            (
                "booleans-a",
                vec!["save", "oar"],
                parcel_of(
                    bits(64, |_, y| y < 16),
                    boolean_case("3e", "Booleans a", false, false, false, true, true),
                ),
            ),
            (
                "booleans-b",
                vec!["save", "oar"],
                parcel_of(
                    bits(64, |_, y| y < 16),
                    boolean_case("3f", "Booleans b", false, true, true, false, false),
                ),
            ),
            (
                "booleans-c",
                vec!["save", "oar"],
                parcel_of(
                    bits(64, |_, y| y < 16),
                    boolean_case("40", "Booleans c", true, false, true, false, true),
                ),
            ),
        ]
    }

    /// The eight writer cases the `files` block cannot reach, each compared with
    /// the text the pin's `LandDataSerializer.Serialize` returned for the option
    /// dictionary recorded beside it.
    ///
    /// Four things are witnessed here that the ten above are not. The two
    /// `publish` lines come out equal, because the serializer asks
    /// `ContainsKey("wipe-owners")` at 200, 203 and 225 and reads the value
    /// nowhere — a writer that branched on the value would still pass the ten.
    /// The markup and the non-ASCII names carry `&`, `<`, `>`, quotes, the
    /// combining-free accented run, CJK, an emoji and the two curly quotes, and
    /// the recorded text shows which of them the writer escapes and which it
    /// passes through raw. The control case carries the six ranges and the two
    /// non-characters written as `&#xNN;` beside the DEL, U+0085, U+00AD, U+2028,
    /// U+2029 and U+FEFF written raw, which is the rule
    /// [`escape`] carries and this module reuses. The three `booleans-*` cases
    /// are the fourth. `MediaLoop` and `ObscureMOAP` (`LandDataSerializer.cs`
    /// 222-223) are `Boolean.ToString()`, `True` and `False`, and `SeeAVs`,
    /// `AnyAVSnds` and `GrpAVSnds` (248-250) are `1` and `0`, and nothing
    /// recorded before these three separates a pair.
    /// Measured over the fixture as it stood before these three: in the sixteen
    /// `files` entries the serializer wrote and in all five writer cases then
    /// recorded, `MediaLoop` equals `ObscureMOAP` and `SeeAVs` equals
    /// `AnyAVSnds`, `True` and `0` in the seven that carry the `local` parcel's
    /// name and `GlobalID`, and `False` and `1` in the other nine. Those seven
    /// are the oracle's own `local` parcel and the six entries that carry the
    /// same `GlobalID`, and its `local.MediaLoop` with `local.ObscureMedia` at
    /// `tools/oar-parcels-oracle/Program.cs` 93-94 set the first pair and its
    /// `local.SeeAVs` with `local.AnyAVSounds` at 102-103 the second.
    /// `GrpAVSnds` is `1` in all sixteen and in all five writer cases, because
    /// the `LandData()` constructor at `LandData.cs` 746-755 sets it and no case
    /// assigns it again. The two entries left out are not serializer output:
    /// `not-landdata` is a `<Land>` and `hand` is written by hand at 111-117,
    /// carrying `SeeAVs` as `true` and none of the other four.
    /// So a writer that read `obscure_media` for `MediaLoop`, `any_av_sounds` for
    /// `SeeAVs` or a constant `1` for `GrpAVSnds` answered all of them, which is
    /// the three changes the review made to `land_data_body` and the suite stayed
    /// green under. The three now carry columns of their own over the five —
    /// `MediaLoop` `001`, `ObscureMOAP` `010`, `SeeAVs` `011`, `AnyAVSnds`
    /// `100` and `GrpAVSnds` `101`, each named for the element 222-223 and
    /// 248-250 write and not for the `LandData` property at 96-98, 135 and 167
    /// it reads — so the first pair differs in two of the three cases, the
    /// second in all three, and `GrpAVSnds` is `0` in one.
    #[test]
    fn a_writers_body_matches_the_text_the_pin_wrote_under_its_options() {
        let doc = fixture("oar-parcels/parcels.json");
        let mut checked = 0;
        for (name, line, parcel) in writer_cases() {
            let recorded = &doc["writers"][name];
            let expected = recorded["text"]
                .as_str()
                .unwrap_or_else(|| panic!("the fixture holds no {name} writer text"));
            let options = match crate::oar::save_console::parse_save_oar(&line) {
                SaveOarParse::Ready(options) => options,
                other => panic!("the line did not parse: {other:?}"),
            };
            // The dictionary the oracle handed the serializer, recorded beside the
            // text, against the one the console line leaves.
            let recorded_options = recorded["options"]
                .as_object()
                .unwrap_or_else(|| panic!("{name}: the fixture holds no options object"));
            let keys: Vec<&str> = recorded_options.keys().map(String::as_str).collect();
            assert_eq!(
                keys,
                if options.wipe_owners.is_some() {
                    vec!["wipe-owners"]
                } else {
                    Vec::new()
                },
                "{name}: the recorded dictionary and the console line disagree"
            );
            if let Some(value) = recorded_options.get("wipe-owners").and_then(|v| v.as_str()) {
                assert_eq!(
                    value,
                    if options.wipe_owners == Some(true) {
                        "true"
                    } else {
                        "false"
                    },
                    "{name}: the recorded value and the console line disagree"
                );
            }
            assert_same(
                &format!("landdata/{name}"),
                &land_data_body(&parcel, &options),
                expected,
            );
            checked += 1;
        }
        assert_eq!(checked, 8, "the fixture's writer cases changed");

        // The pin's own two texts, equal to each other: the value beside the key
        // is read nowhere. `--publish-` leaves the key present with `false` beside
        // it and still writes the zero ids, which is the half of the rule that no
        // single text witnesses on its own.
        let wiped = doc["writers"]["wipe-owners-true"]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(
            doc["writers"]["wipe-owners-false"]["text"],
            wiped.as_str(),
            "the pin reads the key's presence and not its value"
        );
        // The wipe reaches all three of the ids it is documented to reach, leaving
        // the owner id, the group id and the group flag zeroed.
        assert!(wiped.contains("<OwnerID>00000000-0000-0000-0000-000000000000</OwnerID>"));
        assert!(wiped.contains("<GroupID>00000000-0000-0000-0000-000000000000</GroupID>"));
        assert!(wiped.contains("<IsGroupOwned>False</IsGroupOwned>"));
        // The contrast is the fixture's `group-owned` file, a group-owned parcel
        // the oracle's `Xml` helper writes under an empty dictionary (`Program.cs`
        // 64) and so keeps all three of its own ids. It is what makes the three
        // above the wipe's and not the parcel's.
        let kept = doc["files"]["group-owned"]
            .as_str()
            .unwrap_or_else(|| panic!("the fixture holds no group-owned file"))
            .to_owned();
        assert!(kept.contains("<OwnerID>00000000-0000-4000-8000-0000000000b2</OwnerID>"));
        assert!(kept.contains("<GroupID>00000000-0000-4000-8000-0000000000f1</GroupID>"));
        assert!(kept.contains("<IsGroupOwned>True</IsGroupOwned>"));
    }

    /// The two settings writer branches the round trip above cannot reach, each
    /// compared with the text the pin's `RegionSettingsSerializer.Serialize`
    /// returned and which the same oracle then loaded through
    /// `HandleLoadOarConsoleCommand`, so the recording is of the writer's output
    /// and of what the pin made of it.
    ///
    /// `serialize-bare-telehub` is a zero telehub object with a spawn point the
    /// guard at `RegionSettingsSerializer.cs` 336 hides, no environment and
    /// `new EstateSettings()`'s own defaults. `serialize-estate-false` is a
    /// telehub with one spawn point, an environment of a different day length, and
    /// an estate whose two flags are the other way round from their initialisers
    /// (148 and 242) — the pair a writer that hardcoded `True` and `False` would
    /// still answer correctly on `serialize-round-trip` and on
    /// `serialize-bare-telehub` alone, whose estates are exactly those two
    /// initialisers, the serializer taking them off the estate object and from
    /// nowhere else at 352–353.
    ///
    /// Neither case sets anything else, so both are [`default_settings`] and not
    /// [`round_trip_settings`]: the eight fields the round trip deviates on are
    /// the eight this pair leaves alone.
    #[test]
    fn the_bare_telehub_and_the_second_estate_match_the_text_the_pin_wrote() {
        let doc = fixture("oar-settings/load.json");
        let member_text = |name: &str| {
            let case = doc["cases"]
                .as_array()
                .unwrap()
                .iter()
                .find(|case| case["name"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("the fixture holds no {name} case"));
            let text = case["members"][0]["text"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: the case holds no member text"));
            (
                case["members"][0]["path"].as_str().unwrap().to_owned(),
                text.to_owned(),
            )
        };

        let (bare_path, bare_expected) = member_text("serialize-bare-telehub");
        assert_eq!(bare_path, "settings/bare-telehub.xml");
        let estate = crate::estate_store::default_stored(1);
        assert!(estate.allow_direct_teleport);
        assert!(!estate.allow_environment_override);
        let bare = default_settings(Uuid::nil(), &[(1.0, 2.0, 3.0)]);
        assert_same(
            "settings/bare-telehub.xml",
            &settings_body(&bare, None, &estate),
            &bare_expected,
        );
        assert!(bare_expected.contains("  <Telehub />\n"));
        assert!(!bare_expected.contains("SpawnPoint"));
        assert!(!bare_expected.contains("<Environment>"));
        assert!(
            bare_expected
                .contains("  <Estate>\n    <AllowDirectTeleport>True</AllowDirectTeleport>\n")
        );
        assert!(
            bare_expected
                .contains("    <AllowEnvironmentOverride>False</AllowEnvironmentOverride>\n")
        );

        let (other_path, other_expected) = member_text("serialize-estate-false");
        assert_eq!(other_path, "settings/estate-false.xml");
        let telehub = Uuid::parse_str("abcdef01-2345-6789-abcd-ef0123456789").unwrap();
        let other = default_settings(telehub, &[(4.0, 5.0, 6.0)]);
        let environment =
            ViewerEnvironment::from_osd_string("<? llsd/notation ?>{'day_length':i28800}")
                .expect("the pin's environment parses");
        let flipping = crate::estate_store::StoredEstate {
            allow_direct_teleport: false,
            allow_environment_override: true,
            ..crate::estate_store::default_stored(1)
        };
        assert_same(
            "settings/estate-false.xml",
            &settings_body(&other, Some(&environment), &flipping),
            &other_expected,
        );
        assert!(other_expected.contains("  <Environment>\n"));
        assert!(other_expected.contains("<SpawnPoint>4,5,6</SpawnPoint>"));
    }

    // ------------------------------------------------------------- the archive

    /// The members the archive holds, read out of the gzip container and the tar
    /// headers the writer produced. This is the container and not this crate's
    /// archive reader: the witness a member is compared against below is the
    /// pin's recorded text, and a reader of our own would put the round trip
    /// where the recording belongs.
    fn tar_members(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
        let mut raw = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::MultiGzDecoder::new(archive), &mut raw)
            .expect("inflate the archive");
        let mut out = Vec::new();
        let mut at = 0;
        while at + 512 <= raw.len() {
            let header = &raw[at..at + 512];
            if header.iter().all(|byte| *byte == 0) {
                break;
            }
            let name = std::str::from_utf8(&header[..100])
                .expect("a member name")
                .trim_end_matches('\0')
                .to_owned();
            // The writer leaves a NUL at 135 behind the eleven octal digits,
            // which `str::trim` does not take off.
            let field = std::str::from_utf8(&header[124..136]).expect("a size field");
            let size = u32::from_str_radix(field.trim_end_matches('\0').trim_end(), 8)
                .expect("an octal size");
            let end = at + 512 + size as usize;
            let body = raw
                .get(at + 512..end)
                .unwrap_or_else(|| panic!("{}: the stream ends inside the member", name))
                .to_vec();
            out.push((name, body));
            at += 512 + (size as usize).div_ceil(512) * 512;
        }
        out
    }

    /// One region, two parcels and all three body kinds this row and its
    /// neighbours write, through [`save_oar_to_file`]: the archive's
    /// `settings/` member and both `landdata/` members are compared with the
    /// pin's recorded text, byte for byte, out of the container.
    ///
    /// The picture is the one [`written_parcels`] and [`round_trip_settings`]
    /// already build, and the three expectations below are the pin's own
    /// recorded texts and not what this crate's writers answer: the closure
    /// hands the writers' bytes to the archive, the archive is read back out of
    /// its container, and each member is compared with the pin. So the bodies
    /// are witnessed twice over, here out of the container and in the two
    /// comparisons above at the body, and what this test adds is that
    /// [`crate::oar::member_plan`] names the members in the pin's order and that
    /// the writer charges and writes what the closure answered. The bodies the
    /// plan names and this closure does not answer — the terrain and the object
    /// members, which P5.64 owns — come back `None` and are skipped, which is
    /// Q676's rule.
    #[test]
    fn a_save_writes_the_settings_and_landdata_members_the_pin_wrote() {
        let parcels = written_parcels();
        let (first_name, first) = parcels[0].clone();
        let (second_name, second) = parcels[1].clone();
        assert_eq!(first_name, "local");
        assert_eq!(second_name, "stranger");

        let telehub = Uuid::parse_str("abcdef01-2345-6789-abcd-ef0123456789").unwrap();
        let settings = round_trip_settings(telehub, &[(5.0, 6.0, 7.0), (8.0, 9.0, 10.0)]);
        let environment =
            ViewerEnvironment::from_osd_string("<? llsd/notation ?>{'day_length':i14400}")
                .expect("the pin's environment parses");
        let estate = crate::estate_store::default_stored(1);
        let written_settings = settings_body(&settings, Some(&environment), &estate);
        let written_first = land_data_body(&first, &options(&["save", "oar"]));
        let written_second = land_data_body(&second, &options(&["save", "oar"]));
        let expected_settings = pin_settings_text();
        let expected_first = pin_file_text(first_name);
        let expected_second = pin_file_text(second_name);

        let region = SaveRegion {
            id: id("681"),
            name: "P5.66".to_owned(),
            loc_x: 100,
            loc_y: 200,
            size_x: 256,
            size_y: 256,
            parcels: vec![first.land.id, second.land.id],
            objects: Vec::new(),
        };
        let dir = ferroan_testkit::TempDir::new("ferroan-oar-p566");
        let archive = dir.path().join("region.oar");
        let report = save_oar_to_file(
            archive.to_str().expect("a path"),
            &options(&["save", "oar", "--noassets"]),
            std::slice::from_ref(&region),
            1_700_000_000,
            &[],
            |member| {
                let body: Option<Vec<u8>> = match member.kind {
                    MemberKind::Settings => Some(written_settings.clone().into_bytes()),
                    MemberKind::LandData => {
                        let tail = member
                            .path
                            .rsplit('/')
                            .next()
                            .expect("a member path")
                            .trim_end_matches(".xml");
                        let parcel = if tail == first.land.id.to_string() {
                            &written_first
                        } else if tail == second.land.id.to_string() {
                            &written_second
                        } else {
                            panic!(
                                "{}: a parcel member for no parcel in the region",
                                member.path
                            );
                        };
                        Some(parcel.clone().into_bytes())
                    }
                    MemberKind::Terrain
                    | MemberKind::Object
                    | MemberKind::Asset
                    | MemberKind::Control => None,
                };
                body
            },
        )
        .expect("the save");

        let first_path = format!("landdata/{}.xml", first.land.id);
        let second_path = format!("landdata/{}.xml", second.land.id);
        let planned: Vec<&str> = report.plan.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(
            planned,
            vec![
                "archive.xml",
                "settings/P5.66.xml",
                &first_path,
                &second_path,
                "terrains/P5.66.r32",
            ],
            "the plan names the members in the pin's order"
        );
        let written: Vec<&str> = report.written.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(
            written,
            vec![
                "archive.xml",
                "settings/P5.66.xml",
                &first_path,
                &second_path
            ],
            "the two members P5.64 owns are skipped when the closure answers None"
        );

        let bytes = std::fs::read(&archive).expect("read the archive");
        let members = tar_members(&bytes);
        let names: Vec<&str> = members.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "archive.xml",
                "settings/P5.66.xml",
                &first_path,
                &second_path
            ],
            "the archive holds the written members in the plan's order"
        );
        let body_of = |path: &str| {
            members
                .iter()
                .find(|(name, _)| name == path)
                .unwrap_or_else(|| panic!("no {path} member"))
                .1
                .clone()
        };
        let settings_written = String::from_utf8(body_of("settings/P5.66.xml")).expect("utf-8");
        assert_same("settings/P5.66.xml", &settings_written, &expected_settings);
        let first_written = String::from_utf8(body_of(&first_path)).expect("utf-8");
        assert_same(&first_path, &first_written, &expected_first);
        let second_written = String::from_utf8(body_of(&second_path)).expect("utf-8");
        assert_same(&second_path, &second_written, &expected_second);
    }
}
