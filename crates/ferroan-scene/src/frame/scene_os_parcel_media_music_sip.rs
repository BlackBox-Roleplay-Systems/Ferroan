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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (the three bodies 13727-13733 osSetParcelMusicURL, 13735-13741
//      osSetParcelMediaURL and 13743-13754 osSetParcelSIPAddress, and the
//      ShoutError all three shout through, 658-663)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (SetMediaUrl 2022-2041, SetMusicUrl 2047-2066, SendLandUpdateToClient
//      988-999 and SendLandUpdateToAvatarsOverMe 1001-1026)
//   Source/Phlox.ScriptEngine/OsslGate.cs
//     (the TlVeryLow Check the three bodies open with, 121-128)
// at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//
// The walk the two setters end at is not re-ported here.
// `SendLandUpdateToAvatarsOverMe` (1001-1026) is
// [`Scene::send_land_update_over_me`], which Q569f's environment write and
// delete already run and which is `pub(super)` for a sibling module's sake;
// its document carries the three things the pin does beside the send that
// Ferroan's land walks leave — `Invulnerable` at 1017-1020 and 492-495 and
// `currentParcelUUID` at 1023 (docs/found/Q713.md), and the
// `TriggerParcelPrimCountUpdate` taint at 1009 (docs/found/Q716.md) — and a
// second copy in this file would make one recorded divergence three. The
// absolute-`Uri` check the two setters run is
// [`ferroan_llsd::absolute_uri_accepts`], the port of
// `new Uri(text, UriKind.Absolute)` in `ferroan-llsd`, rather than a second
// parser of the same constructor.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q521's three parcel media, music and SIP calls (P4.G15.5):
//! `osSetParcelMusicURL`, `osSetParcelMediaURL` and `osSetParcelSIPAddress`.
//!
//! These are not Q491's four. `llSetParcelMusicURL` assigns
//! `LandData.MusicURL` itself (`LSLSystemAPI.cs` 10891) and validates nothing,
//! which is the body Q491 recorded; all three `os*` calls reach
//! `LandObject.SetMusicUrl` and `SetMediaUrl`, which empty the field on blank
//! text, store it only where `new Uri(text, UriKind.Absolute)` returns, and
//! then send a parcel properties update to every root avatar standing on the
//! parcel. Between the blank test and that constructor sits the one line that
//! is Ferroan's and the pin's not, the `parcel.script-url-bytes` bound, which
//! measures the text before anything copies or parses it. That last send is the
//! observable this row is about: the parcel
//! properties move with the new music and media address, and no `ParcelMediaUpdate`
//! (420) goes out, because nothing in these three bodies calls
//! `SendParcelMediaUpdate`.
//!
//! The third body stores nothing. `osSetParcelSIPAddress` asks the land's
//! owner first and shouts on DEBUG_CHANNEL when the caller is not it, then asks
//! the region for an `IVoiceModule` (13751). Ferroan installs no voice module,
//! so the second shout is the whole of what the call can do and
//! `voice.setLandSIPAddress` is unreachable; [docs/found/Q521.md] records the
//! gap and the two texts the recording carries.
//!
//! The gate is the pin's own `OsslCheck(TlVeryLow, ...)` through
//! [`Scene::scene_ossl_check`], as Q532's six health calls run it, and the
//! recording runs it in the gate's own default stance: no `[OSSL]` key at all.
//! With neither an `Allow_<function>` nor a `Creators_<function>` line the pin
//! sets the function to `THREATLEVEL` (`OsslGate.cs` 138-142) and the threat
//! test then admits it (`OsslGate.cs` 210, `level <= m_maxThreatLevel`),
//! because the default maximum is `VeryLow` (96) and all three calls pass
//! `TlVeryLow` (13730, 13738 and 13746). That is why Q532's admitted sections
//! carry `Allow_<function> = true` — its health calls are High threat — and
//! these three do not. The other configuration is the shipped
//! `osslDefaultEnable.ini`, which admits the same three names to
//! `ESTATE_MANAGER,ESTATE_OWNER` (107-109) under
//! `OSFunctionThreatLevel = VeryLow` (33). Ferroan's gate ships `NoWorld`,
//! which grants no role token, so that file's lines refuse all three here where
//! the pin admits an estate owner or a manager;
//! [docs/found/Q521.md] records the divergence.
//!
//! [docs/found/Q521.md]: ../../../../docs/found/Q521.md

use super::*;

/// The `parcel.script-url-bytes` bound
/// (docs/limits/parcel.script-url-bytes.md): the bytes one script-supplied
/// parcel URL may carry before the write refuses. The pin bounds no length on
/// this path — its absolute-`Uri` check bounds the form of the text alone —
/// and the bound Ferroan adds is the carrier's and not a packet's. The URL
/// reaches a viewer inside the `ParcelProperties` event, which the pin opens at
/// `LLClientView.cs` 6773 and writes both URLs into as LLSD strings (6798
/// `MediaURL`, 6800 `MusicURL`), and Ferroan's element for that event carries
/// `parcel.text`'s whole text budget above the empty form, which is
/// `crate::parcels::TEXT_BYTES` and is tied here and not restated. A text past
/// that budget can never travel in any parcel whatever else the parcel holds,
/// so the budget is the ceiling on this path. The one-byte `Variable 1` fields
/// the bound was first measured against belong to the inbound
/// `ParcelPropertiesUpdate` (198) and `ParcelMediaUpdate` (420) packets
/// (`message_template.msg` 4548-4549 and 8994) and not to this path. A text
/// past the bound is refused whole, in the shape of the pin's own `catch` arm:
/// no write, no land update, and the report through `ferroan_diag`. A text
/// inside it is stored, queued and walked; the element's own `parcel.text`
/// refusal is what catches a parcel whose other text leaves no room for it.
const PARCEL_SCRIPT_URL_BYTES: usize = crate::parcels::TEXT_BYTES as usize;

/// The field [`Scene::land_set_parcel_url`] writes: the two the pin's two
/// setters differ in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParcelUrlField {
    /// `LandData.MusicURL` (`LandObject.cs` 2056).
    Music,
    /// `LandData.MediaURL` (`LandObject.cs` 2031).
    Media,
}

impl ParcelUrlField {
    /// The name the pin's log line carries (`"[LAND OBJECT]: SetMediaUrl
    /// error: {0}"`, 2035 and 2060).
    fn setter(self) -> &'static str {
        match self {
            Self::Music => "SetMusicUrl",
            Self::Media => "SetMediaUrl",
        }
    }
}

/// .NET's `Char.IsWhiteSpace`, which `String.IsNullOrWhiteSpace` (2024, 2049)
/// tests every code unit of. **Measured, not derived**: over every code unit from
/// U+0000 to U+3000 the 10.0.15 runtime answers true for the twenty-five Unicode
/// `White_Space` code units and for nothing else — U+001C to U+001F are **not**
/// among them and U+0085 is, so a text of those four control characters reaches
/// the `else` arm and the absolute-`Uri` constructor, not the blank arm. 10.0.15
/// is what the pin runs on and not an assumption: the pin's
/// `Directory.Build.props` targets `net10.0`, nothing in its tree sets
/// `RollForward` or `RuntimeFrameworkVersion`, this host holds the 10.0.14
/// runtime beside it, and a probe run against each prints the same twenty-five.
///
/// That set is what Rust's `char::is_whitespace` reads, so the two agree at
/// every code unit; the test below checks the agreement rather than assuming
/// it. This function is kept because the blank arm's rule is the pin's and not
/// Rust's: a runtime that moved either would move this line and leave the call
/// site reading as the port it is.
fn net_is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\u{000b}'
            | '\u{000c}'
            | '\r'
            | ' '
            | '\u{0085}'
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

impl Scene {
    /// Q521's three ids, dispatched from [`Scene::scene_call`]'s one arm. The
    /// row's own file holds the two setter bodies and the walk so `frame.rs`
    /// carries the module line and the arm and no body, as Q795c's split asks.
    pub(super) fn scene_os_parcel_media_music_sip(&mut self, call: &SceneCall) -> SceneAnswer {
        match call.func {
            SCENE_OS_SET_PARCEL_MEDIA_URL => self.scene_os_set_parcel_media_url(call),
            SCENE_OS_SET_PARCEL_MUSIC_URL => self.scene_os_set_parcel_music_url(call),
            SCENE_OS_SET_PARCEL_SIP_ADDRESS => self.scene_os_set_parcel_sip_address(call),
            other => SceneAnswer::Failed(
                format!("the parcel media and SIP dispatch was called with id {other}").into(),
            ),
        }
    }

    /// `osSetParcelMusicURL(string url)` (`LSLSystemAPI.cs` 13727-13733): the
    /// `OsslCheck(TlVeryLow, "osSetParcelMusicURL")`, then
    /// `if (m_host == null) return;`, then
    /// `World?.LandChannel?.GetLandObject(m_host.AbsolutePosition)?.SetMusicUrl(url
    /// ?? string.Empty)`. No sleep and no answer of its own: the body is
    /// `void` and runs none of `ScriptSleep`.
    fn scene_os_set_parcel_music_url(&mut self, call: &SceneCall) -> SceneAnswer {
        self.scene_os_set_parcel_url(call, ParcelUrlField::Music, "osSetParcelMusicURL")
    }

    /// `osSetParcelMediaURL(string url)` (13735-13741), the same body over
    /// `SetMediaUrl`.
    fn scene_os_set_parcel_media_url(&mut self, call: &SceneCall) -> SceneAnswer {
        self.scene_os_set_parcel_url(call, ParcelUrlField::Media, "osSetParcelMediaURL")
    }

    /// The two bodies' shared shape, which differs only in the field and in the
    /// name the pin's log line carries.
    fn scene_os_set_parcel_url(
        &mut self,
        call: &SceneCall,
        field: ParcelUrlField,
        function: &'static str,
    ) -> SceneAnswer {
        // 13730 / 13738: the gate throws, and a throw leaves the script
        // stopped, which [`SceneAnswer::Failed`] carries as Q532's six do.
        if let Err(error) = self.scene_ossl_check(ThreatLevel::VeryLow, function, call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let gone = SceneAnswer::Value(SceneValue::Void);
        // `if (m_host == null) return;` (13731 / 13739). The pin would throw on
        // the null dereference; Ferroan answers the call's neutral, as
        // [`Scene::parcel_media_host`] records for Q491's four.
        let Some(host) = self.parcel_media_host(call) else {
            return gone;
        };
        // `World?.LandChannel?.GetLandObject(m_host.AbsolutePosition)`: a null
        // land answers `?.` and stores nothing, so the missing parcel is the
        // pin's null and not an error.
        let Some(local_id) = self.parcel_media_land(&host).map(|parcel| parcel.local_id) else {
            return gone;
        };
        let Some(text) = call.args.texts.first() else {
            // The generated arm checked the marker's `args=s` count before the
            // bridge ran; a call without its text is a shape that check cannot
            // produce.
            return SceneAnswer::Failed(format!("{function} arrived without its url").into());
        };
        // `url ?? string.Empty` (13732 / 13740): an LSL string is never null
        // here, and the engine's text crosses as Q491 crosses it.
        let url = strict_text(text);
        self.land_set_parcel_url(local_id, &url, field);
        gone
    }

    /// `LandObject.SetMusicUrl(string url)` (`LandObject.cs` 2047-2066) and
    /// `SetMediaUrl` (2022-2041), which are the same body over a different
    /// field.
    ///
    /// The pin's three arms, in the pin's order: blank text empties the field
    /// and still sends; text the absolute-`Uri` constructor throws on is left
    /// untouched and sends nothing, the pin's `catch` logging and returning
    /// before `UpdateLandObject`; text it accepts is stored and sends. The
    /// first arm's blank test is .NET's `String.IsNullOrWhiteSpace`, so the
    /// four blank texts the `Uri` probe measured — `""`, `"   "`, `"\t"`,
    /// `"\r\n "` — empty the field here and throw there, and the blank test
    /// runs first so the constructor never sees them. What counts as blank is
    /// [`net_is_whitespace`]'s measured table and not the four texts, which is
    /// the test in this module's own `tests`.
    ///
    /// The two arms that store — the blank one over an emptied field and the
    /// accepted one over the text — each end at `UpdateLandObject` (2039 /
    /// 2064) before the walk, and Ferroan queues that store the way
    /// [`Scene::apply_parcel_properties`] does, so an accepted URL is on the
    /// land row and not only in the map when the region restarts.
    ///
    /// Between the blank test and the constructor sits the one arm that is
    /// Ferroan's and the pin's not, [`Scene::parcel_url_within_bounds`], and it
    /// sits there and not after the constructor for one reason. A script's
    /// string has no length of its own, so a bound measured after
    /// [`ferroan_llsd::absolute_uri_accepts`] lets that call copy the whole
    /// text to UTF-16 and walk all of it — and lets the `warn` on its refusal
    /// format the same text into one line — before any length is refused; the
    /// bound would then guard the store and nothing else. Measured first, the
    /// refusal is the first work an over-bound text gets. The recording's
    /// 262-byte case is inside the bound: it is a valid absolute URI, so it
    /// stores here, queues its land row and walks, and the replay compares that
    /// case against the recording in full, in the band and in the send. The
    /// order itself is witnessed by the test in the frame's `tests` that drives
    /// a text past the bound and not an absolute URI — which reports the bound
    /// under one order and only logs under the other.
    fn land_set_parcel_url(&mut self, local_id: i32, url: &str, field: ParcelUrlField) {
        // `String.IsNullOrWhiteSpace(url)` (2024 / 2049): true for the empty
        // text and for a text of nothing but whitespace, which is the arm that
        // empties the field and still walks. The test scans the text and copies
        // nothing, so it stays the pin's first arm at any length.
        let blank = url.chars().all(net_is_whitespace);
        if !blank {
            // Ferroan's refusal and not the pin's: the pin stores a script's
            // whole argument. It returns in the same shape as the constructor's
            // throw below, so the two read alike, and it reports under the bound's
            // own id, `parcel.script-url-bytes`, whose limits row is
            // docs/limits/parcel.script-url-bytes.md.
            if !self.parcel_url_within_bounds(url, field) {
                return;
            }
            // `else { try { Uri dummmy = new(url, UriKind.Absolute);
            // LandData.<Field> = url; } catch (Exception e) { m_log.LogError(
            // "[LAND OBJECT]: Set<Media|Music>Url error: {0}", e.Message); return; } }`
            // (2030-2036 / 2055-2061). The constructor's decision is
            // [`ferroan_llsd::absolute_uri_accepts`], and its throw is this
            // `return`: no write, no `UpdateLandObject`, no walk. The text is
            // inside the bound by the time it runs, so the UTF-16 copy the
            // constructor makes and the `{url:?}` this formats are both bounded,
            // by the same 8192 bytes the carrier can hold.
            if !ferroan_llsd::absolute_uri_accepts(url) {
                log::warn!(
                    "ferroan-scene: [LAND OBJECT]: {} error: the absolute Uri constructor refused {url:?}",
                    field.setter()
                );
                return;
            }
        }
        if let Some(land) = self.parcel_media_store(local_id, |parcel| match field {
            ParcelUrlField::Music => {
                // `LandData.MusicURL = String.Empty` (2050) or `= url` (2056).
                // The field is an `Arc<str>` since Q696's retype, so the text is
                // shared into it rather than moved as a `String`.
                parcel.music_url = Arc::from(if blank { "" } else { url });
            }
            ParcelUrlField::Media => {
                // `LandData.MediaURL = String.Empty` (2025) or `= url` (2031).
                // This field is a `String` and not an `Arc<str>`, so the two
                // arms of the match are not the same shape.
                parcel.media_url = if blank { String::new() } else { url.to_owned() };
            }
        }) {
            // `m_scene.LandChannel.UpdateLandObject(LandData.LocalID, LandData);`
            // (2039 / 2064): the pin raises the store through the event chain —
            // `TriggerLandObjectUpdated` (`LandManagementModule.cs` 274) into
            // `TriggerLandObjectAdded` (`EventManager.cs` 2059) into
            // `simDataService.StoreLandObject` (`Scene.cs` 953) — and Ferroan
            // queues the same row for the same reason the map alone does not
            // carry it: the stored map is the load-time copy, so an accepted URL
            // that only the map holds is gone at the next region start.
            // [`Scene::apply_parcel_properties`] queues it the same way for the
            // viewer's edit, and both arms that reached here queue: the blank
            // arm's clear is the pin's `UpdateLandObject` over an emptied field,
            // and the two refusal arms above return before the store exactly as
            // the pin's `catch` returns before 2039.
            self.queue_land_write(land);
        }
        // `SendLandUpdateToAvatarsOverMe()` (2040 / 2065) runs on both arms that
        // reached here and which [`Scene::send_land_update_over_me`] already is:
        // the port of 1001-1026 Q569f's environment write and delete run,
        // `pub(super)` for a sibling module's sake, and this row is the second
        // caller the same way.
        self.send_land_update_over_me(local_id);
    }

    /// The `parcel.script-url-bytes` bound, reported through `ferroan_diag`
    /// with the pin's own setter name as the route, so the readout names the
    /// field that refused.
    fn parcel_url_within_bounds(&self, url: &str, field: ParcelUrlField) -> bool {
        let bytes = url.len();
        if bytes <= PARCEL_SCRIPT_URL_BYTES {
            return true;
        }
        ferroan_diag::refuse(
            ferroan_diag::PARCEL_SCRIPT_URL_BYTES,
            Kind::Hard,
            PARCEL_SCRIPT_URL_BYTES as u64,
            bytes as u64,
            field.setter(),
        );
        false
    }

    /// `osSetParcelSIPAddress(string SIPAddress)` (13743-13754): the gate, the
    /// null host, the land, then the owner test and the voice module. No stored
    /// write and no sleep on any arm.
    fn scene_os_set_parcel_sip_address(&mut self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) =
            self.scene_ossl_check(ThreatLevel::VeryLow, "osSetParcelSIPAddress", call)
        {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let gone = SceneAnswer::Value(SceneValue::Void);
        // `if (m_host == null) return;` (13747).
        let Some(host) = self.parcel_media_host(call) else {
            return gone;
        };
        // `ILandObject land = World?.LandChannel?.GetLandObject(m_host.AbsolutePosition);
        // if (land?.LandData == null) return;` (13748-13749).
        let Some(land) = self.parcel_media_land(&host) else {
            return gone;
        };
        // `if (land.LandData.OwnerID != m_host.OwnerID) { ShoutError(...); return; }`
        // (13750). The comparison is the pin's and not a permission
        // module's: a group-owned parcel's `OwnerID` is what
        // [`crate::parcels::Parcel::owner`] holds, and a caller who is not it is
        // refused whatever else it may hold.
        let owner = land.owner;
        if owner != host.owner {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(script_error_shout(
                    "osSetParcelSIPAddress: Sorry, you need to own the land to use this function",
                )),
            };
        }
        // `IVoiceModule voice = World.RequestModuleInterface<IVoiceModule>();
        // if (voice == null) { ShoutError("osSetParcelSIPAddress: No voice module
        // enabled for this land"); return; }` (13751-13752). Ferroan installs no
        // voice module — no crate in the workspace names one and the region's
        // module list carries no voice door — so the request answers null in
        // every region and `voice.setLandSIPAddress(SIPAddress,
        // land.LandData.GlobalID)` (13753) is unreachable here. The text the
        // address would have carried is read and dropped, which is why the
        // `parcel.script-url-bytes` bound does not reach this body.
        // docs/found/Q521.md records the gap.
        let _ = call.args.texts.first();
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 0,
            shout: Some(script_error_shout(
                "osSetParcelSIPAddress: No voice module enabled for this land",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The twenty-five code units `Char.IsWhiteSpace` answers true for over
    /// U+0000 to U+3000, **measured on .NET 10.0.15 for Linux** — the runtime the
    /// pin's `net10.0` target resolves to on this host, 10.0.14 installed beside
    /// it and both answering the same twenty-five — and not derived from
    /// Unicode's `White_Space` property by hand. This is the table
    /// [`net_is_whitespace`] has to agree with and not a copy of its match, so the
    /// scan below reads a wrong answer as a wrong answer.
    const DOTNET_WHITE_SPACE: [char; 25] = [
        '\t', '\n', '\u{000b}', '\u{000c}', '\r', ' ', '\u{0085}', '\u{00a0}', '\u{1680}',
        '\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}',
        '\u{2007}', '\u{2008}', '\u{2009}', '\u{200a}', '\u{2028}', '\u{2029}', '\u{202f}',
        '\u{205f}', '\u{3000}',
    ];

    /// `String.IsNullOrWhiteSpace` (2024, 2049) tests every code unit of the
    /// argument with `Char.IsWhiteSpace`, so the blank arm of both setters turns
    /// on that measurement and not on an assumption about it. The scan runs the
    /// whole of U+0000 to U+3000 — every code unit the table reaches — and reads
    /// two answers against the table at each one: the port's, and Rust's own
    /// `char::is_whitespace`, which the measurement says agrees and which a
    /// later Rust or a later runtime could move. Three rows beside the scan are
    /// called out because each is a way the table could be wrong and read right:
    /// U+001C to U+001F, which neither runtime this host holds counts,
    /// so a text of them reaches the absolute-`Uri` constructor and not the blank
    /// arm; U+0085, which both count and which is therefore no divergence; and
    /// U+200B and U+FEFF, the two separators people mistake for whitespace and
    /// which neither counts.
    #[test]
    fn the_blank_test_is_the_measured_dotnet_table_and_rust_agrees() {
        for code in 0..=0x3000u32 {
            let Some(c) = char::from_u32(code) else {
                continue;
            };
            let measured = DOTNET_WHITE_SPACE.contains(&c);
            assert_eq!(
                net_is_whitespace(c),
                measured,
                "U+{code:04X} is not what Char.IsWhiteSpace answers on 10.0.15"
            );
            assert_eq!(
                c.is_whitespace(),
                measured,
                "U+{code:04X} is where Rust's predicate and the pin's part company"
            );
        }
        for c in ['\u{001c}', '\u{001d}', '\u{001e}', '\u{001f}'] {
            assert!(
                !net_is_whitespace(c),
                "{c:?} empties the field here where the pin tests it as a Uri"
            );
            assert!(!c.is_whitespace(), "{c:?} is not a Rust whitespace either");
        }
        assert!(net_is_whitespace('\u{0085}'));
        assert!(
            '\u{0085}'.is_whitespace(),
            "U+0085 is White_Space and both read it"
        );
        for c in ['\u{200b}', '\u{feff}'] {
            assert!(!net_is_whitespace(c), "{c:?} is Cf and not a separator");
            assert!(!c.is_whitespace(), "{c:?} is not Rust whitespace either");
        }
        assert_eq!(DOTNET_WHITE_SPACE.len(), 25);
    }

    /// The two names the pin's own log line carries (`"[LAND OBJECT]:
    /// SetMediaUrl error: {0}"`, `LandObject.cs` 2035 and 2060), which is what
    /// [`ParcelUrlField::setter`] reports through `ferroan_diag` when the
    /// `parcel.script-url-bytes` bound refuses a text.
    #[test]
    fn the_field_names_are_the_pins_log_words() {
        assert_eq!(ParcelUrlField::Music.setter(), "SetMusicUrl");
        assert_eq!(ParcelUrlField::Media.setter(), "SetMediaUrl");
    }
}
