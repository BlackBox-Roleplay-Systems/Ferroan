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
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Types/LSLList.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Framework/Culture.cs
//   Source/InWorldz.Phlox/Types/LSLList.cs
//   Source/OpenSim.Region.Framework/Interfaces/IDialogModule.cs
//   Source/OpenSim.Framework/IClientAPI.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The dialog door (Q367, P4.F3.4): the seam the frame's `llDialog`,
//! `llTextBox`, `llLoadURL` and `llMapDestination` handlers reach the region's
//! dialog module and viewer sends through.
//!
//! The crate direction puts both out of the frame's reach — the region depends
//! on the scene, not the other way round — so the frame owns the trait and an
//! implementation is installed over it, the way Q369's
//! [`InstantMessageDoor`](crate::instant_message) waits for P4.30's transport.
//! P4.F3.4a (Q368) installs the first one:
//! [`crate::dialog_seats::production`] is a door that writes the family's four
//! sends to the seated viewer's own feed, and `scene_open` opens every scene
//! with it, so a shipped region reaches the viewer the pin's
//! `ControllingClient` reaches and the pin's dialog module never enters into.
//! The scene still runs the pin's null cases for a scene with no door over it —
//! `RequestModuleInterface<IDialogModule>()` answering null
//! (`LSLSystemAPI.cs` 1779-1780, 17541-17545 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a) for the two module calls, and the
//! avatar's absent client for the two direct sends — which is the stance the
//! recording's moduleless sections run and what an avatar the region holds no
//! viewer for gets whatever the door is.
//!
//! The pin reaches two interfaces, and the handler keeps the two gates apart:
//! `llTextBox` and `llLoadURL` gate on the dialog module (the missing module
//! is `llTextBox`'s first return, before the key is read, and `llLoadURL`'s
//! send gate), while `llDialog` and `llMapDestination` gate on the avatar's
//! presence and reach its client directly (`sp.ControllingClient?.SendDialog`,
//! 1764-1773, and `avatar.ControllingClient.SendScriptTeleportRequest`,
//! 17519-17526). One trait carries all four calls because one installed door
//! serves them: the module methods' implementation is the region's dialog
//! module and the client methods' is the avatar's circuit, and Q368's packets
//! are the wire both land on.
//!
//! The trait carries the fields the bodies build and none of the pin's own
//! types, so the frame never names a region type. The conversions and the
//! walk the bodies make before they build are here too, beside the bound id
//! the text box's cut reports: the 1024-character message cut
//! ([`cap_text_box_message`]), the owner name's split ([`split_owner_name`])
//! and the button-label walk ([`render_button_labels`]), and the handler in
//! `frame.rs` cites the pin's lines for the rest.
//!
//! The recordings are `fixtures/script-oracle/dialog.txt` and
//! `fixtures/script-oracle/map.txt`, written by `tools/script-oracle` from a
//! real Phlox engine on the pin with a recording dialog module and a recording
//! client installed, and replayed by
//! `crates/ferroan-scene/src/frame/tests/dialog_replay.rs` and
//! `map_replay.rs`.

use std::borrow::Cow;
use std::fmt;

use ferroan_diag::{Action, Hit, Kind, SCRIPT_TEXT_BOX_CHARS, hit};
use ferroan_scripting::{ListValue, strict_utf8_text_with_unpaired};
use uuid::Uuid;

/// The characters `llTextBox`'s message may carry: the pin's own cut at
/// `LSLSystemAPI.cs` 1785 (`message.Length > 1024` -> `Substring(0, 1024)`),
/// which counts UTF-16 code units — .NET `string.Length` — and not bytes. A
/// message at the cap is whole; one over is cut at the unit, and a supplementary
/// character the cut would split leaves its high unit behind, which .NET's own
/// UTF-8 encoding answers as U+FFFD and [`String::from_utf16_lossy`] answers
/// the same, so the two texts the door and the recording carry agree. The cut
/// reports a truncate on `script.text-box-chars`; the pin cuts silently.
pub(crate) const TEXT_BOX_MESSAGE_UNITS: usize = 1024;

/// Phlox `llTextBox`'s message cut (1785): UTF-16 code units counted, the cut
/// taken at units, and the result read back as text. A message at or under the
/// cap crosses as itself.
pub(crate) fn cap_text_box_message(message: &str) -> Cow<'_, str> {
    let units = message.encode_utf16().count();
    if units <= TEXT_BOX_MESSAGE_UNITS {
        return Cow::Borrowed(message);
    }
    let observed = u64::try_from(units).unwrap_or(u64::MAX);
    let configured = u64::try_from(TEXT_BOX_MESSAGE_UNITS).unwrap_or(u64::MAX);
    hit(&Hit {
        id: SCRIPT_TEXT_BOX_CHARS,
        kind: Kind::Hard,
        configured,
        observed,
        action: Action::Truncate,
        route: "text-box",
        agent_id: None,
    });
    let cut: Vec<u16> = message
        .encode_utf16()
        .take(TEXT_BOX_MESSAGE_UNITS)
        .collect();
    Cow::Owned(String::from_utf16_lossy(&cut))
}

/// The pin's owner-name split (`LSLSystemAPI.cs` 1753-1755): the owner
/// presence's `Name` — `String.Format("{0} {1}", Firstname, Lastname)`
/// (`ScenePresence.cs` 1202) — split on a space, the first name the first part
/// and the last name the second when there is one. .NET's `Split(' ')` keeps
/// the empty parts a doubled or trailing space produces, and this does the
/// same: `"A  B"` answers `("A", "")` and `" A"` `("", "A")`, as the pin's
/// `parts[0]` and `parts.Length > 1 ? parts[1] : ""` read them.
#[must_use]
pub(crate) fn split_owner_name(name: &str) -> (String, String) {
    let mut parts = name.split(' ');
    let first = parts.next().unwrap_or("").to_owned();
    let last = parts.next().unwrap_or("").to_owned();
    (first, last)
}

/// The engine's text crossed to the .NET string the pin holds: Q364's rule
/// (`strict_utf8_text` — the lone-surrogate form becomes U+FFFD, matching
/// .NET's UTF-8 decoder), then read as text. The dialog family's text
/// arguments and button labels cross it, and so do the parcel-media and
/// SIP media arguments, the prim parameters' rule text, Q364's text-box
/// message and URL caps, and — Q450f's — the inventory name `llRezObject` and
/// `llRezAtRoot` look up, which is compared ordinally against a stored
/// `TaskInventoryItem.Name` and so cannot be read lossily without losing a
/// code point the engine had already split.
///
/// That list is the family the rule was widened for and not a claim about the
/// crate's other text arguments. Several read a name argument with
/// `String::from_utf8_lossy` alone and then compare it ordinally against a
/// stored item name, so a name a script *built* one UTF-16 unit at a time
/// misses there exactly as it did at `llRezObject` before this row: Q447's six
/// inventory getters, the seven linkset inventory handlers, and the notecard,
/// GLTF, animation, terrain and inventory-edit lookups beside them — with
/// `prim_params.rs`'s own `element_to_string` sitting next to `rule_text`'s
/// strict read of the same value. `docs/found/Q450f.md` carries the census
/// with every site named and the three that are strict already; the fix at
/// each is this same read.
///
/// [`strict_text_and_unpaired`] below is the same read and the one figure the
/// bytes cannot carry beside it, which the two bound rez calls need and no other
/// consumer of this family does: every other argument here is compared, stored or
/// shouted, and not looked up against a name a script can cut in half.
pub(crate) fn strict_text(bytes: &[u8]) -> String {
    strict_text_and_unpaired(bytes).0
}

/// [`strict_text`], and whether any of the replacement characters it answered
/// came from an **unpaired** UTF-16 unit and not from a genuine U+FFFD
/// ([`ferroan_scripting::strict_utf8_text_with_unpaired`], whose walk is the
/// whole of it and whose doc carries the reason). The flag belongs to the caller
/// that compares the text ordinally against a stored name: a Rust `String` holds
/// no unpaired unit, so a name whose replacements came from one matches no row,
/// and `script_rez.rs`'s `find_inventory_item` answers `None` on it and takes
/// `RezChecked` 6472-6477's miss, its shout and its 100 ms with it. Q450f's
/// tenth and eleventh script-oracle sections, `lone` and `genuine`, are the two
/// witnesses, and `docs/found/Q450f.md` records the clause the read alone
/// falsified: that what is left lossy matches no stored name either.
pub(crate) fn strict_text_and_unpaired(bytes: &[u8]) -> (String, bool) {
    let (text, unpaired) = strict_utf8_text_with_unpaired(bytes);
    (String::from_utf8_lossy(&text).into_owned(), unpaired)
}

/// The pin's button bound (`LSLSystemAPI.cs` 1731): a list over twelve
/// elements is refused before any label reads.
pub(crate) const MAX_BUTTONS: usize = 12;

/// The pin's label bound (1740): `label.Length > 24` counts UTF-16 code
/// units — .NET `string.Length` — so a supplementary character is the two
/// units it is.
pub(crate) const MAX_LABEL_UNITS: usize = 24;

/// The button an empty list becomes (1744): the pin's one `OK`, uppercase.
/// YEngine's `Ok` is the recorded divergence (docs/found/Q367.md), not this.
pub(crate) const OK_LABEL: &str = "OK";

/// Why the pin's label walk refused the dialog (1731-1743), each a `LSLError`
/// shout and a return with no sleep. The handler composes the shout; the walk
/// itself is here so its rules carry unit tests of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LabelRefusal {
    /// Over [`MAX_BUTTONS`] elements (1731).
    TooMany,
    /// A label that read as empty, the null element's `?? string.Empty`
    /// (1738) included (1739).
    Blank,
    /// A label over [`MAX_LABEL_UNITS`] UTF-16 units (1740).
    TooLong,
}

impl LabelRefusal {
    /// The `LSLError` message the pin shouts for this refusal (1731, 1739 and
    /// 1740), without the `LSL Runtime Error: ` the wrapper adds (277).
    #[must_use]
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::TooMany => "No more than 12 buttons can be shown",
            Self::Blank => "button label cannot be blank",
            Self::TooLong => "button label cannot be longer than 24 characters",
        }
    }
}

/// The label walk (1733-1744): every element rendered, every blank and
/// over-length label refused, and an empty list's one `OK`. The rendering is
/// the pin's `o?.ToString()` per element kind:
///
/// * a text element is its text, crossed as [`strict_text`] reads it;
/// * a key element is its text — Phlox's lists hold keys as strings
///   (`LSLSystemAPI.cs` 16128-16129), so the engine's key text is the label;
/// * an integer element is its decimal text;
/// * a float element is .NET's `float.ToString()` — shortest round trip,
///   `NaN`, and the en-US infinity symbols `∞` and `-∞`, which is what every
///   .NET runtime answers under the culture the pin's own server sets
///   (`Culture.cs` 84) — and Rust's spelling at the exponent edges (`1e20` is
///   .NET's `1E+20`), the divergence docs/found/Q367.md records;
/// * a vector and a rotation are the OpenMetaverse `<x, y, z>` and
///   `<x, y, z, w>` frames the project's own crossing records
///   (`executor.cpp`'s element-to-string note), with the float spelling above;
/// * a nested list is the pin's `LSLList.ToString()` (`Types/LSLList.cs`
///   212-225): `[` the members' renderings joined with `,` and `]`, a null
///   member appending nothing between the commas.
pub(crate) fn render_button_labels(buttons: &[ListValue]) -> Result<Vec<String>, LabelRefusal> {
    if buttons.len() > MAX_BUTTONS {
        return Err(LabelRefusal::TooMany);
    }
    let mut labels = Vec::with_capacity(buttons.len());
    for element in buttons {
        let label = render_label(element);
        if label.is_empty() {
            return Err(LabelRefusal::Blank);
        }
        if label.encode_utf16().count() > MAX_LABEL_UNITS {
            return Err(LabelRefusal::TooLong);
        }
        labels.push(label);
    }
    if labels.is_empty() {
        labels.push(OK_LABEL.to_owned());
    }
    Ok(labels)
}

/// One element's rendering, `o?.ToString()` (1738). The recursion is bounded
/// by the engine's own list-depth charge (`script.scene-list-depth`), so the
/// walk cannot outrun the stack on a list the bridge admitted.
fn render_label(element: &ListValue) -> String {
    match element {
        ListValue::Null => String::new(),
        ListValue::Text(bytes) | ListValue::Key(bytes) => strict_text(bytes),
        ListValue::Int(value) => value.to_string(),
        ListValue::Float(value) => dotnet_float_text(*value),
        ListValue::Vector(xyz) => format!(
            "<{}, {}, {}>",
            dotnet_float_text(xyz[0]),
            dotnet_float_text(xyz[1]),
            dotnet_float_text(xyz[2])
        ),
        ListValue::Rotation(xyzw) => format!(
            "<{}, {}, {}, {}>",
            dotnet_float_text(xyzw[0]),
            dotnet_float_text(xyzw[1]),
            dotnet_float_text(xyzw[2]),
            dotnet_float_text(xyzw[3])
        ),
        ListValue::List(nested) => {
            let mut text = String::from("[");
            for (position, member) in nested.iter().enumerate() {
                if position != 0 {
                    text.push(',');
                }
                text.push_str(&render_label(member));
            }
            text.push(']');
            text
        }
    }
}

/// The label walk's float spelling: Rust's shortest round trip in the fixed
/// region, `NaN` and `-0` for the values every culture spells alike, and the
/// en-US infinity symbols `∞` and `-∞`. Those two are the pin's law and not
/// the harness's: the pin's server sets the culture itself —
/// `Source/OpenSim.Framework/Culture.cs` 84 builds
/// `new CultureInfo("en-US", false)` and 99-107 put it on the thread and as
/// `DefaultThreadCurrentCulture`, "to make string processing of numbers
/// simpler" — so a Tranquillity server always answers the symbols, which is
/// what `ferroan-format`'s number renderer answers and what `ferroan-client`'s
/// estate-owner message refuses to read as anything else. The pin switches to
/// scientific below an exponent of -4 and at or above 9 for the `Single` it
/// boxes an LSL float as (`1E-05`, `9.999999E-05`, `1E+09`, `1E+20`,
/// `3.4E+38`); this answers Rust's positional spelling at those edges
/// (`0.00001`, `0.00009999999`, `1000000000`,
/// `100000000000000000000`, `340000000000000000000000000000000000000`), and
/// at the boundaries the two spell alike — `0.0001`, `12345678`, `123456790`
/// for `123456789`, `100000000` for `1e8` — it matches the pin. Every edge
/// and boundary is measured at the runtime the oracle builds with (10.0.15)
/// and pinned by `the_label_walk_is_the_pins`; the exponent divergences are
/// recorded in docs/found/Q367.md (F7). No label the row's recording sends
/// reaches one.
fn dotnet_float_text(value: f32) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        let symbol = if value.is_sign_negative() {
            "-∞"
        } else {
            "∞"
        };
        return symbol.to_owned();
    }
    format!("{value}")
}

/// Why a door call did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorError {
    /// A bound the module or the send refused and reported under its own limit
    /// id. Ferroan's bound and not the pin's — the pin's module methods
    /// (`IDialogModule.cs` 165-166, 201-202 at Pin10) and its two client sends
    /// bound nothing — so the handler answers the refusal and the script
    /// stops, the frame's established shape for a bound (Q369's
    /// [`InstantMessageDoorError`](crate::instant_message::DoorError)). Nothing
    /// the bodies build reaches one in this row: the text box's message is cut
    /// to [`TEXT_BOX_MESSAGE_UNITS`] units before the door runs, and every
    /// other field is bounded by the scene call's own ids —
    /// `script.chunk-bytes` on the text slots and `script.scene-list-bytes` /
    /// `script.scene-list-depth` on the button list.
    Bound,
}

impl fmt::Display for DoorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bound => write!(
                f,
                "the dialog module or the viewer send refused on one of its bounds"
            ),
        }
    }
}

/// The dialog `llDialog`'s send builds (1764-1773): `SendDialog`'s nine fields
/// (`IClientAPI.cs` 1259-1260 at Pin10), with the texture the body writes as
/// `UUID.Zero` (1771 — "dialogs don't use a texture") and the buttons the
/// label walk rendered (1733-1744, the empty list's one `OK` included).
#[derive(Clone, Debug, PartialEq)]
pub struct DialogRequest {
    /// The avatar the dialog goes to — the parsed first argument (1730).
    pub avatar: Uuid,
    /// `m_host.Name` (1765).
    pub object_name: String,
    /// `m_host.UUID` (1766) — the part's, not the script's item.
    pub object_id: Uuid,
    /// `m_host.OwnerID` (1767).
    pub owner_id: Uuid,
    /// `ownerFirst` (1768): the owner presence's name split, or the account
    /// service's first name. Ferroan reads the presence here and answers the
    /// empty the pin's null-account answer gives when no presence holds the
    /// owner (1759-1761); Q368's owner-name reach serves `llTextBox` alone and
    /// [D-Q368](../../../docs/decisions/D-Q368-the-text-box-owner-name-leaves-the-frame.md)
    /// registers why `llDialog`'s inline fallback is not run from this thread.
    pub owner_first: String,
    /// `ownerLast` (1769), as [`split_owner_name`] reads it.
    pub owner_last: String,
    /// `message` (1770) — the pin's body length-checks nothing here.
    pub message: String,
    /// `textureID` (1771): always the zero key, the body's own `UUID.Zero`.
    pub texture: Uuid,
    /// `ch` (1772): the call's fourth argument.
    pub channel: i32,
    /// `buttonlabels` (1773): the rendered labels, at most twelve.
    pub buttons: Vec<String>,
}

/// The dialog `llTextBox`'s send builds (1786): the six-argument
/// `SendTextBoxToUser` overload (`IDialogModule.cs` 201-202 at Pin10), with
/// the message cut at [`TEXT_BOX_MESSAGE_UNITS`] (1785). That overload is the
/// gated one. `DialogModule.SendTextBoxToUser` (166-178) sends only when the
/// target presence exists *and* `GetOwnerName` (120-129, over
/// `SceneObjectGroup.GetOwnerName` 6973-6998) resolves the owner's name, and
/// the pair it resolved is what `SendTextBoxRequest` (13463-13464) writes.
#[derive(Clone, Debug, PartialEq)]
pub struct TextBoxRequest {
    /// The avatar the text box goes to — the parsed first argument, never the
    /// zero key (1782-1784 gate it off).
    pub avatar: Uuid,
    /// `message` (1786), after the cut.
    pub message: String,
    /// `chatChannel` (1786): the call's third argument.
    pub channel: i32,
    /// `name` (1786): `m_host.Name`.
    pub object_name: String,
    /// `objectid` (1786): `m_host.UUID`.
    pub object_id: Uuid,
    /// `ownerid` (1786): `m_host.OwnerID`.
    pub owner_id: Uuid,
    /// `ownerFirstName` (13463): the pair `GetOwnerName` resolved.
    /// `SceneObjectGroup.GetOwnerName` (6973-6998 at Pin10) answers an empty
    /// first name and the group's name as the last for a group-owned root, and
    /// the account service's pair otherwise. Q368 runs that lookup off the
    /// frame thread: `Scene::scene_text_box` posts the send as an
    /// [`crate::owner_names::OwnerNameJob`] and
    /// `Scene::deliver_text_box_owner_name` builds this request on the answer
    /// and sends nothing when the answer carries no pair, so a request that
    /// reaches the door always carries a name the region resolved and never the
    /// two empties.
    pub owner_first: String,
    /// `ownerLastName` (13464), as above.
    pub owner_last: String,
}

/// The dialog `llLoadURL`'s send builds (17542-17545): `SendUrlToUser`
/// (`IDialogModule.cs` 165-166 at Pin10), with the body's `false` group-owned
/// flag and no cut of its own on the message or the URL.
#[derive(Clone, Debug, PartialEq)]
pub struct UrlRequest {
    /// The avatar the URL goes to — the parsed first argument (17542).
    pub avatar: Uuid,
    /// `objectName` (17543): `m_host.Name`.
    pub object_name: String,
    /// `objectID` (17543): `m_host.UUID`.
    pub object_id: Uuid,
    /// `ownerID` (17543): `m_host.OwnerID`.
    pub owner_id: Uuid,
    /// `groupOwned` (17544): the body's `false`.
    pub group_owned: bool,
    /// `message` (17544).
    pub message: String,
    /// `url` (17544): the call's third argument.
    pub url: String,
}

/// The dialog `llMapDestination`'s send builds (17526):
/// `SendScriptTeleportRequest` (`IClientAPI.cs` 1426 at Pin10), the overload
/// whose comment is "lookat does nothing" — the body drops `look_at` — with
/// the body's options 0.
#[derive(Clone, Debug, PartialEq)]
pub struct TeleportRequest {
    /// The avatar the map opens for — the detect record's parsed key or the
    /// wearer the attachment fallback names (17505-17515), never the zero key.
    pub avatar: Uuid,
    /// `objName` (17526): `m_host.Name`.
    pub object_name: String,
    /// `simName` (17526): the call's first argument.
    pub sim_name: String,
    /// `pos` (17526): the call's second argument.
    pub position: [f32; 3],
    /// `options` (17526): the body's 0.
    pub options: i32,
}

/// The door the frame's four dialog-family handlers run through (Q367).
///
/// The implementation runs on the frame thread: the scene-call handler runs
/// inside the frame's request loop while the calling script thread waits. It
/// must not block on the script thread, and the pin's bodies give it nothing
/// to wait for — `SendDialog` (1764-1773) and `SendTextBoxToUser` (1786) are
/// sends with no answer the body reads, `SendUrlToUser` (17542-17545) likewise,
/// and `SendScriptTeleportRequest` (17526) returns nothing into the call the
/// body wraps in its `NullReferenceException` guard (17528-17533), which this
/// trait's own fault stands in for: a door that refuses answers [`DoorError`],
/// and the handler stops the script the frame's established bound shape does.
pub trait DialogDoor: Send + Sync {
    /// `IClientAPI.SendDialog(objectname, objectID, ownerID, ownerFirstName,
    /// ownerLastName, msg, textureID, ch, buttonlabels)` (`IClientAPI.cs`
    /// 1259-1260 at Pin10) — `llDialog`'s send, texture the zero key.
    fn send_dialog(&self, request: &DialogRequest) -> Result<(), DoorError>;

    /// `IClientAPI.SendTextBoxRequest(message, chatChannel, name, objectID,
    /// ownerID, ownerFirstName, ownerLastName, objectid)` (`IClientAPI.cs`
    /// 13455-13484 at Pin10) — `llTextBox`'s send, the message after the cut,
    /// written to `session`.
    ///
    /// The session is the target's own feed, and the caller hands it over rather
    /// than the door resolving one: the pin's gated
    /// `DialogModule.SendTextBoxToUser` (166-178) reads `GetScenePresence` at
    /// 169 and writes through **that** `sp.ControllingClient` at 174-175, so the
    /// presence is settled before the owner-name lookup at 172 and the send
    /// reaches the client it found, not whichever one holds the key later.
    /// Q368's review round found the other shape: a call issued with its target
    /// absent queued a job, and a viewer seated while the lookup ran was chosen
    /// by uuid on the answer and received a box Pin10 sends to no one
    /// (`DialogModule.cs` 169-175). `Scene::scene_text_box` therefore gates on
    /// the seat registry at the call and carries the feed it found to
    /// [`crate::owner_names::OwnerNameJob`]'s answer, and this is the write that
    /// reaches it. The other three family sends run inside their call, where the
    /// pin resolves and writes in one body, and keep taking no session.
    fn send_text_box_request(
        &self,
        request: &TextBoxRequest,
        session: &std::sync::Arc<crate::terse::ViewerFeed>,
    ) -> Result<(), DoorError>;

    /// `IDialogModule.SendUrlToUser(avatarID, objectName, objectID, ownerID,
    /// groupOwned, message, url)` (`IDialogModule.cs` 165-166 at Pin10) —
    /// `llLoadURL`'s send.
    fn send_url_to_user(&self, request: &UrlRequest) -> Result<(), DoorError>;

    /// `IClientAPI.SendScriptTeleportRequest(objName, simName, pos, options)`
    /// (`IClientAPI.cs` 1426 at Pin10) — `llMapDestination`'s send, options 0.
    fn send_script_teleport_request(&self, request: &TeleportRequest) -> Result<(), DoorError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cut is the pin's at its own unit: a message at the cap is whole,
    /// one unit over is cut at 1024, and the cut counts UTF-16 units — a
    /// supplementary character is two — so a handler that counted characters
    /// or bytes reads a different text on the recording's over-cap case. The
    /// report rides the id, as the instant-message cut's test takes it.
    #[test]
    fn the_message_cut_is_the_pins() {
        // The lock, as the give queue's bound tests take it:
        // `ferroan_limit_hits_total` is process-global and cargo runs one
        // binary's tests in parallel, and the tests below raise this id.
        let _limits = crate::parcels::limits_lock();

        let exact = "a".repeat(TEXT_BOX_MESSAGE_UNITS);
        assert_eq!(
            cap_text_box_message(&exact),
            exact.as_str(),
            "1024 units is the cap, not over it"
        );

        let over = "a".repeat(TEXT_BOX_MESSAGE_UNITS + 1);
        let cut = cap_text_box_message(&over);
        assert_eq!(
            cut.len(),
            TEXT_BOX_MESSAGE_UNITS,
            "1025 units is cut to 1024"
        );
        assert_eq!(cut, "a".repeat(TEXT_BOX_MESSAGE_UNITS));

        // 1023 ASCII characters and one two-byte character: 1024 units, whole.
        // A byte-counting cut would cut this text and a unit-counting one
        // would not, which is what the recording's at-cap section says.
        let two_byte = format!("{}é", "a".repeat(TEXT_BOX_MESSAGE_UNITS - 1));
        assert_eq!(
            cap_text_box_message(&two_byte).as_ref(),
            two_byte.as_str(),
            "1024 UTF-16 units over 1024 UTF-8 bytes stays whole"
        );

        // 1023 ASCII characters and one supplementary character: 1025 units,
        // cut at the unit the pair opens on. The pin's `Substring(0, 1024)`
        // keeps the lone high unit and .NET's own UTF-8 encoding answers it
        // as U+FFFD, which the lossy read below answers the same.
        let split = format!("{}🦊", "a".repeat(TEXT_BOX_MESSAGE_UNITS - 1));
        assert_eq!(split.encode_utf16().count(), TEXT_BOX_MESSAGE_UNITS + 1);
        let cut = cap_text_box_message(&split);
        assert_eq!(
            cut,
            format!("{}{}", "a".repeat(TEXT_BOX_MESSAGE_UNITS - 1), '\u{fffd}'),
            "the cut leaves the split pair's replacement, as the pin's encoding does"
        );
    }

    /// The cut's own readout: a message at the cap is not a hit, one over the
    /// cap reports exactly one truncate on `script.text-box-chars`, as the
    /// instant-message cut's bound test takes its two ids — a handler that
    /// cut without reporting, or reported on another bound's id, reads a
    /// different counter.
    #[test]
    fn the_cut_reports_its_own_bound() {
        let _limits = crate::parcels::limits_lock();
        let before = crate::parcels::limit_hits(SCRIPT_TEXT_BOX_CHARS, "truncate");

        let exact = "a".repeat(TEXT_BOX_MESSAGE_UNITS);
        let _ = cap_text_box_message(&exact);
        assert_eq!(
            crate::parcels::limit_hits(SCRIPT_TEXT_BOX_CHARS, "truncate"),
            before,
            "a message at the cap is not a hit"
        );

        let _ = cap_text_box_message(&"a".repeat(TEXT_BOX_MESSAGE_UNITS + 1));
        assert_eq!(
            crate::parcels::limit_hits(SCRIPT_TEXT_BOX_CHARS, "truncate"),
            before + 1,
            "a message over the cap reports one truncate"
        );
    }

    /// The split is the pin's on the space-joined name, empty parts included
    /// (1753-1755): the doubled space's empty second part and the leading
    /// space's empty first part read as the pin's `parts[0]` and
    /// `parts.Length > 1 ? parts[1] : ""` read them.
    #[test]
    fn the_owner_name_split_is_the_pins() {
        assert_eq!(
            split_owner_name("Testfirstname Testlastname"),
            ("Testfirstname".to_owned(), "Testlastname".to_owned())
        );
        assert_eq!(
            split_owner_name("Onepart"),
            ("Onepart".to_owned(), String::new())
        );
        assert_eq!(
            split_owner_name(""),
            (String::new(), String::new()),
            "the empty name answers two empty names, as the pin's split of \"\" does"
        );
        assert_eq!(
            split_owner_name("First  Last"),
            ("First".to_owned(), String::new()),
            "the doubled space's empty part is the pin's parts[1]"
        );
        assert_eq!(
            split_owner_name(" First"),
            (String::new(), "First".to_owned()),
            "the leading space's empty part is the pin's parts[0]"
        );
        assert_eq!(
            split_owner_name("A B C"),
            ("A".to_owned(), "B".to_owned()),
            "the pin reads parts[1], not the tail"
        );
    }

    /// The walk is the pin's (1731-1744), and its unit cases are the
    /// mutation witnesses: a walk that counted characters instead of UTF-16
    /// units answers `Ok` for the twenty-four foxes, one that read the twelve
    /// bound after the first label answers differently on a thirteen-element
    /// list, and one that dropped the empty list's `OK` answers an empty vec.
    #[test]
    fn the_label_walk_is_the_pins() {
        // The empty list's one OK — the pin's uppercase (1744).
        assert_eq!(render_button_labels(&[]), Ok(vec![OK_LABEL.to_owned()]));

        // Twelve is the bound, not over it (1731); thirteen refuses.
        let twelve = vec![ListValue::Text(b"One".to_vec()); 12];
        assert_eq!(
            render_button_labels(&twelve),
            Ok(vec!["One".to_owned(); 12]),
            "twelve elements are the bound"
        );
        let mut thirteen = twelve.clone();
        thirteen.push(ListValue::Text(b"Thirteen".to_vec()));
        assert_eq!(render_button_labels(&thirteen), Err(LabelRefusal::TooMany));

        // The null element's `?? string.Empty` (1738) reads as blank, as the
        // empty text does (1738-1740).
        assert_eq!(
            render_button_labels(&[ListValue::Null]),
            Err(LabelRefusal::Blank)
        );
        assert_eq!(
            render_button_labels(&[ListValue::Text(Vec::new())]),
            Err(LabelRefusal::Blank)
        );

        // Twenty-four units is the bound (1740): twenty-four ASCII characters
        // are whole and twenty-five refuse; twenty-four foxes — forty-eight
        // units — refuse, which a character-counting walk answers `Ok` for.
        let twenty_four = "a".repeat(MAX_LABEL_UNITS);
        assert_eq!(
            render_button_labels(&[ListValue::Text(twenty_four.clone().into_bytes())]),
            Ok(vec![twenty_four])
        );
        assert_eq!(
            render_button_labels(&[ListValue::Text(
                "a".repeat(MAX_LABEL_UNITS + 1).into_bytes()
            )]),
            Err(LabelRefusal::TooLong)
        );
        assert_eq!(
            render_button_labels(&[ListValue::Text("🦊".repeat(MAX_LABEL_UNITS).into_bytes())]),
            Err(LabelRefusal::TooLong),
            "twenty-four foxes are forty-eight units, over the bound"
        );

        // The float's largest divergent edge crosses this bound, and it is the
        // one place the spelling changes the outcome and not only the label's
        // text: `3.4e38` renders thirty-nine units here and refuses, where the
        // pin's `3.4E+38` is seven and the dialog goes out. The divergence and
        // its consequence are recorded in
        // `docs/decisions/D-Q367-the-float-label-edge-crosses-the-bound.md` and
        // in docs/found/Q367.md's F18. The other four divergent edges stay
        // inside the bound, so `1e20` sends a twenty-one-unit label whose text
        // is not the pin's. Both sides of the boundary are pinned here and not
        // only through the helper below: the first assertion is the one a port
        // of the pin's switch reddens, and the second the one a widened bound
        // reddens.
        assert_eq!(
            render_button_labels(&[ListValue::Float(3.4e38)]),
            Err(LabelRefusal::TooLong),
            "thirty-nine units is over the bound, where the pin's seven send"
        );
        assert_eq!(
            render_button_labels(&[ListValue::Float(1e20)]),
            Ok(vec!["100000000000000000000".to_owned()]),
            "twenty-one units is inside the bound, so this edge sends and its text differs"
        );

        // The element renderings (1738's `o?.ToString()`): the integer's
        // decimal, the float's shortest round trip, the key's text — Phlox's
        // lists hold keys as strings (16128-16129) — and the two frames. The
        // key stays inside the twenty-four-unit bound: the walk bounds the
        // rendering, so a full UUID's thirty-six units are the TooLong case
        // above, and a key that long as a label refuses like any other.
        assert_eq!(
            render_button_labels(&[
                ListValue::Int(-7),
                ListValue::Float(2.5),
                ListValue::Key(b"6503f925-5925-4ab1".to_vec()),
            ]),
            Ok(vec![
                "-7".to_owned(),
                "2.5".to_owned(),
                "6503f925-5925-4ab1".to_owned(),
            ])
        );
        assert_eq!(
            render_button_labels(&[ListValue::Vector([1.5, 0.0, -2.0])]),
            Ok(vec!["<1.5, 0, -2>".to_owned()])
        );
        assert_eq!(
            render_button_labels(&[ListValue::Rotation([0.0, 0.0, 0.0, 1.0])]),
            Ok(vec!["<0, 0, 0, 1>".to_owned()])
        );
        // The infinity symbols through the production walk and not only
        // through the helper: a button list whose two floats are infinite, and
        // a rotation whose z is, each inside the twenty-four-unit bound.
        assert_eq!(
            render_button_labels(&[
                ListValue::Float(f32::INFINITY),
                ListValue::Float(f32::NEG_INFINITY),
            ]),
            Ok(vec!["∞".to_owned(), "-∞".to_owned()])
        );
        assert_eq!(
            render_button_labels(&[ListValue::Rotation([0.0, 0.0, f32::INFINITY, 0.0])]),
            Ok(vec!["<0, 0, ∞, 0>".to_owned()])
        );
        // The nested list's `[a,b]` spelling (LSLList.ToString, 212-225): a
        // null member appends nothing between the commas.
        assert_eq!(
            render_button_labels(&[ListValue::List(vec![
                ListValue::Text(b"a".to_vec()),
                ListValue::Null,
                ListValue::Int(7),
            ])]),
            Ok(vec!["[a,,7]".to_owned()])
        );

        // The float's special spellings: NaN and -0 are .NET's under every
        // culture, and the infinities are the en-US symbols the pin's runtime
        // answers, its own server setting that culture (`Culture.cs` 84;
        // docs/found/Q367.md, F7, measured at runtime 10.0.15).
        assert_eq!(dotnet_float_text(f32::INFINITY), "∞");
        assert_eq!(dotnet_float_text(f32::NEG_INFINITY), "-∞");
        assert_eq!(dotnet_float_text(f32::NAN), "NaN");
        assert_eq!(dotnet_float_text(-0.0), "-0");

        // The exponent edges, both sides' spellings pinned. The pin's runtime
        // answers scientific below an exponent of -4 and at or above 9 for
        // the Single it boxes an LSL float as — 1E-05, 9.999999E-05, 1E+09,
        // 1E+20 and 3.4E+38 where these answer Rust's positional spelling —
        // and the switch is not the type's default precision of 7: 12345678
        // (exponent 7) is fixed at the pin. The boundaries the two spell
        // alike stay fixed on both sides: 0.0001, 12345678, 123456790 for
        // 123456789 and 100000000 for 1e8. No recorded label reaches an
        // edge; the divergences are F7's, measured, and a change to either
        // side reddens one of these.
        assert_eq!(dotnet_float_text(1e-5), "0.00001");
        assert_eq!(dotnet_float_text(9.999999e-5), "0.00009999999");
        assert_eq!(dotnet_float_text(1e-4), "0.0001");
        assert_eq!(dotnet_float_text(12345678.0), "12345678");
        assert_eq!(dotnet_float_text(123456789.0), "123456790");
        assert_eq!(dotnet_float_text(1e8), "100000000");
        assert_eq!(dotnet_float_text(1e9), "1000000000");
        assert_eq!(
            dotnet_float_text(1e20),
            "100000000000000000000",
            "the large edge F7 names: the pin answers 1E+20 here"
        );
        assert_eq!(
            dotnet_float_text(3.4e38),
            "340000000000000000000000000000000000000",
            "the largest edge F7 names: the pin answers 3.4E+38 here"
        );

        // The three refusal messages are the pin's (1731, 1739, 1740).
        assert_eq!(
            (
                LabelRefusal::TooMany.message(),
                LabelRefusal::Blank.message(),
                LabelRefusal::TooLong.message()
            ),
            (
                "No more than 12 buttons can be shown",
                "button label cannot be blank",
                "button label cannot be longer than 24 characters"
            )
        );
    }
}
