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
//   Source/OpenSim.Framework/Util.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The dialog family's three viewer packets (Q368, P4.F3.4a): the bodies
//! [`crate::dialog_seats`]' door hands the seated viewer's feed, one per pin
//! sender.
//!
//! The four bodies these builders stand in for are `LLClientView.SendDialog`
//! (3259-3289 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`),
//! `SendTextBoxRequest` (13455-13484), `SendLoadURL` (3246-3257) and
//! `SendScriptTeleportRequest` (3871-3882). Each hands its decided fields to
//! an OpenMetaverse packet class and to one of the assembly's string rules, and
//! every byte of both is recorded: `fixtures/dialog-bytes/dialog-bytes.txt`,
//! written by `tools/dialog-bytes-oracle` from the `UtopiaSkye.OpenMetaverse`
//! 1.2.9 package (assembly 1.2.0.0) the pin's `Directory.Build.props` 30
//! references. The tests below read that file and compare the built bodies
//! against it, so no bound, field order or length rule here rests on a reading
//! of the C#.
//!
//! The two `ScriptDialog` senders build the one packet and both write the
//! owner's resolved name pair, which the pin's module takes from the group
//! record for a group-owned root or the account service otherwise and Ferroan
//! takes off the owner's presence, an owner the region holds no name for
//! sending nothing. They differ in what else the request carries: `llDialog`'s
//! sends the script's texture key and the walked labels at the 24-rule, while
//! `llTextBox`'s sends the body's own zero image key (13460) and its one
//! `!!llTextBox!!` marker through the 255-rule (13471) rather than the 24 the
//! walked labels take (3277). At thirteen characters the marker fits both
//! bounds, so the recording cannot tell the two rules apart; the builder
//! carries the pin's.
//!
//! `ScriptTeleportRequest`'s two names go through the assembly's one-argument
//! `Utils.StringToBytes` overload (3875-3876), which caps nothing and is the
//! `str1` sweep in the recording; the array this module allocates for them is
//! cut to the width the template's one-byte count keeps and the cut is reported
//! under [`region.dialog-teleport-text`](../../../docs/limits/region.dialog-teleport-text.md),
//! which moves no encoded byte. Their `LookAt` is the body's zero (3878) and
//! the options follow 3879's rule, options 3 sending no block at all. The
//! sender sets `Header.Zerocoded` by hand (3874) over a template that marks 195
//! `Trusted Unencoded`, so the circuit's arm forces zero coding the way the
//! `ViewerTime` arm does for 150.

use ferroan_diag::{Action, Hit, Kind, REGION_DIALOG_TELEPORT_TEXT, hit};
use ferroan_protocol::{
    msgs, string_to_bytes, string_to_bytes_uncapped, string_to_bytes_uncapped_len,
    string_to_bytes_uncapped_within,
};
use uuid::Uuid;

use crate::dialog::{DialogRequest, TeleportRequest, TextBoxRequest, UrlRequest};

/// The bound the pin's `Util.StringToBytes256` wrapper carries — one line,
/// `Utils.StringToBytes(str, 255)` (`Util.cs` 2880-2882 at Pin10) — over the
/// object name, the owner's name pair, the load URL's message and url, and the
/// text box's marker button. The rule is recorded whole in
/// `fixtures/alert-bytes/str2bytes.txt`, and the 512- and 24-rule bounds the
/// dialog senders use sweep the same shape in
/// `fixtures/dialog-bytes/dialog-bytes.txt` as `str512` and `str24`.
pub(crate) const MAX_NAME_BYTES: usize = 255;

/// The bound `SendDialog` and `SendTextBoxRequest` put on the message (3269 and
/// 13465, both `Util.StringToBytes(msg, 512)`). The recording sweeps it as
/// `str512`, and `ll-dialog-longmsg` carries a 600-character message cut
/// inside a real packet.
pub(crate) const MAX_MESSAGE_BYTES: usize = 512;

/// The bound `SendDialog` puts on each walked label (3277,
/// `Util.StringToBytes(buttonlabels[i], 24)`). This is the wire's own backstop
/// under [`crate::dialog`]'s 24-UTF-16-unit label walk, which refuses a longer
/// label before the door; `ll-dialog-longlabel` carries a 39-character label
/// cut at the bound inside a real packet. The recording sweeps the rule as
/// `str24`.
pub(crate) const MAX_LABEL_BYTES: usize = 24;

/// The text box's one button label: `SendTextBoxRequest` 13471's
/// `Util.StringToBytes256("!!llTextBox!!")`, the marker the receiving viewer
/// reads to know the dialog is a text box.
pub(crate) const TEXT_BOX_MARKER: &str = "!!llTextBox!!";

/// The one options value `SendScriptTeleportRequest` 3879 sends without a
/// block: `packet.Options = options == 3 ? [] : [ new(){Flags = (uint)options
/// } ]`. The recording's `teleport-options-3` case shows what the assembly
/// writes for the empty list — a zero count byte and no blocks — which is also
/// what the generated encoder writes for an empty `options` with
/// `omitted_trailing_blocks` at zero.
pub(crate) const OPTIONS_WITHOUT_BLOCK: i32 = 3;

/// The width the wire keeps for the two `ScriptTeleportRequest` names, and the
/// bound this module puts on the array it allocates for them
/// ([`region.dialog-teleport-text`](../../../docs/limits/region.dialog-teleport-text.md)).
///
/// Not [`MAX_NAME_BYTES`], which is the reference's own 255 from
/// `Util.StringToBytes256` and belongs to the fields the reference cuts; these
/// two are the fields it does **not** cut, and the number here is the
/// template's one-byte count (`message_template.msg` 4371) rather than a rule
/// from the pin. Both happen to be 255 and they are not the same bound: the
/// first truncates text the reference would have carried whole, the second
/// answers the same encoded field the reference's writer would have produced
/// from the whole array.
pub(crate) const TELEPORT_NAME_BYTES: usize = 255;

/// The route both teleport names report their cut under.
const TELEPORT_NAME_ROUTE: &str = "teleport-names";

/// One `ScriptTeleportRequest` name through the one-argument overload, cut to
/// [`TELEPORT_NAME_BYTES`] **before** the array is allocated and the cut
/// reported.
///
/// The reference caps nothing here (3875-3876), so the field takes the
/// uncapped rule and this adds no cut of its own to the text: what it bounds is
/// the allocation, which the uncapped rule sizes from the caller's whole text.
/// A name at or under the width answers exactly what
/// [`string_to_bytes_uncapped`] answers and reports nothing; a name past it
/// answers the first [`TELEPORT_NAME_BYTES`] of that array and reports the
/// truncate. The two encode to the same field, because `Writer::var1` writes
/// `min(len, 255)` as the count and then that many bytes — which is what the
/// recording's `teleport-longname` case witnesses from the reference's side and
/// `the_bound_moves_no_encoded_byte` from this one.
///
/// `whole` is the array the rule would have sized, read off the input rather
/// than by calling it, and it is [`string_to_bytes_uncapped_len`] plus its one
/// terminator or zero: the rule answers the **empty** array when that count is
/// zero, which is an empty input or one that is a single NUL, and an empty array
/// is not a cut. A NUL that is *first* is not that case. The rule sizes the array
/// from the whole text and copies into it up to the first NUL it has not passed,
/// so a leading NUL with characters after it answers the whole text's length plus
/// one zero bytes carrying nothing in, and past the width it is cut and reported
/// like any other input.
///
/// An earlier version of this paragraph said the opposite -- that a leading NUL
/// took the uncapped path at any length and reported nothing -- which generalised
/// the `str1` sweep's `nul-only` row, whose input is one NUL, past what that row
/// measures. `fixtures/avatar-picker/picker.json`'s `two-nuls` row answers two
/// bytes and not the empty array, and Q754 measured the same padding on the
/// two-argument overload -- "the assembly pads a leading NUL to length+1", at
/// `crates/ferroan-region/entries/group-chat-fanout-q754.md` 15. Q920 put the
/// shared rule on that measured footing and this builder follows it, so the
/// allocation a leading NUL asks for is bounded and reported here as anywhere
/// else.
///
/// `region_info::string_to_bytes` reports a NUL stop as well as a cut, and the
/// difference is which side owns the stop: there the stop is that function's own
/// cut, so the field really holds less than the text, while here the stop belongs
/// to the ported rule, which reports nothing because the recording witnesses it
/// caps nothing.
fn teleport_name(text: &str) -> Vec<u8> {
    let count = string_to_bytes_uncapped_len(text);
    let whole = if count == 0 { 0 } else { count + 1 };
    if whole <= TELEPORT_NAME_BYTES {
        return string_to_bytes_uncapped(text);
    }
    hit(&Hit {
        id: REGION_DIALOG_TELEPORT_TEXT,
        kind: Kind::Hard,
        configured: TELEPORT_NAME_BYTES as u64,
        observed: whole as u64,
        action: Action::Truncate,
        route: TELEPORT_NAME_ROUTE,
        agent_id: None,
    });
    string_to_bytes_uncapped_within(text, TELEPORT_NAME_BYTES)
}

/// `LLClientView.SendDialog` (3259-3289): `llDialog`'s `ScriptDialog` for one
/// avatar. The request carries what the frame's handlers resolved before the
/// door — the owner's name pair from the presence
/// ([`crate::dialog::split_owner_name`]), the labels from the button walk
/// ([`crate::dialog::render_button_labels`]) — and the builder puts each field
/// through the bound its own line carries.
pub(crate) fn script_dialog(request: &DialogRequest) -> msgs::ScriptDialog {
    let mut packet = msgs::ScriptDialog::default();
    packet.data.object_id = request.object_id;
    // 3266-3268, the pin's own comment reading "this is the username of the
    // *owner*": the name pair, not the avatar's name the script addressed.
    packet.data.first_name = string_to_bytes(&request.owner_first, MAX_NAME_BYTES);
    packet.data.last_name = string_to_bytes(&request.owner_last, MAX_NAME_BYTES);
    packet.data.object_name = string_to_bytes(&request.object_name, MAX_NAME_BYTES);
    // 3269: the message's bound is 512 and not the 255 the names take.
    packet.data.message = string_to_bytes(&request.message, MAX_MESSAGE_BYTES);
    packet.data.chat_channel = request.channel;
    // 3270: the script's texture key, `UUID.Zero` when it passed none.
    packet.data.image_id = request.texture;
    // 3272-3280: one block per label, in the walk's order, each through the
    // 24-rule. An empty list writes a zero count, as the packet always writes
    // both of its variable blocks.
    packet.buttons = request
        .buttons
        .iter()
        .map(|label| msgs::script_dialog::Buttons {
            button_label: string_to_bytes(label, MAX_LABEL_BYTES),
        })
        .collect();
    // 3282-3286: exactly one owner block, the object's owner, however many
    // buttons the dialog carries.
    packet.owner_data = vec![msgs::script_dialog::OwnerData {
        owner_id: request.owner_id,
    }];
    packet.omitted_trailing_blocks = 0;
    packet
}

/// `LLClientView.SendTextBoxRequest` (13455-13484): `llTextBox`'s
/// `ScriptDialog` for one avatar, the same packet class `llDialog` builds.
///
/// The request carries the owner's name pair because the pin's gated
/// `SendTextBoxToUser` (`DialogModule.cs` 166-178 at Pin10 `7dbaf74dd6`)
/// resolves one before it reaches this body and sends nothing when it cannot,
/// so the two fields are the resolved pair and never the empties
/// ([`crate::dialog::TextBoxRequest`]). The image key is the body's own zero
/// (13460), not a script argument, and the one marker button takes the
/// 255-rule (13471).
pub(crate) fn text_box_dialog(request: &TextBoxRequest) -> msgs::ScriptDialog {
    let mut packet = msgs::ScriptDialog::default();
    packet.data.object_id = request.object_id;
    // 13463-13464: the owner's name pair the module resolved, through the
    // same 255-rule `SendDialog` 3266-3268 carries.
    packet.data.first_name = string_to_bytes(&request.owner_first, MAX_NAME_BYTES);
    packet.data.last_name = string_to_bytes(&request.owner_last, MAX_NAME_BYTES);
    packet.data.object_name = string_to_bytes(&request.object_name, MAX_NAME_BYTES);
    // 13465: the message's 512 bound, the same line `SendDialog` 3269 carries.
    packet.data.message = string_to_bytes(&request.message, MAX_MESSAGE_BYTES);
    packet.data.chat_channel = request.channel;
    // 13460: the body's own zero image key.
    packet.data.image_id = Uuid::nil();
    // 13467-13473: the one marker button, through the 255-rule.
    packet.buttons = vec![msgs::script_dialog::Buttons {
        button_label: string_to_bytes(TEXT_BOX_MARKER, MAX_NAME_BYTES),
    }];
    // 13475-13481: the one owner block.
    packet.owner_data = vec![msgs::script_dialog::OwnerData {
        owner_id: request.owner_id,
    }];
    packet.omitted_trailing_blocks = 0;
    packet
}

/// `LLClientView.SendLoadURL` (3246-3257): `llLoadURL`'s `LoadURL` for one
/// avatar. The body passes the group flag through (3253) and takes all three
/// text fields through the 255-rule (3250, 3254, 3255); the frame's handler
/// passes false, the pin's `llLoadURL` having no group form.
pub(crate) fn load_url(request: &UrlRequest) -> msgs::LoadURL {
    let mut packet = msgs::LoadURL::default();
    packet.data.object_name = string_to_bytes(&request.object_name, MAX_NAME_BYTES);
    packet.data.object_id = request.object_id;
    packet.data.owner_id = request.owner_id;
    packet.data.owner_is_group = request.group_owned;
    packet.data.message = string_to_bytes(&request.message, MAX_NAME_BYTES);
    packet.data.url = string_to_bytes(&request.url, MAX_NAME_BYTES);
    packet
}

/// `LLClientView.SendScriptTeleportRequest` (3871-3882):
/// `llMapDestination`'s `ScriptTeleportRequest` for the target avatar. The two
/// names go through the one-argument overload (3875-3876), which caps nothing
/// and stops at the first NUL, leaving the rest of the array zero-filled — the
/// `str1` sweep in the recording answers all three of those — and through
/// [`teleport_name`], which bounds the array the overload allocates without
/// changing the field it encodes to. The position is the body's own (3877),
/// `LookAt` the body's zero (3878), and the options follow 3879's rule.
pub(crate) fn script_teleport_request(request: &TeleportRequest) -> msgs::ScriptTeleportRequest {
    let mut packet = msgs::ScriptTeleportRequest::default();
    packet.data.object_name = teleport_name(&request.object_name);
    packet.data.sim_name = teleport_name(&request.sim_name);
    packet.data.sim_position = request.position.into();
    packet.data.look_at = glam::Vec3::ZERO;
    packet.options = if request.options == OPTIONS_WITHOUT_BLOCK {
        Vec::new()
    } else {
        vec![msgs::script_teleport_request::Options {
            flags: request.options as u32,
        }]
    };
    packet.omitted_trailing_blocks = 0;
    packet
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_protocol::{Msg, PacketFlags, Writer};

    /// The template's own coding answers, which are what decide whether
    /// `circuit.rs`'s arm overrides the generated message or takes it. Compile
    /// time rather than inside a test, and so a template row that moves breaks
    /// the build instead of leaving an arm's override dead or a lie until a run
    /// notices. The recorded flags bytes below witness the same three answers
    /// from the assembly's side.
    const _: () = assert!(
        msgs::ScriptDialog::ZEROCODED,
        "the template's 190 is Zerocoded"
    );
    const _: () = assert!(
        !msgs::LoadURL::ZEROCODED,
        "the template's 194 is Unencoded, and the recording's flags carry no coding bit"
    );
    const _: () = assert!(
        !msgs::ScriptTeleportRequest::ZEROCODED,
        "the template's 195 is Unencoded, so the circuit's arm must force the coding"
    );

    /// The recording: `fixtures/dialog-bytes/dialog-bytes.txt`, written by
    /// `tools/dialog-bytes-oracle` from the `UtopiaSkye.OpenMetaverse` 1.2.9
    /// assembly (1.2.0.0) the pin references. Every comparison below reads the
    /// case's own recorded `in=` line, so no case can answer for a different
    /// one.
    fn recording() -> &'static str {
        include_str!("../../../fixtures/dialog-bytes/dialog-bytes.txt")
    }

    fn unhex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| {
                u8::from_str_radix(&hex[i..i + 2], 16)
                    .unwrap_or_else(|error| panic!("bad hex {hex}: {error}"))
            })
            .collect()
    }

    fn text(hex: &str) -> String {
        String::from_utf8(unhex(hex))
            .unwrap_or_else(|error| panic!("the recorded input is not UTF-8: {error}"))
    }

    /// One string-rule row: the rule's name, the case, the recorded input hex
    /// and the recorded output hex (`-` for the empty field).
    fn string_rows(rule: &str) -> Vec<(String, String, Vec<u8>)> {
        recording()
            .lines()
            .filter_map(|line| {
                let (head, rest) = line.split_once(' ')?;
                if head != rule {
                    return None;
                }
                let (name, fields) = rest.split_once(" in=")?;
                let (input, output) = fields.split_once(" out=")?;
                Some((
                    name.to_owned(),
                    text(input),
                    if output == "-" {
                        Vec::new()
                    } else {
                        unhex(output)
                    },
                ))
            })
            .collect()
    }

    /// One packet case: its name, its recorded inputs by key and the whole
    /// `ToBytes` the assembly returned — the six-byte transport header, the
    /// message number and the body.
    type PacketCase = (String, Vec<(String, String)>, Vec<u8>);

    fn packets() -> Vec<PacketCase> {
        let mut lines = recording().lines();
        let mut cases = Vec::new();
        while let Some(line) = lines.next() {
            let Some(name) = line.strip_prefix("pkt ") else {
                continue;
            };
            let Some(input) = lines.next() else {
                panic!("case {name} carries no inputs");
            };
            let Some(inputs) = input.strip_prefix("in ") else {
                panic!("case {name}'s second line is not its inputs: {input}");
            };
            let Some(output) = lines.next() else {
                panic!("case {name} carries no output");
            };
            let Some(out) = output.strip_prefix("out ") else {
                panic!("case {name}'s third line is not its output: {output}");
            };
            let fields = inputs
                .split(' ')
                .filter(|token| !token.is_empty())
                .map(|token| {
                    let (key, value) = token
                        .split_once('=')
                        .unwrap_or_else(|| panic!("case {name} carries {token}"));
                    (key.to_owned(), value.to_owned())
                })
                .collect::<Vec<(String, String)>>();
            cases.push((name.to_owned(), fields, unhex(out)));
        }
        cases
    }

    fn value<'a>(inputs: &'a [(String, String)], key: &str, case: &str) -> &'a str {
        inputs
            .iter()
            .find(|(name, _)| name == key)
            .unwrap_or_else(|| panic!("case {case} carries no {key}"))
            .1
            .as_str()
    }

    fn key_of(inputs: &[(String, String)], key: &str, case: &str) -> Uuid {
        Uuid::parse_str(value(inputs, key, case))
            .unwrap_or_else(|error| panic!("case {case}'s {key} is not a key: {error}"))
    }

    fn number<T: std::str::FromStr>(inputs: &[(String, String)], key: &str, case: &str) -> T
    where
        T::Err: std::fmt::Debug,
    {
        value(inputs, key, case)
            .parse()
            .unwrap_or_else(|error| panic!("case {case}'s {key} is not a number: {error:?}"))
    }

    /// The message number and the body — the two things `build_packet` frames
    /// in front of the transport header, and the two the recording carries
    /// after it.
    fn payload<M: Msg>(message: &M) -> Vec<u8> {
        let mut writer = Writer::new();
        M::ID.encode(&mut writer.buf);
        message.encode_body(&mut writer);
        writer.buf
    }

    /// A `DialogRequest` from a case's recorded inputs. The recording carries no
    /// avatar: the door reads one to find the seat and the builders never do.
    fn dialog_request(case: &str, inputs: &[(String, String)]) -> DialogRequest {
        DialogRequest {
            avatar: Uuid::nil(),
            object_name: text(value(inputs, "objectname", case)),
            object_id: key_of(inputs, "objectid", case),
            owner_id: key_of(inputs, "ownerid", case),
            owner_first: text(value(inputs, "firstname", case)),
            owner_last: text(value(inputs, "lastname", case)),
            message: text(value(inputs, "msg", case)),
            texture: key_of(inputs, "texture", case),
            channel: number(inputs, "channel", case),
            buttons: value(inputs, "labels", case).split(';').map(text).collect(),
        }
    }

    /// The three string rules the four bodies use, over every case the
    /// recording carries: the one-argument overload the teleport names take and
    /// the 512- and 24-rule bounds the dialog fields take. Each row feeds the
    /// case's own recorded input and compares the assembly's own output.
    #[test]
    fn the_string_rules_are_the_recording_throughout() {
        let one_argument = string_rows("str1");
        assert_eq!(one_argument.len(), 10, "the recording's `str1` cases");
        for (name, input, expected) in &one_argument {
            assert_eq!(
                &string_to_bytes_uncapped(input),
                expected,
                "str1 {name}: the assembly's output is not the builder's"
            );
        }

        let max512 = string_rows("str512");
        assert_eq!(max512.len(), 9, "the recording's `str512` cases");
        for (name, input, expected) in &max512 {
            assert_eq!(
                &string_to_bytes(input, MAX_MESSAGE_BYTES),
                expected,
                "str512 {name}: the assembly's output is not the builder's"
            );
        }

        let max24 = string_rows("str24");
        assert_eq!(max24.len(), 8, "the recording's `str24` cases");
        for (name, input, expected) in &max24 {
            assert_eq!(
                &string_to_bytes(input, MAX_LABEL_BYTES),
                expected,
                "str24 {name}: the assembly's output is not the builder's"
            );
        }
    }

    /// The uncapped rule's three answers, each of which the capped rule would
    /// answer differently and each of which a packet field carries: an empty
    /// array, the NUL stop, and the array sized by the whole input's UTF-8
    /// length and not by its characters.
    #[test]
    fn the_uncapped_rule_keeps_the_whole_input_past_a_nul() {
        assert!(string_to_bytes_uncapped("").is_empty());
        assert!(string_to_bytes_uncapped("\0").is_empty());
        assert_eq!(string_to_bytes_uncapped("a\0b"), vec![0x61, 0, 0, 0]);
        let long = string_to_bytes_uncapped(&format!("a\0{}", "é".repeat(300)));
        assert_eq!(long.len(), 603, "the whole input's UTF-8 length plus one");
        assert_eq!(&long[..4], &[0x61, 0, 0, 0]);
        assert!(long[4..].iter().all(|byte| *byte == 0));
    }

    /// The four `llDialog` cases, each built from its own recorded inputs and
    /// compared byte for byte: the 512-rule message cut inside
    /// `ll-dialog-longmsg`, the 24-rule label cut inside
    /// `ll-dialog-longlabel`, the empty arrays inside
    /// `ll-dialog-empty-names`, and the texture key and channel of the basic
    /// case. The flags witness the template's `Zerocoded` (190 at
    /// `message_template.msg` 4279), which `SendDialog`'s packet class carries
    /// and the circuit's plain `encode_payload` then reproduces.
    #[test]
    fn the_dialog_cases_encode_to_the_recording() {
        let mut seen = 0;
        for (name, inputs, recorded) in packets() {
            if !name.starts_with("ll-dialog-") {
                continue;
            }
            seen += 1;
            let request = dialog_request(&name, &inputs);
            let built = payload(&script_dialog(&request));
            assert_eq!(
                built.as_slice(),
                &recorded[6..],
                "{name}: the body is not the assembly's"
            );
            assert_ne!(
                recorded[0] & PacketFlags::ZEROCODED,
                0,
                "{name}: 3259 builds a Zerocoded packet"
            );
            assert_ne!(recorded[0] & PacketFlags::RELIABLE, 0, "{name}: Task");
        }
        assert_eq!(seen, 4, "the recording's `llDialog` cases");
    }

    /// `llTextBox`'s case: the same packet class from the thinner request. The
    /// comparison carries the two fields the request does not — the zero image
    /// key (13460) and the one marker button — and the recorded inputs are
    /// checked to carry a resolved owner name pair, the shape the gated
    /// `SendTextBoxToUser` (`DialogModule.cs` 166-178) writes at 13463-13464.
    /// The empty pair is `llDialog`'s null answer and has a case of its own
    /// (`ll-dialog-empty-names`), so this case cannot pass for that one.
    #[test]
    fn the_text_box_case_encodes_to_the_recording() {
        let cases: Vec<_> = packets()
            .into_iter()
            .filter(|(name, _, _)| name == "ll-textbox-basic")
            .collect();
        assert_eq!(cases.len(), 1, "the recording's `llTextBox` case");
        let (name, inputs, recorded) = &cases[0];
        assert!(
            !value(inputs, "firstname", name).is_empty()
                && !value(inputs, "lastname", name).is_empty(),
            "{name}: the gated module resolved a pair, so the empties are not the case"
        );
        assert!(
            !inputs.iter().any(|(key, _)| key == "texture"),
            "{name}: the body's zero image key is not a script argument"
        );
        let request = TextBoxRequest {
            avatar: Uuid::nil(),
            message: text(value(inputs, "msg", name)),
            channel: number(inputs, "channel", name),
            object_name: text(value(inputs, "objectname", name)),
            object_id: key_of(inputs, "objectid", name),
            owner_id: key_of(inputs, "ownerid", name),
            owner_first: text(value(inputs, "firstname", name)),
            owner_last: text(value(inputs, "lastname", name)),
        };
        let built = payload(&text_box_dialog(&request));
        assert_eq!(
            built.as_slice(),
            &recorded[6..],
            "{name}: the body is not the assembly's"
        );
        let packet = text_box_dialog(&request);
        assert_eq!(
            packet.data.image_id,
            Uuid::nil(),
            "13460: the body's own zero image key"
        );
        assert_eq!(
            packet.buttons.len(),
            1,
            "13467-13473: the one marker button"
        );
        assert_eq!(
            ferroan_protocol::field_str(&packet.data.first_name),
            request.owner_first,
            "13463: the pair the module resolved, through the 255-rule"
        );
        assert_eq!(
            ferroan_protocol::field_str(&packet.data.last_name),
            request.owner_last,
            "13464: the pair the module resolved, through the 255-rule"
        );
        assert_ne!(recorded[0] & PacketFlags::ZEROCODED, 0, "{name}: c0");
    }

    /// `llLoadURL`'s case: the three 255-rule fields over the two keys and the
    /// group flag. The flags witness the template's `Unencoded` (194 at
    /// `message_template.msg` 4353) — the one member of the family the
    /// circuit's plain `encode_payload` answers without an override.
    #[test]
    fn the_load_url_case_encodes_to_the_recording() {
        let cases: Vec<_> = packets()
            .into_iter()
            .filter(|(name, _, _)| name == "loadurl-basic")
            .collect();
        assert_eq!(cases.len(), 1, "the recording's `llLoadURL` case");
        let (name, inputs, recorded) = &cases[0];
        let request = UrlRequest {
            avatar: Uuid::nil(),
            object_name: text(value(inputs, "objectname", name)),
            object_id: key_of(inputs, "objectid", name),
            owner_id: key_of(inputs, "ownerid", name),
            group_owned: value(inputs, "group", name) == "1",
            message: text(value(inputs, "msg", name)),
            url: text(value(inputs, "url", name)),
        };
        let built = payload(&load_url(&request));
        assert_eq!(
            built.as_slice(),
            &recorded[6..],
            "{name}: the body is not the assembly's"
        );
        assert_eq!(
            recorded[0] & PacketFlags::ZEROCODED,
            0,
            "{name}: 3246 builds an Unencoded packet"
        );
        assert_ne!(recorded[0] & PacketFlags::RELIABLE, 0, "{name}: Task");
    }

    /// The three `llMapDestination` cases: options 0 and 1 carrying one `Flags`
    /// block and options 3 carrying none, which the assembly writes as a zero
    /// count byte. A fourth, `teleport-longname`, is read by the test below. The
    /// flags are the family's one override: the sender sets
    /// `Header.Zerocoded` by hand (3874) over a template that marks 195
    /// `Trusted Unencoded` (`message_template.msg` 4371), so the recorded
    /// packet is zero-coded while the generated message is not, and the
    /// circuit's arm has to force it the way the `ViewerTime` arm does.
    #[test]
    fn the_teleport_cases_encode_to_the_recording() {
        let mut seen = 0;
        for (name, inputs, recorded) in packets() {
            if !name.starts_with("teleport-options-") {
                continue;
            }
            seen += 1;
            let options: i32 = number(&inputs, "options", &name);
            let position: [f32; 3] = value(&inputs, "pos", &name)
                .split(';')
                .map(|component| {
                    component
                        .parse()
                        .unwrap_or_else(|error| panic!("case {name}'s position: {error}"))
                })
                .collect::<Vec<f32>>()
                .try_into()
                .unwrap_or_else(|_| panic!("case {name}'s position is not three numbers"));
            let request = TeleportRequest {
                avatar: Uuid::nil(),
                object_name: text(value(&inputs, "objname", &name)),
                sim_name: text(value(&inputs, "simname", &name)),
                position,
                options,
            };
            let packet = script_teleport_request(&request);
            assert_eq!(
                packet.options.len(),
                usize::from(options != OPTIONS_WITHOUT_BLOCK),
                "{name}: 3879's rule"
            );
            let built = payload(&packet);
            assert_eq!(
                built.as_slice(),
                &recorded[6..],
                "{name}: the body is not the assembly's"
            );
            assert_ne!(
                recorded[0] & PacketFlags::ZEROCODED,
                0,
                "{name}: 3874 sets Zerocoded by hand"
            );
        }
        assert_eq!(
            seen, 3,
            "the recording's three compared `llMapDestination` cases"
        );
    }

    /// The one input the recording's other packet cases cannot carry, and the
    /// reason the test above stops at three: a 300-character object name through
    /// `SendScriptTeleportRequest`. The template declares both teleport names
    /// `Variable 1` (`message_template.msg` 4371), a one-byte count in front of
    /// the array, and the sender hands that field the one-argument overload's
    /// whole array — 301 bytes, the input's UTF-8 length plus one — so the
    /// package writes 301 bytes under a count of 45, the length taken as a
    /// `byte`. Its own packet then desynchronizes: the sim name's count sits at
    /// 302, where a reader trusting the first would look at 46 and find more of
    /// the name.
    ///
    /// `Writer::var1` answers the same field by cutting at the count's own
    /// width, 255, which is its documented rule for every `Variable 1` field and
    /// the one `str_field` already feeds. The two answers are held side by side
    /// here rather than one answering for the other, and the divergence is
    /// recorded in `crates/ferroan-scene/entries/dialog-seats-q368.md` rather
    /// than ported: it belongs to a NuGet writer and not to the reference, so it
    /// is no bug-table row either.
    #[test]
    fn the_pin_wraps_the_one_byte_count_where_the_port_cuts() {
        // The lock, as the report's test takes it: the recorded case's 300-character
        // name raises `region.dialog-teleport-text` on the way through.
        let _limits = crate::parcels::limits_lock();
        let (name, inputs, recorded) = packets()
            .into_iter()
            .find(|(name, _, _)| name == "teleport-longname")
            .unwrap_or_else(|| panic!("the recording carries no `teleport-longname` case"));
        let mut id = Vec::new();
        msgs::ScriptTeleportRequest::ID.encode(&mut id);
        assert_eq!(
            &recorded[6..6 + id.len()],
            id.as_slice(),
            "{name}: the case is not the teleport packet"
        );
        let pin = &recorded[6 + id.len()..];

        let long = text(value(&inputs, "objname", &name));
        let array = long.len() + 1;
        assert_eq!(array, 301, "{name}: the one-argument overload caps nothing");
        assert!(
            long.as_bytes().iter().all(|byte| *byte == b't'),
            "{name}: the recorded input"
        );
        assert_eq!(
            pin[0], array as u8,
            "{name}: 301 taken as a byte, so a count of 45"
        );
        assert_ne!(
            pin[0], MAX_NAME_BYTES as u8,
            "{name}: the assembly does not cut what the port cuts"
        );
        assert!(
            pin[1..array].iter().all(|byte| *byte == b't'),
            "{name}: the whole array rides under the wrapped count"
        );
        assert_eq!(pin[array], 0, "{name}: the overload's one terminator byte");
        assert_eq!(
            pin[1 + array],
            9,
            "{name}: the sim name's count, past the array"
        );
        assert_eq!(
            pin[1 + usize::from(pin[0])],
            b't',
            "{name}: a reader that trusts the count lands inside the array"
        );

        let options: i32 = number(&inputs, "options", &name);
        let position: [f32; 3] = value(&inputs, "pos", &name)
            .split(';')
            .map(|component| {
                component
                    .parse()
                    .unwrap_or_else(|error| panic!("case {name}'s position: {error}"))
            })
            .collect::<Vec<f32>>()
            .try_into()
            .unwrap_or_else(|_| panic!("case {name}'s position is not three numbers"));
        let built = payload(&script_teleport_request(&TeleportRequest {
            avatar: Uuid::nil(),
            object_name: long,
            sim_name: text(value(&inputs, "simname", &name)),
            position,
            options,
        }));
        assert_eq!(
            &built[..id.len()],
            id.as_slice(),
            "{name}: the port's message number"
        );
        let ported = &built[id.len()..];
        assert_eq!(
            ported[0], MAX_NAME_BYTES as u8,
            "{name}: `Writer::var1` cuts at the count's own width"
        );
        assert!(
            ported[1..1 + MAX_NAME_BYTES]
                .iter()
                .all(|byte| *byte == b't'),
            "{name}: and keeps the first 255 bytes of the array"
        );
        assert_eq!(
            ported[1 + MAX_NAME_BYTES],
            9,
            "{name}: the sim name's count, the cut having taken the terminator with it"
        );
        assert_ne!(
            ported, pin,
            "{name}: the two answers disagree, and both are recorded here"
        );
    }

    /// The bounds inside the packets the recording carries no case for: a name
    /// past 255 on both `ScriptDialog` senders, the load URL's message and url
    /// past 255, and a group-owned flag true. The recording cuts the message
    /// and a label, and its one text-box case carries short names, so it has no
    /// long name, no long url and no group owner; those fields' bounds are
    /// witnessed here and nowhere else.
    #[test]
    fn the_bounds_bind_where_the_recording_carries_no_case() {
        // The lock, as the report's test takes it: the 600-character object name
        // below raises `region.dialog-teleport-text` on the way through.
        let _limits = crate::parcels::limits_lock();
        let long = "a".repeat(600);
        let dialog = script_dialog(&DialogRequest {
            avatar: Uuid::nil(),
            object_name: long.clone(),
            object_id: Uuid::nil(),
            owner_id: Uuid::nil(),
            owner_first: long.clone(),
            owner_last: long,
            message: String::new(),
            texture: Uuid::nil(),
            channel: 0,
            buttons: Vec::new(),
        });
        assert_eq!(
            dialog.data.object_name.len(),
            MAX_NAME_BYTES,
            "3265: the name cuts at 254 text bytes and the NUL"
        );
        assert_eq!(dialog.data.first_name, dialog.data.last_name);
        assert!(
            dialog.data.last_name[..254]
                .iter()
                .all(|byte| *byte == b'a')
        );
        assert_eq!(dialog.data.last_name[254], 0);
        assert!(
            dialog.buttons.is_empty(),
            "3272-3280: an empty walk writes a zero count and no blocks"
        );

        let wide = "a".repeat(600);
        let text_box = text_box_dialog(&TextBoxRequest {
            avatar: Uuid::nil(),
            message: String::new(),
            channel: 0,
            object_name: wide.clone(),
            object_id: Uuid::nil(),
            owner_id: Uuid::nil(),
            owner_first: wide.clone(),
            owner_last: wide,
        });
        assert_eq!(
            text_box.data.object_name.len(),
            MAX_NAME_BYTES,
            "13461: the object name cuts at 254 text bytes and the NUL"
        );
        assert_eq!(
            text_box.data.first_name.len(),
            MAX_NAME_BYTES,
            "13463: the resolved pair cuts on the rule the dialog's names take"
        );
        assert_eq!(text_box.data.last_name, text_box.data.first_name);
        assert_eq!(text_box.data.last_name[254], 0, "13464: and its terminator");

        let url = load_url(&UrlRequest {
            avatar: Uuid::nil(),
            object_name: String::new(),
            object_id: Uuid::nil(),
            owner_id: Uuid::nil(),
            group_owned: true,
            message: "m".repeat(300),
            url: "u".repeat(300),
        });
        assert_eq!(url.data.message.len(), MAX_NAME_BYTES, "3254");
        assert_eq!(url.data.url.len(), MAX_NAME_BYTES, "3255");
        assert!(
            url.data.owner_is_group,
            "3253: the flag passes through, and the recording's one case carries false"
        );

        let teleport = script_teleport_request(&TeleportRequest {
            avatar: Uuid::nil(),
            object_name: "t".repeat(600),
            sim_name: "s\0tail".to_owned(),
            position: [0.0; 3],
            options: 0,
        });
        assert_eq!(
            teleport.data.object_name.len(),
            TELEPORT_NAME_BYTES,
            "3875: the array stops at the width the wire's one-byte count keeps, \
             and not at the 601 the one-argument overload sizes from the whole text"
        );
        assert!(teleport.data.object_name.iter().all(|byte| *byte == b't'));
        assert_eq!(
            teleport.data.sim_name,
            vec![b's', 0, 0, 0, 0, 0, 0],
            "3876: under the width the NUL stops the content and the array keeps \
             the whole input's six UTF-8 bytes plus one, zero-filled past the stop"
        );
    }

    /// A `TeleportRequest` carrying one name in both of the fields 3875-3876
    /// write, so a test of the bound reads the same input on both.
    fn teleport_named(name: &str) -> TeleportRequest {
        TeleportRequest {
            avatar: Uuid::nil(),
            object_name: name.to_owned(),
            sim_name: name.to_owned(),
            position: [0.0; 3],
            options: 0,
        }
    }

    /// The bound is on the allocation and not on the field: for every input the
    /// two rules answer differently for, the packet the builder sends encodes to
    /// the bytes the uncapped rule's arrays encode to, and the two packets differ
    /// nowhere else — the only two fields this test swaps are the two names.
    /// `Writer::var1` writes `min(len, 255)` as the count and then that many
    /// bytes, so an array of 601 and the first 255 of it answer the same field.
    ///
    /// Both sides here are Ferroan's encoder and that is the point: the claim is
    /// about Ferroan's two rules and not about the reference, whose own writer
    /// the recording answers in `the_pin_wraps_the_one_byte_count_where_the_port_cuts`
    /// — it wraps the count where this cuts, and that divergence is recorded and
    /// not ported. What the sweep adds is the inputs the recording carries no
    /// case for: the width itself, one under and one over it, a multi-byte name
    /// straddling it, a name whose content stops at a NUL past it and one that
    /// begins with a NUL past it. A bound
    /// that cut the text instead of the array, or cut at a character boundary,
    /// reddens the multi-byte and NUL cases here.
    #[test]
    fn the_bound_moves_no_encoded_byte() {
        // The lock, as the report's test takes it: `ferroan_limit_hits_total` is
        // process-global and three tests in this module raise this id.
        let _limits = crate::parcels::limits_lock();

        let cases = [
            String::new(),
            "s".to_owned(),
            "a\0b".to_owned(),
            "t".repeat(TELEPORT_NAME_BYTES - 1),
            "t".repeat(TELEPORT_NAME_BYTES),
            "t".repeat(TELEPORT_NAME_BYTES + 1),
            "t".repeat(600),
            "é".repeat(200),
            format!("a\0{}", "é".repeat(300)),
            "s\0tail".to_owned(),
            format!("\0{}", "t".repeat(300)),
        ];
        for (index, name) in cases.iter().enumerate() {
            let bounded = script_teleport_request(&teleport_named(name));
            let mut uncapped = bounded.clone();
            uncapped.data.object_name = string_to_bytes_uncapped(name);
            uncapped.data.sim_name = string_to_bytes_uncapped(name);
            assert_eq!(
                payload(&bounded),
                payload(&uncapped),
                "case {index}, a name of {} UTF-8 bytes: the bound moved an \
                 encoded byte",
                name.len()
            );
        }

        // The two sides of the width, read off the array itself: under it the
        // rule answers what it always answered, at and over it the array stops.
        let under = script_teleport_request(&teleport_named(&"t".repeat(254)));
        assert_eq!(
            under.data.object_name.len(),
            255,
            "254 text bytes plus the terminator is the whole array"
        );
        let over = script_teleport_request(&teleport_named(&"t".repeat(255)));
        assert_eq!(
            over.data.object_name.len(),
            TELEPORT_NAME_BYTES,
            "255 text bytes make a 256-byte array, which stops at the width"
        );
    }

    /// The bound is enforced before the array exists and the cut is reported: a
    /// name the one-argument rule would have sized at a megabyte and one answers
    /// [`TELEPORT_NAME_BYTES`] here, a name under the width answers what the rule
    /// answers and reports nothing, the counter moves by two for the name
    /// past it — the packet carries two names and the builder bounds both — and
    /// a name past the width whose first character is a NUL reports the cut like
    /// any other, the rule having sized its array from the whole text and copied
    /// nothing into it.
    ///
    /// The reported numbers are the width and the array the rule would have
    /// sized, so a readout says what the field holds and what the script asked
    /// for rather than only that something was cut.
    #[test]
    fn the_cut_is_bounded_before_the_allocation_and_reported() {
        let _limits = crate::parcels::limits_lock();
        let megabyte = "t".repeat(1024 * 1024);

        let before = crate::parcels::limit_hits(REGION_DIALOG_TELEPORT_TEXT, "truncate");
        let bounded = script_teleport_request(&teleport_named(&megabyte));
        let after = crate::parcels::limit_hits(REGION_DIALOG_TELEPORT_TEXT, "truncate");

        assert_eq!(
            bounded.data.object_name.len(),
            TELEPORT_NAME_BYTES,
            "the array stops at the width the packet encodes"
        );
        assert_eq!(
            string_to_bytes_uncapped(&megabyte).len(),
            1024 * 1024 + 1,
            "the rule the bound narrows sizes its array from the whole text, \
             which is the allocation this test keeps out of the packet"
        );
        assert_eq!(
            after - before,
            2,
            "both of 3875-3876's names report the cut"
        );

        // Under the width nothing is cut and nothing is reported.
        let quiet = script_teleport_request(&teleport_named(&"t".repeat(254)));
        assert_eq!(
            crate::parcels::limit_hits(REGION_DIALOG_TELEPORT_TEXT, "truncate"),
            after,
            "a name at 254 text bytes is the whole array and reports nothing"
        );
        assert_eq!(quiet.data.object_name.len(), 255);
        assert_eq!(quiet.data.sim_name.len(), 255);

        // Past the width, an input whose first character is a NUL. The rule
        // sizes the array from the whole text and copies into it up to the first
        // NUL it has not passed, so this one is 302 zero bytes carrying nothing
        // and the bound narrows it: the cut is reported and the field holds the
        // width's worth of zero bytes. The encoded bytes are the same either way,
        // which `the_bound_moves_no_encoded_byte`'s ninth case holds; what the
        // bound keeps out of the packet is the rest of the allocation.
        let nul = script_teleport_request(&teleport_named(&format!("\0{}", "t".repeat(300))));
        assert_eq!(
            crate::parcels::limit_hits(REGION_DIALOG_TELEPORT_TEXT, "truncate"),
            after + 2,
            "a leading NUL is not the empty array, so a name past the width that \
             begins with one reports the cut like any other"
        );
        assert_eq!(nul.data.object_name.len(), TELEPORT_NAME_BYTES);
        assert!(nul.data.object_name.iter().all(|byte| *byte == 0));
        assert_eq!(nul.data.sim_name.len(), TELEPORT_NAME_BYTES);
        assert!(nul.data.sim_name.iter().all(|byte| *byte == 0));
    }
}
