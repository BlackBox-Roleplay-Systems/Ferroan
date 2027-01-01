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
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs,
//   Source/InWorldz.Phlox/Types/Defaults.cs,
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs, and 2 more.
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs,
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//   Source/InWorldz.Phlox/Types/Defaults.cs
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/InWorldz.Phlox/Util/MemoryCalc.cs
//   Source/InWorldz.Phlox/VM/MemoryInfo.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q561's P4.G27.5 row: the two `iw` script calls — `iwMakeNotecard` and
//! `iwRemoteLoadScriptPin` — whose bodies live here rather than in
//! `frame.rs`, the row's new scene methods taking one child module of their
//! own the way the split areas do. The pin's files are
//! `LSLSystemAPI.cs` 5700-5768 (`iwMakeNotecard`, the faithful Halcyon port)
//! and 2969-2972 with 2979-3074 (`iwRemoteLoadScriptPin` and the shared
//! `RemoteLoadScriptPin` the `ll` form runs too) at Pin10
//! 7dbaf74dd6, with the two shims at `SyscallShim.cs` 4602-4614 (`RunAsync`,
//! the notecard's body on the async lane) and 6091-6102 (the load's inline,
//! pushing its return), the two table rows at `Defaults.cs` 2540-2547 (index
//! 359, void over string and list) and 3654-3661 (index 518, integer over
//! key, string and three integers), and the two interface lines at
//! `ISystemAPI.cs` 406 and 915.
//!
//! The notecard shares no code path with `osMakeNotecard` (Q537) and neither
//! handler calls the other: the join puts the newline *between* the items,
//! the cap is the joined string's 65,536 UTF-16 units — a refusal, not a cut
//! — the document's length line is the body's UTF-8 byte count, the
//! description is the pin's capitalized `Script Generated Notecard`, the
//! item's base and current masks are `PermissionMask.All` without Export,
//! and a store hand-off the frame cannot admit answers the pin's storage
//! failure — the shout and no item — because the pin's own store failure
//! makes no item (`docs/found/Q561.md` records the orders and the window
//! this leaves). The load is Q452's core behind the pin's `doShout` false:
//! the same refusal chain, the same outcome codes, the trampoline in
//! `iw_remote_load_script_pin.cpp` speaking the pin's own texts and returning
//! the pin's own `1/0/-1/-2` — the two pin-gate codes in silence, where the
//! `ll` form shouts.
//!
//! Neither call carries a gate: the plan's table names no `Allow_` line for
//! either and the pin's bodies run no `OsslCheck`, so the frame's match arms
//! in `frame.rs` admit both ungated the way the generated dispatch does for
//! an `iw`-table marker.

use super::*;

impl Scene {
    /// `iwMakeNotecard` (Q561): `LSLSystemAPI.cs` 5700-5768 at Pin10, in the
    /// pin's order. The pre-try null-host return (5704, `m_host == null ||
    /// World == null`) precedes the `try` whose `finally` carries the
    /// `ScriptSleep(5000)` (5764-5767), so the gone part answers the void
    /// with no sleep and every path past it sleeps the five seconds — the
    /// refusals included, the pin's own test reading the empty name and the
    /// over-cap body at 5000 each (`NotecardReadRulesTests.cs`
    /// `MakeNotecardWaitsOnEveryPath`).
    ///
    /// Inside the try the pin refuses an empty name (5710,
    /// `string.IsNullOrEmpty`), joins the list's items with a newline between
    /// them (5711-5717, `GetLSLStringItem` per item — [`crate::notecard::
    /// list_item_string`] renders the same text the engine's bytes hold) and
    /// returns the moment the joined `StringBuilder.Length` passes 65,536
    /// (5706, 5716 — UTF-16 units, and the check rides after each append, so
    /// a total past the cap is the same refusal a prefix at it is: the length
    /// only grows). The document (5719-5721) is the Linden text version 2
    /// header, the body's `Encoding.UTF8.GetByteCount`, a newline, the body
    /// and `}\n` — a trailing newline the os document does not carry, and the
    /// length the byte count of the whole body rather than a cut one, the cap
    /// having refused anything past it.
    ///
    /// The asset stores first (5723-5735): an `AssetBase` on a random id with
    /// the requested name, the notecard type and the part's owner as creator,
    /// the description `Script Generated Notecard` (5724, capitalized where
    /// the os path's is not), and a store that throws or answers empty shouts
    /// `Notecard asset storage failed!` (5733, `ShoutError`'s `Script error: `
    /// prefix and 1024-byte cut included) and makes **no item** (5734) — the
    /// split the os path does not have, `osMakeNotecard` ignoring its store's
    /// answer entirely (Q537). Ferroan's frame thread does no I/O (D6), so
    /// the asset goes over the bounded notecard channel as the os handler's
    /// does, and the hand-off stands in for the store: a refused or closed
    /// hand-off answers the pin's storage-failure outcome — the shout, no
    /// item, the five seconds — and an admitted one lands the item, a worker
    /// that takes the job and then fails the store leaving the item pointing
    /// at an asset the service never took, the window `docs/found/Q561.md`
    /// records.
    ///
    /// The item (5737-5758) is [`StoredScene::add_iw_notecard_item`]'s: the
    /// pin's `TaskInventoryItem` initializer with `ResetIDs`, the requested
    /// name through `AddInventoryItem`'s next-free-name scan
    /// (`SceneObjectPartInventory.cs` 1011-1024), and `PermissionMask.All` —
    /// 581632, no Export — for base, current **and** next (5748-5751), where
    /// the os item carries `All|Export` for base and current. Ferroan's own
    /// task-inventory cap (`object.task-items`) is checked at admission,
    /// before the asset job queues as the os handler's is, so a call against
    /// a full part leaves neither the item nor an orphaned asset — and
    /// answers the five seconds the pin's `finally` would, the refusal being
    /// one of the paths the pin survives.
    pub(super) fn scene_iw_make_notecard(&self, call: &SceneCall) -> SceneAnswer {
        // The pin's pre-try null-host return: the gone part, the void with no
        // sleep, the shape the os handler's two gone checks answer.
        let nothing = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return nothing;
        };
        let Some(part) = self.objects.script_part(local_id) else {
            return nothing;
        };
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed("iwMakeNotecard arrived without its name".into());
        };
        let Some(items) = call.args.lists.first() else {
            return SceneAnswer::Failed("iwMakeNotecard arrived without its list".into());
        };
        // The five seconds every path past the null-host return leaves on the
        // script, the pin's `finally` (5766): the answer's pause the engine
        // sets the way the pin's scheduler parks the sleeping script.
        let five_seconds = || SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 5000,
            shout: None,
        };
        let name = String::from_utf8_lossy(name).into_owned();
        // The pin's first refusal inside the try: the empty name (5710),
        // silent, with the finally's sleep behind it.
        if name.is_empty() {
            return five_seconds();
        }
        // The join (5711-5717): every item's LSL string with a newline
        // between them and none after the last, the empty list the empty
        // text — a document of 78 bytes whose length line reads 0.
        let body = iw_notecard_join(items);
        // The pin's cap: the joined string's UTF-16 units past 65,536 refuse
        // the call (5706, 5716), the units the pin's encoder's own output
        // counts — a joined surrogate pair two units and one code point here,
        // an unpaired unit one either way — so the count runs over the bytes
        // the pin's `Encoding.UTF8` writes for the body. The pin refuses
        // without a word, and its own memory wall — a string charged `4 +
        // Length × 2` bytes against MAX_MEMORY 131,072 (`MemoryCalc.cs`
        // 45-46, `MemoryInfo.cs` 26) — keeps a pin script from reaching the
        // boundary; a Ferroan script reaches it, one source literal charged
        // once inside the engine's accounting, so the refusal answers the
        // pin's five seconds as they stand and reports
        // `object.notecard-text-units` the way the task cap below reports.
        let encoded = ferroan_scripting::strict_utf8_text(&body);
        let units = String::from_utf8_lossy(&encoded).encode_utf16().count();
        if units > IW_NOTECARD_MAX_UNITS {
            refuse(
                OBJECT_NOTECARD_TEXT_UNITS,
                Kind::Hard,
                IW_NOTECARD_MAX_UNITS as u64,
                units as u64,
                "notecard-text",
            );
            return five_seconds();
        }
        // Ferroan's own bound, where the pin's `AddInventoryItem` grows the
        // part's task inventory without limit: `object.task-items`, checked
        // at admission before the asset job queues, so a full part leaves
        // neither the item nor an orphaned asset, and reported on its limit
        // id the way the os handler's is.
        if part.items.len() as u64 >= crate::objects::MAX_TASK_ITEMS {
            refuse(
                OBJECT_TASK_ITEMS,
                Kind::Hard,
                crate::objects::MAX_TASK_ITEMS,
                part.items.len() as u64 + 1,
                "notecard-items",
            );
            return five_seconds();
        }
        let asset_id = Uuid::new_v4();
        let job = crate::notecard::NotecardAsset {
            id: asset_id,
            name: name.clone(),
            description: IW_NOTECARD_DESCRIPTION.to_string(),
            // `m_host.OwnerID.ToString()` (5723), the asset's creator key.
            creator_id: part.owner_id.to_string(),
            type_code: crate::notecard::ASSET_TYPE_NOTECARD as i8,
            // The document (5719-5721): the header, the body's UTF-8 byte
            // count — the pin's `GetByteCount`, which is the length the
            // encoder's own output carries — a newline, the body and `}\n`.
            data: iw_notecard_document(&encoded),
        };
        // The storage-failure outcome (5731-5735): the shout rides the
        // answer's own `ShoutError` shape — `Script error: ` in front, cut to
        // the chat's 1024 bytes, spoken before the sleep the pin's `finally`
        // leaves — and no item lands, the store's failure having made none.
        let storage_failed = || SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 5000,
            shout: Some(script_error_shout("Notecard asset storage failed!")),
        };
        match self.notecard_asset_tx.try_send(job) {
            Ok(()) => {}
            Err(tokio::sync::mpsc::error::TrySendError::Full(job)) => {
                // The hand-off the store would have been: refused at the
                // queue's bound, it stands in for the store's failure — the
                // shout and no item — and reports the bound as the os
                // handler's refusal does.
                refuse(
                    REGION_NOTECARD_ASSETS,
                    Kind::Hard,
                    NOTECARD_ASSET_JOBS as u64,
                    (NOTECARD_ASSET_JOBS as u64).saturating_add(1),
                    "notecard-assets",
                );
                drop(job);
                return storage_failed();
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(job)) => {
                // No asset worker holds the receiver: a missing asset URI or
                // an inbox already taken. The os handler logs the drop and
                // lands the item anyway, its pin ignoring the store's answer;
                // this pin does not ignore it, so the drop answers the
                // storage failure — the shout and no item — behind its own
                // log line.
                tracing::error!(
                    "ferroan-scene: the notecard asset queue is closed; the iw asset was dropped without a store worker"
                );
                drop(job);
                return storage_failed();
            }
        }
        // The hand-off was admitted: the item lands as the pin's succeeds its
        // store, the name through `AddInventoryItem`'s next-free-name scan
        // and the masks at `PermissionMask.All`. The scan's exhaustion
        // (`find_available_name`'s `None` past `"name 255"`) adds nothing
        // while the stored asset stays orphaned there exactly as it stays at
        // the pin, and the answer keeps the five seconds: the pin's store
        // succeeded and its `finally` runs.
        let spec = crate::notecard::NotecardSpec {
            asset_id,
            name,
            description: IW_NOTECARD_DESCRIPTION.to_string(),
            // `(uint)((DateTimeOffset)DateTime.UtcNow).ToUnixTimeSeconds()`
            // (5741), the wall-clock second the os item's reads the same way.
            creation_date: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as u32,
        };
        self.objects.add_iw_notecard_item(local_id, &spec);
        five_seconds()
    }

    /// `iwRemoteLoadScriptPin` (Q561): `LSLSystemAPI.cs` 2969-2972 — the pin's
    /// whole body is the shared [`Self::scene_remote_load_script_pin`]'s
    /// `RemoteLoadScriptPin` (2979-3074) with `doShout` false, the flag that
    /// suppresses the two `Script update denied` shouts (3051, 3056) and
    /// nothing else: every early refusal shouts or says its own text
    /// unconditionally, the passing path returns `1`, a refusal `0`, the two
    /// pin gates answer `-2` and `-1`, and every path ends in the
    /// `ScriptSleep(3000)` (3073 and the early refusals' own).
    ///
    /// The frame's side is Q452's without the two shouts: the handler answers
    /// the same outcome codes the `ll` form's does — `0` the passing path, 1
    /// to 9 the pin's nine refusals in the pin's order, 10 and 11 Ferroan's
    /// own — and the trampoline in `iw_remote_load_script_pin.cpp` speaks the
    /// pin's own texts over the early refusals and the two Ferroan codes,
    /// answers the two pin-gate codes as the pin's `-1` and `-2` returns in
    /// silence, and writes the three seconds every path sleeps. Nothing here
    /// differs from the `ll` form's answer: the split is the trampoline's,
    /// which is where the pin's `doShout` flag lives too (its shim's call,
    /// 2971).
    pub(super) fn scene_iw_remote_load_script_pin(&mut self, call: &SceneCall) -> SceneAnswer {
        self.scene_remote_load_script_pin(call)
    }
}

/// The pin's own cap (5706, `const int MAX_LENGTH = 65536`): the joined
/// string's UTF-16 units, past which the body returns without a word — a
/// refusal, not the os path's cut. The refusal reports
/// `object.notecard-text-units`, which `docs/limits/` carries a row for: the
/// pin refuses silently and its own memory wall — a string charged `4 +
/// Length × 2` bytes against MAX_MEMORY 131,072 (`MemoryCalc.cs` 45-46,
/// `MemoryInfo.cs` 26) — keeps a pin script from the boundary, while a
/// Ferroan script reaches it, one source literal charged once inside the
/// engine's accounting. The os cap at the same number
/// ([`crate::notecard::NOTECARD_TEXT_BYTES`]) cuts, stays the pin's own and
/// carries no row.
const IW_NOTECARD_MAX_UNITS: usize = 65_536;

/// The item's and the asset's description alike (5724, 5743): `Script
/// Generated Notecard`, the Halcyon port's own capitalization — not the os
/// path's [`crate::notecard::NOTECARD_DESCRIPTION`], which reads `Script
/// generated notecard` (`OSSL_Api.cs` 2242), and the two never share a body.
const IW_NOTECARD_DESCRIPTION: &str = "Script Generated Notecard";

/// The document's header (5720-5721): the literal the pin's string
/// concatenation opens with, up to and including the words the decimal length
/// follows — the same 74 bytes `crate::notecard::HEADER` holds for the os
/// path, private there and cited here by value, the two documents' only
/// shared piece being these bytes and the closing brace.
const IW_NOTECARD_HEADER: &[u8] =
    b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length ";

/// The join (5711-5717): every item's LSL string — [`crate::notecard::
/// list_item_string`], the same rendering the os list form runs — with a
/// newline between them and none after the last, the empty list the empty
/// text. The os list body (`crate::notecard::list_body`) ends every item with
/// a newline instead; the difference is observable in the stored document's
/// bytes and in the cap's count, so the join is the pin's own and not the
/// os helper's.
fn iw_notecard_join(items: &[ListValue]) -> Vec<u8> {
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(b'\n');
        }
        out.extend_from_slice(&crate::notecard::list_item_string(item));
    }
    out
}

/// The document (5719-5721, 5725): the header, the body's UTF-8 byte count
/// in decimal — the pin's `Encoding.UTF8.GetByteCount(notecardData.ToString
/// ())`, which is the length [`ferroan_scripting::strict_utf8_text`]'s output
/// carries, the engine's bytes rendered the way the pin's encoder writes the
/// string they hold — a newline, the body and `}\n`. `encoded` is the body
/// through that conversion; the cap's unit count ran over the same bytes.
fn iw_notecard_document(encoded: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(IW_NOTECARD_HEADER.len() + encoded.len() + 32);
    out.extend_from_slice(IW_NOTECARD_HEADER);
    out.extend_from_slice(encoded.len().to_string().as_bytes());
    out.push(b'\n');
    out.extend_from_slice(encoded);
    out.extend_from_slice(b"}\n");
    out
}
