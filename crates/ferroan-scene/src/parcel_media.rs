/*
 * Copyright (c) Contributors, http://opensimulator.org/
 * See CONTRIBUTORS.TXT for a full list of copyright holders.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *     * Redistributions of source code must retain the above copyright
 *       notice, this list of conditions and the following disclaimer.
 *     * Redistributions in binary form must reproduce the above copyright
 *       notice, this list of conditions and the following disclaimer in the
 *       documentation and/or other materials provided with the distribution.
 *     * Neither the name of the OpenSimulator Project nor the
 *       names of its contributors may be used to endorse or promote products
 *       derived from this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
 * EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
 * DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

/*
 * Copyright (c) 2006-2016, openmetaverse.co
 * All rights reserved.
 *
 * - Redistribution and use in source and binary forms, with or without
 *   modification, are permitted provided that the following conditions are met:
 *
 * - Redistributions of source code must retain the above copyright notice, this
 *   list of conditions and the following disclaimer.
 * - Neither the name of the openmetaverse.co nor the names
 *   of its contributors may be used to endorse or promote products derived from
 *   this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
 * AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
 * IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
 * ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
 * LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
 * CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
 * SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
 * INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
 * CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
 * ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
 * POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendParcelMediaCommand 13071-13079, SendParcelMediaUpdate
//      13081-13097, and the #region Media Parcel Members 13069-13099)
//   Source/OpenSim.Framework/ParcelMediaCommandEnum.cs (30-45)
//   Source/OpenSim.Framework/Util.cs (StringToBytes256 2880-2883)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenMetaverse.Types/UtilsConversions.cs (StringToBytes 1976-2001)
//   at OpenSim-NGC/libopenmetaverse
//    a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The bytes each packet carries are measured, not read off the source: the
// rows of fixtures/parcel-media run the pin's own LLClientView send path and
// its own packet classes and record the datagrams, and docs/found/Q661.md
// records every departure this port makes from them.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The two parcel media packets: [`parcel_media_update`], the `ParcelMediaUpdate`
//! (420) a viewer on a parcel gets when its media changes, and
//! [`parcel_media_command`], the `ParcelMediaCommandMessage` (419) that carries
//! a play, pause, stop or seek command.
//!
//! Both are [`LLClientView.SendParcelMediaUpdate` and
//! `SendParcelMediaCommand`](https://github.com/OpenSim-NGC/OpenSim-Tranquillity)
//! at Pin10 `7dbaf74dd6` (`LLClientView.cs` 13071-13097), which fill one
//! generated packet each and write it with `OutPacket` on the
//! `ThrottleOutPacketType.Task` category. The template marks both `Unencoded`
//! (`message_template.msg` 8978 and 8991), so Ferroan's circuit carries them
//! reliable and plain like the other task packets.
//!
//! The update's eight fields are the arguments the pin's method takes
//! (13081-13083), not the parcel: `llParcelMediaCommandList` (`LSL_Api.cs`
//! 14225-14262) writes some of them onto the land and passes others straight
//! through, so the two shapes differ and the builder takes what it is given.
//! [`ParcelMediaUpdateArgs::from_parcel`] reads the eight the stored parcel
//! carries, which is the shape the pin's own `landData` branch uses for the
//! URL, the texture and the autoscale.
//!
//! # What sends these
//!
//! Nothing in the region sends them yet. The pin's only production caller is
//! `llParcelMediaCommandList` (`LSL_Api.cs` 14021-14287), whose four call
//! sites are 14242, 14255, 14275 and 14282, and P5.71 leaves that script call
//! on the stage-2 plan: Q491 (P4.G10.5) is `BLOCKED (waits on P5.71 (Q661))`
//! in `WORK_QUEUE.md`, and its own live line is "the bot receives
//! `ParcelMediaCommandMessage` and `ParcelMediaUpdate` on both servers". This
//! module is the half it calls: the packet bodies and the walk over the
//! parcel's root viewers, which is what "a viewer on the parcel receives the
//! packet" names. `send_sound`, `loop_sound` and `trigger_sound_limited` are
//! the same shape already, a public entry point with no caller until its
//! script row lands. Nothing else sends them: there is no `llSetParcelMediaURL`
//! in the pin, `osSetParcelMediaURL` (`OSSL_Api.cs` 2031-2037) reaches
//! `LandObject.SetMediaUrl` (2022-2041), which ends at
//! `SendLandUpdateToAvatarsOverMe` — a `ParcelPropertiesUpdate`, not a media
//! packet — and the cap path ends at `UpdateLandProperties` and
//! `TriggerOnParcelPropertiesUpdateRequest` (`LandManagementModule.cs`
//! 2182-2183). docs/found/Q661.md records the scan and the Q521 row it leaves
//! for the manager.

use ferroan_diag::PARCEL_MEDIA_TEXT;
use ferroan_protocol::msgs;
use uuid::Uuid;

use crate::region_info::string_to_bytes;

/// [`ParcelMediaCommandEnum`] (`OpenSim.Framework/ParcelMediaCommandEnum.cs`
/// 30-45), an `int`-backed enum the pin casts to `uint` for the packet's
/// `Command` field (`LLClientView.cs` 13075). The names are the pin's; the
/// values are what the viewer reads.
pub mod command {
    /// `Stop` (32).
    pub const STOP: u32 = 0;
    /// `Pause` (33).
    pub const PAUSE: u32 = 1;
    /// `Play` (34).
    pub const PLAY: u32 = 2;
    /// `Loop` (35).
    pub const LOOP: u32 = 3;
    /// `Texture` (36).
    pub const TEXTURE: u32 = 4;
    /// `Url` (37).
    pub const URL: u32 = 5;
    /// `Time` (38).
    pub const TIME: u32 = 6;
    /// `Agent` (39).
    pub const AGENT: u32 = 7;
    /// `Unload` (40).
    pub const UNLOAD: u32 = 8;
    /// `AutoAlign` (41).
    pub const AUTO_ALIGN: u32 = 9;
    /// `Type` (42).
    pub const TYPE: u32 = 10;
    /// `Size` (43).
    pub const SIZE: u32 = 11;
    /// `Desc` (44).
    pub const DESC: u32 = 12;
}

/// The eight arguments `LLClientView.SendParcelMediaUpdate` (13081-13083)
/// takes, in its own order.
///
/// `media_loop` is the pin's `byte mediaLoop`: the land stores it as a bool
/// (`LandData.cs` 167) and the packet field is a `U8`
/// (`message_template.msg` 9004), so [`Self::from_parcel`] is the only place
/// the two meet and `true` writes 1.
#[derive(Debug, Clone, PartialEq)]
pub struct ParcelMediaUpdateArgs {
    /// `mediaUrl`, the pin's first argument (13081).
    pub media_url: String,
    /// `mediaTextureID` (13081), the `MediaID` field.
    pub media_id: Uuid,
    /// `autoScale` (13082), a byte written straight through.
    pub media_auto_scale: u8,
    /// `mediaType` (13082), the `MediaType` field.
    pub media_type: String,
    /// `mediaDesc` (13082), the `MediaDesc` field.
    pub media_desc: String,
    /// `mediaWidth` (13082), an `S32`.
    pub media_width: i32,
    /// `mediaHeight` (13082), an `S32`.
    pub media_height: i32,
    /// `mediaLoop` (13083), a byte.
    pub media_loop: bool,
}

impl ParcelMediaUpdateArgs {
    /// The eight fields the stored parcel carries, as
    /// `llParcelMediaCommandList`'s no-agent branch reads them
    /// (`LSL_Api.cs` 14242-14248): `MediaURL`, `MediaID` and
    /// `MediaAutoScale` off the land, which is what P5.1b (Q660) stores, and
    /// the type, the description, the size and the loop beside them.
    ///
    /// The pin's branch passes the *argument* `mediaType`, `description`,
    /// `width`, `height` and `loop` rather than the stored ones, because it has
    /// just written the first three onto the land and not the last two; a
    /// caller that wants the arguments' shape builds these eight itself.
    pub fn from_parcel(parcel: &crate::parcels::Parcel) -> Self {
        Self {
            media_url: parcel.media_url.clone(),
            media_id: parcel.media_id,
            media_auto_scale: parcel.media_auto_scale,
            media_type: parcel.media_type.clone(),
            media_desc: parcel.media_description.clone(),
            // `Parcel.media_size` is the land row's `MediaSize` text, parsed
            // width first (`parcels/properties.rs` 932-933 writes
            // `MediaHeight` from index 1 and `MediaWidth` from index 0).
            media_width: parcel.media_size[0],
            media_height: parcel.media_size[1],
            media_loop: parcel.media_loop,
        }
    }
}

/// `LLClientView.SendParcelMediaUpdate` (13081-13097): the `ParcelMediaUpdate`
/// (420) body, built from the eight arguments.
///
/// The three text fields go through `Util.StringToBytes256` (13086, 13090 and
/// 13091), whose live overload is one line — `Utils.StringToBytes(str, 255)`
/// (`Util.cs` 2880-2883) — the same cut
/// [`crate::region_info::string_to_bytes`] makes and reports under
/// [`PARCEL_MEDIA_TEXT`]. The name carries a second overload at 2866,
/// `string` and `params object[]`, whose body would run `string.Format` first
/// and throw on a brace; it sits inside a block comment at 2864-2870 and is
/// not compiled, so this cut has no format step. docs/found/Q661.md records
/// how easy that twin is to mistake for the live one. The empty text writes
/// nothing at all, as the pin's does: `Utils.StringToBytes` answers an empty
/// array for an empty or null string, and a `Variable 1` field of length 0 is
/// what the packet carries.
pub fn parcel_media_update(args: &ParcelMediaUpdateArgs) -> msgs::ParcelMediaUpdate {
    msgs::ParcelMediaUpdate {
        data_block: msgs::parcel_media_update::DataBlock {
            media_url: string_to_bytes(&args.media_url, PARCEL_MEDIA_TEXT, "parcel-media"),
            media_id: args.media_id,
            media_auto_scale: args.media_auto_scale,
        },
        data_block_extended: msgs::parcel_media_update::DataBlockExtended {
            media_type: string_to_bytes(&args.media_type, PARCEL_MEDIA_TEXT, "parcel-media"),
            media_desc: string_to_bytes(&args.media_desc, PARCEL_MEDIA_TEXT, "parcel-media"),
            media_width: args.media_width,
            media_height: args.media_height,
            media_loop: u8::from(args.media_loop),
        },
    }
}

/// `LLClientView.SendParcelMediaCommand` (13071-13079): the
/// `ParcelMediaCommandMessage` (419) body.
///
/// `command` is the pin's `ParcelMediaCommandEnum` cast to `uint` at 13075;
/// [`command`] names the thirteen values the pin's enum carries. `flags` and
/// `time` are written straight through as the `U32` and `F32` fields the
/// template gives them (8981-8983).
pub fn parcel_media_command(
    flags: u32,
    command: u32,
    time: f32,
) -> msgs::ParcelMediaCommandMessage {
    msgs::ParcelMediaCommandMessage {
        command_block: msgs::parcel_media_command_message::CommandBlock {
            flags,
            command,
            time,
        },
    }
}

/// One `SendParcelMediaUpdate` (13081-13097): the parcel whose root viewers
/// get the packet, and the eight fields it carries.
///
/// Named for the C# method the way [`crate::sound::SendSound`] is. The parcel
/// is its `GlobalID`, which is what the pin's filter compares against
/// `ScenePresence.currentParcelUUID` (`LSL_Api.cs` 14240).
#[derive(Debug, Clone, PartialEq)]
pub struct SendParcelMediaUpdate {
    /// The parcel's `GlobalID` (`LandData.GlobalID`), the recipients' filter.
    pub parcel: Uuid,
    /// The eight fields the packet carries.
    pub update: ParcelMediaUpdateArgs,
}

/// One `SendParcelMediaCommand` (13071-13079): the parcel whose root viewers
/// get the packet, and the three fields it carries.
#[derive(Debug, Clone, PartialEq)]
pub struct SendParcelMediaCommand {
    /// The parcel's `GlobalID`, the recipients' filter.
    pub parcel: Uuid,
    /// `flags`, written straight through as the packet's `Flags` (`U32`).
    pub flags: u32,
    /// The `ParcelMediaCommandEnum` cast to `uint`; [`command`] names the
    /// pin's thirteen.
    pub command: u32,
    /// `time`, the packet's `Time` (`F32`).
    pub time: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_protocol::{Msg, Writer};

    /// The body bytes of one packet, as the circuit writes them.
    fn body<M: ferroan_protocol::Msg>(message: &M) -> Vec<u8> {
        let mut writer = Writer::new();
        message.encode_body(&mut writer);
        writer.buf
    }

    /// Eight fields a test can name, every one distinct from the default.
    fn args() -> ParcelMediaUpdateArgs {
        ParcelMediaUpdateArgs {
            media_url: "http://example.test/stream".to_owned(),
            media_id: Uuid::from_u128(0x1122_3344_5566_7788_9900_aabb_ccdd_eeff),
            media_auto_scale: 1,
            media_type: "audio/x-wav".to_owned(),
            media_desc: "the parcel's station".to_owned(),
            media_width: 640,
            media_height: 480,
            media_loop: true,
        }
    }

    /// The field order and the widths the template gives (8993-9004), read off
    /// the encoded bytes: the URL's one-byte length, the 16-byte texture, the
    /// autoscale byte, the type's length, the description's length, the two
    /// `S32`s and the loop byte. Every offset below is the whole prefix's
    /// length, so a field that moves, changes width or drops out lands here.
    #[test]
    fn the_update_carries_the_eight_fields_in_template_order() {
        let bytes = body(&parcel_media_update(&args()));

        // `MediaURL`: 26 text bytes and the NUL under a length of 27.
        assert_eq!(bytes[0], 27, "the MediaURL length byte");
        assert_eq!(&bytes[1..28], b"http://example.test/stream\0");
        // `MediaID`: the 16 bytes of the texture id, in order.
        assert_eq!(
            &bytes[28..44],
            Uuid::from_u128(0x1122_3344_5566_7788_9900_aabb_ccdd_eeff).as_bytes(),
            "the MediaID"
        );
        // `MediaAutoScale`: the byte, not a bit.
        assert_eq!(bytes[44], 1, "the MediaAutoScale");
        // `MediaType`: 11 text bytes and the NUL under a length of 12.
        assert_eq!(bytes[45], 12, "the MediaType length byte");
        assert_eq!(&bytes[46..58], b"audio/x-wav\0");
        // `MediaDesc`: 20 text bytes and the NUL under a length of 21.
        assert_eq!(bytes[58], 21, "the MediaDesc length byte");
        assert_eq!(&bytes[59..80], b"the parcel's station\0");
        // `MediaWidth` and `MediaHeight`: 640 and 480, little-endian.
        assert_eq!(&bytes[80..84], &640_i32.to_le_bytes(), "the MediaWidth");
        assert_eq!(&bytes[84..88], &480_i32.to_le_bytes(), "the MediaHeight");
        // `MediaLoop`: the last byte, 1 for true.
        assert_eq!(bytes[88], 1, "the MediaLoop");
        assert_eq!(bytes.len(), 89, "the whole body");
    }

    /// The loop byte is the pin's `byte`: `true` writes 1 and `false` writes 0,
    /// not a packed bit and not 255.
    #[test]
    fn the_loop_byte_is_zero_or_one() {
        let mut off = args();
        off.media_loop = false;
        let bytes = body(&parcel_media_update(&off));
        assert_eq!(bytes[88], 0, "the MediaLoop of a false");
    }

    /// `SendParcelMediaCommand` (13071-13079): the three fields in template
    /// order, the flags and the command as `U32`s and the time as an `F32`.
    #[test]
    fn the_command_carries_the_flags_the_command_and_the_time() {
        let bytes = body(&parcel_media_command(0x4, command::PLAY, 12.5));
        assert_eq!(bytes.len(), 12, "two u32s and an f32");
        assert_eq!(&bytes[0..4], &0x4u32.to_le_bytes(), "the Flags");
        assert_eq!(&bytes[4..8], &2u32.to_le_bytes(), "the Command");
        assert_eq!(&bytes[8..12], &12.5f32.to_le_bytes(), "the Time");
    }

    /// Every one of the thirteen enum names reaches the packet as its own
    /// value, so a caller that names [`command::DESC`] does not send `STOP`.
    /// The literals below are this file's own: what ties each constant to the
    /// pin's enum is the client's replay, which compares every constant with
    /// the `commandName`/`command` pair `fixtures/parcel-media` records from
    /// the pin's compiled `ParcelMediaCommandEnum`.
    #[test]
    fn every_command_name_is_its_own_value() {
        let names = [
            ("STOP", command::STOP, 0),
            ("PAUSE", command::PAUSE, 1),
            ("PLAY", command::PLAY, 2),
            ("LOOP", command::LOOP, 3),
            ("TEXTURE", command::TEXTURE, 4),
            ("URL", command::URL, 5),
            ("TIME", command::TIME, 6),
            ("AGENT", command::AGENT, 7),
            ("UNLOAD", command::UNLOAD, 8),
            ("AUTO_ALIGN", command::AUTO_ALIGN, 9),
            ("TYPE", command::TYPE, 10),
            ("SIZE", command::SIZE, 11),
            ("DESC", command::DESC, 12),
        ];
        for (name, value, expected) in names {
            let packet = parcel_media_command(0, value, 0.0);
            assert_eq!(
                packet.command_block.command, expected,
                "command::{name} is not {expected}"
            );
        }
    }

    /// The empty text writes a zero-length field and not a lone NUL, which is
    /// what `Utils.StringToBytes` answers for an empty string and what the
    /// pin's `nul-only` row in `fixtures/alert-bytes/str2bytes.txt` records.
    #[test]
    fn the_empty_text_writes_nothing() {
        let mut empty = args();
        empty.media_url.clear();
        empty.media_type.clear();
        empty.media_desc.clear();
        let bytes = body(&parcel_media_update(&empty));
        // With no text in any of the three fields the body is the two length
        // bytes' absence and the fixed fields: 1 + 16 + 1 + 1 + 1 + 4 + 4 + 1.
        assert_eq!(bytes.len(), 29, "the whole body of three empty fields");
        assert_eq!(bytes[0], 0, "the empty MediaURL length");
        assert_eq!(bytes[18], 0, "the empty MediaType length");
        assert_eq!(bytes[19], 0, "the empty MediaDesc length");
    }

    /// A stored text past the pin's 255 is cut at 254 text bytes and the NUL,
    /// and reports `parcel.media-text`. This is the reachable shape: a cap edit
    /// stores `media_type` at 1024 bytes (`parcel.cap-text`, Q660).
    #[test]
    fn a_text_past_the_bound_is_cut_and_reported() {
        let _guard = crate::parcels::limits_lock();
        let before = crate::parcels::limit_hits(PARCEL_MEDIA_TEXT, "truncate");
        let mut long = args();
        long.media_type = "a".repeat(300);
        let mut writer = Writer::new();
        let packet = parcel_media_update(&long);
        packet.encode_body(&mut writer);
        let bytes = writer.buf;
        assert_eq!(bytes[45], 255, "the cut type is 254 text bytes and the NUL");
        assert_eq!(&bytes[46..46 + 254], &"a".repeat(254).into_bytes()[..]);
        let after = crate::parcels::limit_hits(PARCEL_MEDIA_TEXT, "truncate");
        assert_eq!(after - before, 1, "one report for the one cut field");
    }

    /// [`ParcelMediaUpdateArgs::from_parcel`] is the only code in the crate
    /// that maps the eight fields P5.1b stores onto the packet, so the mapping
    /// is pinned here and not left to whatever a caller hand-builds. The
    /// expected arguments are literals, not reads back off the parcel, so a
    /// swapped `media_size` pair, a description read from `media_type` or a
    /// field taken from `music_url` lands here: the width is 640 because
    /// `media_size[0]` is 640 and the height is 480 because `media_size[1]`
    /// is, and the two differ so the pair is not symmetric.
    #[test]
    fn from_parcel_reads_the_eight_stored_fields() {
        let mut parcel = crate::parcels::edit::terraform_parcel(Uuid::nil(), Uuid::nil(), false, 0);
        parcel.id = Uuid::from_u128(661_100);
        parcel.local_id = 7;
        parcel.media_auto_scale = 2;
        parcel.media_id = Uuid::from_u128(0x1122_3344_5566_7788_9900_aabb_ccdd_eeff);
        parcel.media_url = "http://example.test/from-parcel".to_owned();
        // The parcel also carries a music URL, and the packet has no field
        // for it: `LLClientView.SendParcelMediaUpdate` (13081-13083) takes
        // eight arguments and none of them is a music URL.
        parcel.music_url = "http://example.test/not-in-the-packet".to_owned();
        parcel.media_type = "audio/x-wav".to_owned();
        parcel.media_description = "the stored description".to_owned();
        parcel.media_size = [640, 480];
        parcel.media_loop = true;

        assert_eq!(
            ParcelMediaUpdateArgs::from_parcel(&parcel),
            ParcelMediaUpdateArgs {
                media_url: "http://example.test/from-parcel".to_owned(),
                media_id: Uuid::from_u128(0x1122_3344_5566_7788_9900_aabb_ccdd_eeff),
                media_auto_scale: 2,
                media_type: "audio/x-wav".to_owned(),
                media_desc: "the stored description".to_owned(),
                media_width: 640,
                media_height: 480,
                media_loop: true,
            },
            "all eight, each from its own stored field"
        );
    }
}
