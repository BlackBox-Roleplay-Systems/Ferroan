// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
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
// Cite LSLSystemAPI.cs 1-7 and the 2015 notice at 9-37; the full Halcyon terms
// are in licenses/Halcyon.txt. LSLSystemAPI.cs carries the Halcyon grant beside
// the OpenSimulator contributors' copyright, whose text is in
// licenses/OpenSimulator-BSD-3-Clause.txt (NOTICE.md, OpenSim Tranquillity).
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (the key-value block 20395-20745: MAX_EXPERIENCE_KEY_LENGTH 20401,
//      MAX_DATA_QUOTA 20422, KvBytes 20426, ExceedsQuota 20431-20438,
//      SyncCreateKeyValue 20443-20471, SyncReadKeyValue 20473-20490,
//      SyncUpdateKeyValue 20492-20517, KeyValueRequest 20535-20559,
//      BadKvKey 20562, KvFail 20564, MAX_EXPERIENCE_VALUE_BYTES 20571,
//      BadKvValue 20572, llCreateKeyValue 20575-20588, llReadKeyValue
//      20591-20597, the 3-argument llUpdateKeyValue 20600-20601, the
//      4-argument llUpdateKeyValue 20609-20628, llCreateKeyValueSL
//      20712-20723, llReadKeyValueSL 20725-20732, llUpdateKeyValueSL
//      20734-20745, NeedsService 91-177, NewDataserverQuery 846-851,
//      PostDataserverEvent 19538-19546, GetExperienceAdapter 21799-21805 and
//      GetScriptExperienceId 21814-21824)
//   Source/Phlox.ScriptEngine/PhloxExperienceAdapter.cs
//     (the store accessors the bodies read through: ReadKeyValue 73-74,
//      CreateKeyValue 76-77, UpdateKeyValue 79-86, HasKeyValueStore 95,
//      CreateKeyValueStatus 98-99, UpdateKeyValueStatus 102-103,
//      DataSizeKeyValue 118-119 and IsAvailable 48)
//   Source/OpenSim.Services.ExperienceService/ExperienceService.cs
//     (the store's own status order: CreateKeyValue 622-637,
//      UpdateKeyValue 639-657, MAX_QUOTA 21)
// at OpenSim-NGC/OpenSim-Tranquillity
//  7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The failure values the shims defer with (SyscallShim.cs 6364, 6910, 6916,
// 6924, 6959, 6965, 6973; Apache-2.0 from HalcyonGrid/phlox, modified 2026 by
// Legion Builds, licenses/Phlox.txt) and the XP_ERROR_* codes
// (SlConst.cs 421-433; MPL-2.0, Copyright (c) 2026 Legion Builds,
// licenses/MPL-2.0.txt) are cited constants: no text is copied from either.
// This file was changed: the six bodies are reorganised into the service-lane
// bodies Ferroan's thread registers per session at admission, the store reads
// run through the session's ServiceDoor instead of a freshly built adapter,
// the script's experience id arrives as an admission fact instead of an
// inventory read at the call, and the dataserver answer rides the lane's
// LaneEvent instead of PostDataserverEvent's prim-wide post;
// docs/found/Q445.md records those and the rest. Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q445 (P4.G5.3): the experience key-value calls — `llCreateKeyValue`,
//! `llReadKeyValue`, `llUpdateKeyValue` (both the 3-argument and the
//! 4-argument form) and the three SL-shaped `*SL` names — as the service-lane
//! bodies of P4.G5.
//!
//! # The two shapes
//!
//! The pin's SL wiki form (LSLSystemAPI.cs 20519-20559) answers through a
//! dataserver event: every call creates a query id ([`NewDataserverQuery`],
//! 846-851), the store work runs inside the deferred syscall, and the reply —
//! `1,<value>` on success or `0,<XP_ERROR>` on failure (KvFail 20564) — is
//! posted with that key (PostDataserverEvent 19538-19546) while the call
//! itself returns the query key. [`key_value_request`] is that shape: the
//! outcome carries the query as the [`LaneAnswer::Key`] value and the reply as
//! the [`LaneEvent`], which the lane delivers after the value's handler runs
//! (lane.rs's `LaneEvent` doc).
//!
//! The `*SL` names answer at once (20707-20745): the synchronous
//! [`SyncCreateKeyValue`]-family bodies (20443-20517) return the Phlox
//! 0/-1/-2/-3/-5/-6 contract, and the wrappers map it to the same CSV the
//! dataserver form carries. They keep the owner-id namespace fallback for a
//! script with no experience (20448-20451), the SL names' own quirk: a script
//! with no experience still reads and writes data stored under its owner's id,
//! which the wiki form refuses with `0,5`.
//!
//! # Where the facts come from
//!
//! The pin builds its adapter per call (`GetExperienceAdapter` 21799-21805)
//! and reads the script's experience id off the inventory at the call
//! (`GetScriptExperienceId` 21814-21824 → the adapter's `GetScriptExperience`
//! 230-237). Ferroan's bodies hold neither: the store rides the session's
//! [`ServiceDoor`] (the region's door reaches the `IExperienceService` client
//! weakly, D240), and the experience id is the item's `ExperienceID` fact the
//! thread read at admission ([`crate::ossl_gate::ItemFacts`]'s
//! `experience_id`). A body therefore captures the door, the id and nothing
//! the region owns (lane.rs's `LaneBody` rule).
//!
//! A session the frame started without gate facts — a rootless link member —
//! seats the same bodies at admission with the nil experience id (Q445's
//! review FIX): the wiki names answer the pin's `0,5` no-experience code (or
//! `0,12` with no store) and the SL names take the owner fallback over the
//! session's nil host owner, the divergences `docs/found/Q445.md` records —
//! the pin reads `m_host.OwnerID` at the call, and a facts-less session
//! carries no owner for the fallback to take. The pin carries no path that
//! closes a script on these calls, which is why the lane's no-body fault is
//! not the answer for any of the six.
//!
//! The door's [`ServiceDoor::kv_has_store`] false answers both of the pin's
//! null-store cases at once — `store == null` and `!store.HasKeyValueStore`
//! (20543-20544) — because Ferroan's client has no module-only shape: the
//! adapter is available exactly when the connector answered its gates
//! (`PhloxExperienceAdapter.cs` 48, 95).
//!
//! # Delivery
//!
//! The pin posts a dataserver answer prim-wide (`PostDataserverToPrim`,
//! PhloxEngine.cs 2137-2163: every LSL script item of the asker's prim, the
//! asker's copy unmarked and the others marked), and the pin's own test
//! `DataserverToPrimTests.AKeyValueReadReachesEveryScriptInThePrim` pins it.
//! Ferroan's [`LaneEvent`] is asker-only (lane.rs), the shape Q460's
//! `llRequestSimulatorData` body shipped with; the prim-wide fan-out for a
//! lane answer is pending wiring no merged row provides, and
//! `docs/found/Q445.md` records the divergence.
//!
//! # The byte rules
//!
//! Two key-length rules coexist at the pin and this file keeps both. The wiki
//! form's [`BadKvKey`] (20562) counts UTF-8 bytes (`KvBytes` 20426) against
//! 1011; the SL forms' key test (`SyncCreateKeyValue` 20445,
//! `SyncUpdateKeyValue` 20494) counts .NET `String.Length` — UTF-16 code
//! units — against the same 1011, and `SyncReadKeyValue` (20474) tests only
//! emptiness. A key of 1011 `é` characters is 2022 UTF-8 bytes and 1011 code
//! units: the wiki form refuses it `0,3` and the SL forms accept it. The
//! value limit (4095 UTF-8 bytes, 20571-20572) is the same in both.

use std::sync::Arc;

use ferroan_diag::{
    Kind, SCRIPT_KEY_VALUE_KEY_BYTES, SCRIPT_KEY_VALUE_QUOTA_BYTES, SCRIPT_KEY_VALUE_VALUE_BYTES,
    refuse,
};
use uuid::Uuid;

use crate::lane::{
    LaneAnswer, LaneArg, LaneBody, LaneEvent, LaneFault, LaneKind, LaneOutcome, LaneRegistration,
};
use crate::service::{KvDoorError, ServiceDoor};

/// SL's key-length cap in UTF-8 bytes (wiki `llCreateKeyValue`;
/// `MAX_EXPERIENCE_KEY_LENGTH`, LSLSystemAPI.cs 20401 — "was 255").
pub const MAX_KEY_BYTES: usize = 1011;

/// SL's value cap in UTF-8 bytes (`MAX_EXPERIENCE_VALUE_BYTES`,
/// LSLSystemAPI.cs 20571).
pub const MAX_VALUE_BYTES: usize = 4095;

/// The per-experience quota: 128 MiB (`MAX_DATA_QUOTA`, LSLSystemAPI.cs
/// 20422 — "was NGC's 16 MiB"). The basis is UTF-8 bytes of the pairs the
/// store holds (`KvBytes` 20426, matching the grid backend's
/// `SUM(LENGTH(key)+LENGTH(value))` used-size).
pub const MAX_DATA_QUOTA: i64 = 128 * 1024 * 1024;

/// `XP_ERROR_INVALID_PARAMETERS` (SlConst.cs 421): a string argument was too
/// large for the key-value store, or the key named nothing.
pub const XP_ERROR_INVALID_PARAMETERS: i32 = 3;
/// `XP_ERROR_NO_EXPERIENCE` (SlConst.cs 428): the script is not compiled into
/// an experience, and the store is not touched.
pub const XP_ERROR_NO_EXPERIENCE: i32 = 5;
/// `XP_ERROR_QUOTA_EXCEEDED` (SlConst.cs 429): the write would push the
/// experience's store past [`MAX_DATA_QUOTA`], or the store itself is full.
pub const XP_ERROR_QUOTA_EXCEEDED: i32 = 11;
/// `XP_ERROR_STORE_DISABLED` (SlConst.cs 433): the region holds no experience
/// key-value store.
pub const XP_ERROR_STORE_DISABLED: i32 = 12;
/// `XP_ERROR_STORAGE_EXCEPTION` (SlConst.cs 431): a store error — including
/// the wiki form's create of an existing key (20584-20586) and any throw the
/// store work raises (20552-20556).
pub const XP_ERROR_STORAGE_EXCEPTION: i32 = 13;
/// `XP_ERROR_KEY_NOT_FOUND` (SlConst.cs 422): the read named a missing key.
pub const XP_ERROR_KEY_NOT_FOUND: i32 = 14;
/// `XP_ERROR_RETRY_UPDATE` (SlConst.cs 430): a checked update whose stored
/// value is not the original, or a 4-argument update of a key someone else
/// created in between (20619-20621).
pub const XP_ERROR_RETRY_UPDATE: i32 = 15;

/// The SL contract's answer codes (LSLSystemAPI.cs 20440-20442): `0` ok,
/// `-1` invalid or error, `-2` duplicate (create), `-3` check failed or
/// not-found (update), `-5` quota exceeded, `-6` value over 4095 bytes. The
/// wrappers at 20712-20745 fold them into the CSV texts.
const SL_OK: i32 = 0;
const SL_INVALID: i32 = -1;
const SL_DUPLICATE: i32 = -2;
const SL_UPDATE_FAILED: i32 = -3;
const SL_QUOTA_EXCEEDED: i32 = -5;
const SL_VALUE_TOO_LONG: i32 = -6;

/// The all-zero key text, the failure value the four wiki-form shims defer
/// with (`SyscallShim.cs` 6364, 6910, 6916, 6924: `NULL_KEY`).
const NULL_KEY_TEXT: &str = "00000000-0000-0000-0000-000000000000";

/// The UTF-8 byte count of a key or value: `KvBytes` (LSLSystemAPI.cs 20426).
/// The pin counts the .NET string's re-encoding; the wire text is already
/// UTF-8, so the count is the bytes' length.
fn kv_bytes(text: &[u8]) -> i64 {
    text.len() as i64
}

/// `BadKvKey` (LSLSystemAPI.cs 20562): an empty key names nothing, and a key
/// over 1011 UTF-8 bytes is refused.
///
/// Only the length trip is a bound and reports: `route`, the LSL name of the
/// call that measured the key, names the readout's route on
/// `script.key-value-key-bytes` with the bytes that crossed, and an empty key
/// — which names nothing rather than crossing anything — reports nothing. The
/// pin's `BadKvKey` short-circuits the same way, emptiness first, so a call
/// the two gates both refuse reports the key's trip and not the value's, as
/// 20578's `BadKvKey(key) || BadKvValue(value)` evaluates.
fn bad_kv_key(key: &[u8], route: &str) -> bool {
    if key.is_empty() {
        return true;
    }
    if key.len() > MAX_KEY_BYTES {
        refuse(
            SCRIPT_KEY_VALUE_KEY_BYTES,
            Kind::Hard,
            MAX_KEY_BYTES as u64,
            key.len() as u64,
            route,
        );
        return true;
    }
    false
}

/// `BadKvValue` (LSLSystemAPI.cs 20572): a value over 4095 UTF-8 bytes,
/// reported on `script.key-value-value-bytes` under `route`. An empty value is
/// legal — it reads back `1,` — so only a length trip reports.
fn bad_kv_value(value: &[u8], route: &str) -> bool {
    if value.len() > MAX_VALUE_BYTES {
        refuse(
            SCRIPT_KEY_VALUE_VALUE_BYTES,
            Kind::Hard,
            MAX_VALUE_BYTES as u64,
            value.len() as u64,
            route,
        );
        return true;
    }
    false
}

/// The SL forms' key-length test: `key.Length > MAX_EXPERIENCE_KEY_LENGTH`
/// (`SyncCreateKeyValue` 20445, `SyncUpdateKeyValue` 20494), and .NET's
/// `String.Length` counts UTF-16 code units, not bytes. The lossy decode is
/// the pin's own at the boundary — the engine's string reaches .NET through a
/// UTF-8 decode that replaces what it cannot decode — so a code unit the
/// wire cannot carry counts as one replacement character, as one U+FFFD does
/// there.
///
/// The trip reports `script.key-value-key-bytes` under `route` with the code
/// units that crossed, the same id the wiki form's byte count reports: one
/// number, two units, and the readout carries the one this route measured.
fn sl_key_too_long(key: &[u8], route: &str) -> bool {
    let units = String::from_utf8_lossy(key).encode_utf16().count();
    if units > MAX_KEY_BYTES {
        refuse(
            SCRIPT_KEY_VALUE_KEY_BYTES,
            Kind::Hard,
            MAX_KEY_BYTES as u64,
            units as u64,
            route,
        );
        return true;
    }
    false
}

/// `KvFail` (LSLSystemAPI.cs 20564): the failure payload `0,<code>`.
fn xp_fail(code: i32) -> Vec<u8> {
    format!("0,{code}").into_bytes()
}

/// The success payload `1,<value>`: `llDumpList2String([1, value], ",")` with
/// one comma, the value carried whole (a comma inside it stays inside it —
/// the pin's own test `AValueWithCommasComesBackWhole`).
fn xp_ok(value: &[u8]) -> Vec<u8> {
    let mut reply = b"1,".to_vec();
    reply.extend_from_slice(value);
    reply
}

/// A wire the declared signatures cannot produce: reported as the lane's own
/// fault, as `service.rs`'s `two_strings` reports a mail call's.
fn fault(function: &str, what: &str) -> LaneFault {
    LaneFault {
        message: format!("{function}'s wire {what}"),
    }
}

/// One argument's text, a key or a string kind. A `key`-typed argument reads
/// as its text: LSL's implicit key-to-string cast can put a key on the wire
/// where the signature declares a string, and the engine packs both kinds as
/// text (executor.cpp's `ferroan_lane_call`).
fn text_of<'a>(arg: &'a LaneArg, function: &str) -> Result<&'a [u8], LaneFault> {
    match arg {
        LaneArg::String(text) | LaneArg::Key(text) => Ok(text),
        LaneArg::Int(_) => Err(fault(
            function,
            "carries an integer where a string is declared",
        )),
    }
}

/// The two string arguments the create and update wires carry.
fn two_texts<'a>(args: &'a [LaneArg], function: &str) -> Result<(&'a [u8], &'a [u8]), LaneFault> {
    let [first, second] = args else {
        return Err(fault(function, "does not carry the two string arguments"));
    };
    Ok((text_of(first, function)?, text_of(second, function)?))
}

/// `KeyValueRequest` (LSLSystemAPI.cs 20535-20559), the wiki form's shape:
/// the query id first, then the store gate, then the experience gate, then
/// the work under the catch-all, then the post. The pin records the query as
/// owed a reply so an answer owed to a reset script is dropped
/// (846-851, 19543); Ferroan's lane delivers the event to the asker alone
/// while the asker is the session that asked, and the owed table has no
/// counterpart (docs/found/Q445.md).
fn key_value_request(
    door: &Arc<dyn ServiceDoor>,
    experience: Uuid,
    work: impl FnOnce(&Arc<dyn ServiceDoor>, Uuid) -> Result<Vec<u8>, KvDoorError>,
) -> LaneOutcome {
    let query = Uuid::new_v4().to_string();
    let reply = if !door.kv_has_store() {
        // 20543-20544: no adapter, or an adapter with no key-value store.
        xp_fail(XP_ERROR_STORE_DISABLED)
    } else if experience.is_nil() {
        // 20545: the script is not compiled into an experience; the store is
        // not touched (20519-20527's comment).
        xp_fail(XP_ERROR_NO_EXPERIENCE)
    } else {
        match work(door, experience) {
            Ok(reply) => reply,
            // 20552-20556: the pin logs the throw and answers the storage
            // exception. The door logs the failure's own detail at its end.
            Err(_) => xp_fail(XP_ERROR_STORAGE_EXCEPTION),
        }
    };
    LaneOutcome {
        value: LaneAnswer::Key(query.as_bytes().to_vec()),
        // The pin sleeps nothing on any key-value path (20519-20534: the
        // store work runs inside the syscall).
        delay_ms: 0,
        event: Some(LaneEvent {
            key: query.as_bytes().to_vec(),
            data: reply,
        }),
        email: None,
    }
}

/// The delta-aware quota projection, `ExceedsQuota` (LSLSystemAPI.cs
/// 20431-20438): an existing key swaps its value and keeps its bytes, a new
/// key adds the whole pair. The pin reads the existing value through the
/// store here, so the projection's read is the store's own; a failure is the
/// catch-all's.
///
/// A projection past [`MAX_DATA_QUOTA`] reports `script.key-value-quota-bytes`
/// under `route` — the LSL name of the update that ran it — with the projected
/// size as the observed value. Both updates reach this one gate, so both
/// report under their own name.
///
/// `used - old_pair` can go negative: the pin's two reaches (20433-20434 read
/// `DataSizeKeyValue` and then `ReadKeyValue`) straddle a concurrent grow of
/// that key, and a backend whose size basis differs from the pair's answers
/// the same. The pin computes that negative in a `long` and compares it
/// (20437), so it answers no refusal, and this does the same without a test
/// driving one. The projection stays far inside `i64` on every reachable
/// input: the production size arrives as the store's own `i32` count through
/// the door (`ferroan-region` `experience.rs` 674's `get_size`, `i64::from` at
/// `service_door.rs` 229) and the pair is capped by the two gates above
/// (`script.key-value-key-bytes`, `script.key-value-value-bytes`), so
/// subtraction overflows only past `i64::MIN`. No test supplies a negative of
/// its own because no reference does: the pin's suite moves the reported size
/// with one knob and sets it positive once (`KeyValueSlFormTests.cs` 36's
/// `ExtraReportedSize`, 352's `(int)(PhloxQuota - 4)`), so a fixture-literal
/// oracle cannot tell "the pin answers no refusal" from "Rust's `i64` happens
/// to hold −3" — the claim here is the range argument, and the Q445 review
/// round dropped the knob-driven case that stood in for it.
fn exceeds_quota(
    door: &Arc<dyn ServiceDoor>,
    experience: Uuid,
    key: &[u8],
    value: &[u8],
    route: &str,
) -> Result<bool, KvDoorError> {
    let used = door.kv_size(experience)?;
    let existing = door.kv_get(experience, key)?;
    let old_pair = match existing.as_deref() {
        Some(existing) => kv_bytes(key) + kv_bytes(existing),
        None => 0,
    };
    let new_pair = kv_bytes(key) + kv_bytes(value);
    let projected = used - old_pair + new_pair;
    if projected > MAX_DATA_QUOTA {
        refuse(
            SCRIPT_KEY_VALUE_QUOTA_BYTES,
            Kind::Hard,
            MAX_DATA_QUOTA as u64,
            projected as u64,
            route,
        );
        return Ok(true);
    }
    Ok(false)
}

/// `llCreateKeyValue` (LSLSystemAPI.cs 20575-20588): the bad-argument and
/// quota gates before any write, then the store's own status — `success`
/// answers the value, `full` the quota error, and `exists` (or any other
/// status) the storage exception, the wiki's own answer for a create of an
/// existing key.
pub(crate) fn create_body(door: Arc<dyn ServiceDoor>, experience: Uuid) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let (key, value) = two_texts(args, "llCreateKeyValue")?;
        let outcome = key_value_request(&door, experience, |door, experience| {
            if bad_kv_key(key, "llCreateKeyValue") || bad_kv_value(value, "llCreateKeyValue") {
                return Ok(xp_fail(XP_ERROR_INVALID_PARAMETERS));
            }
            // 20580: the create's own pre-check is not delta-aware — a create
            // only adds a pair — and runs before the store's `exists` test,
            // so an over-quota create of an existing key answers the quota
            // error, as the pin's test
            // `QuotaExceededFromPhloxsLimitAndFromTheStore` records. The
            // projection reports `script.key-value-quota-bytes` with the size
            // it projected, before the refusal answers.
            let projected = door.kv_size(experience)? + kv_bytes(key) + kv_bytes(value);
            if projected > MAX_DATA_QUOTA {
                refuse(
                    SCRIPT_KEY_VALUE_QUOTA_BYTES,
                    Kind::Hard,
                    MAX_DATA_QUOTA as u64,
                    projected as u64,
                    "llCreateKeyValue",
                );
                return Ok(xp_fail(XP_ERROR_QUOTA_EXCEEDED));
            }
            match door.kv_create(experience, key, value)?.as_str() {
                "success" => Ok(xp_ok(value)),
                "full" => Ok(xp_fail(XP_ERROR_QUOTA_EXCEEDED)),
                // "exists" (wiki) or a store error (20586).
                _ => Ok(xp_fail(XP_ERROR_STORAGE_EXCEPTION)),
            }
        });
        Ok(outcome)
    })
}

/// `llReadKeyValue` (LSLSystemAPI.cs 20591-20597): a missing key is the
/// key-not-found; a stored empty value reads back `1,` — the wiki form tests
/// the null, not the emptiness (the pin's test `AnEmptyValueReadsBackAsOneComma`).
pub(crate) fn read_body(door: Arc<dyn ServiceDoor>, experience: Uuid) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let [key] = args else {
            return Err(fault(
                "llReadKeyValue",
                "does not carry the one string argument",
            ));
        };
        let key = text_of(key, "llReadKeyValue")?;
        let outcome = key_value_request(&door, experience, |door, experience| {
            if bad_kv_key(key, "llReadKeyValue") {
                return Ok(xp_fail(XP_ERROR_INVALID_PARAMETERS));
            }
            match door.kv_get(experience, key)? {
                None => Ok(xp_fail(XP_ERROR_KEY_NOT_FOUND)),
                Some(value) => Ok(xp_ok(&value)),
            }
        });
        Ok(outcome)
    })
}

/// `llUpdateKeyValue`, both forms (LSLSystemAPI.cs 20600-20601 and
/// 20609-20628). The engine declares the 4-argument form and the patch
/// declares the 3-argument one (Defaults.cs 612 and 681); both park under the
/// one name, as `llMapBeacon`'s two forms do (D167), and the body tells them
/// apart by arity as the pin's two shims (SyscallShim.cs 6919, 6358) call the
/// two overloads.
///
/// The 3-argument form delegates with `checked = !IsNullOrEmpty(check)` and
/// `original = check` (20600-20601). The 4-argument form runs the delta-aware
/// quota projection, then the store's update — and a `missing` status creates
/// the key with the given value, as `llCreateKeyValue` would, with an `exists`
/// from that create answered as the retry-update because someone else created
/// it in between (20616-20622).
pub(crate) fn update_body(door: Arc<dyn ServiceDoor>, experience: Uuid) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let (key, value, checked, original) = match args {
            [first, second, third] => {
                let key = text_of(first, "llUpdateKeyValue")?;
                let value = text_of(second, "llUpdateKeyValue")?;
                let check = text_of(third, "llUpdateKeyValue")?;
                (key, value, !check.is_empty(), check)
            }
            [first, second, third, fourth] => {
                let key = text_of(first, "llUpdateKeyValue")?;
                let value = text_of(second, "llUpdateKeyValue")?;
                let checked = match third {
                    LaneArg::Int(flag) => *flag != 0,
                    _ => {
                        return Err(fault(
                            "llUpdateKeyValue",
                            "does not carry the integer the 4-argument form declares",
                        ));
                    }
                };
                let original = text_of(fourth, "llUpdateKeyValue")?;
                (key, value, checked, original)
            }
            _ => {
                return Err(fault(
                    "llUpdateKeyValue",
                    "does not carry three or four arguments",
                ));
            }
        };
        let outcome = key_value_request(&door, experience, move |door, experience| {
            if bad_kv_key(key, "llUpdateKeyValue") || bad_kv_value(value, "llUpdateKeyValue") {
                return Ok(xp_fail(XP_ERROR_INVALID_PARAMETERS));
            }
            if exceeds_quota(door, experience, key, value, "llUpdateKeyValue")? {
                return Ok(xp_fail(XP_ERROR_QUOTA_EXCEEDED));
            }
            let mut status = door.kv_update(experience, key, value, checked, original)?;
            if status == "missing" {
                status = door.kv_create(experience, key, value)?;
                if status == "exists" {
                    return Ok(xp_fail(XP_ERROR_RETRY_UPDATE));
                }
            }
            match status.as_str() {
                "success" => Ok(xp_ok(value)),
                "mismatch" => Ok(xp_fail(XP_ERROR_RETRY_UPDATE)),
                "full" => Ok(xp_fail(XP_ERROR_QUOTA_EXCEEDED)),
                _ => Ok(xp_fail(XP_ERROR_STORAGE_EXCEPTION)),
            }
        });
        Ok(outcome)
    })
}

/// The SL forms' namespace: the script's experience, or the owner's id when
/// the adapter is null or the script has none (`SyncCreateKeyValue`
/// 20448-20451, and the same at 20477-20479 and 20497-20499). The pin
/// re-reads the adapter per call; the door's `kv_has_store` is that read.
fn sl_namespace(door: &Arc<dyn ServiceDoor>, experience: Uuid) -> Uuid {
    if !door.kv_has_store() || experience.is_nil() {
        door.host().owner
    } else {
        experience
    }
}

/// `llCreateKeyValueSL` (LSLSystemAPI.cs 20712-20723) over
/// `SyncCreateKeyValue` (20443-20471): the key test counts UTF-16 code units
/// and answers [`SL_INVALID`], the value test the UTF-8 bytes and answers
/// [`SL_VALUE_TOO_LONG`], the quota pre-check runs only with an adapter and
/// answers [`SL_QUOTA_EXCEEDED`], and the store's `CreateKeyValue` bool —
/// `"success"` and nothing else — answers [`SL_OK`] or the duplicate
/// [`SL_DUPLICATE`]. The wrapper folds [`SL_OK`] to `1,<value>`,
/// [`SL_QUOTA_EXCEEDED`] to `0,11`, [`SL_VALUE_TOO_LONG`] to `0,3` and the
/// rest ([`SL_INVALID`], [`SL_DUPLICATE`]) to `0,13`. A null adapter never
/// reaches the store: the write answers [`SL_DUPLICATE`] without one
/// (20465-20467).
pub(crate) fn create_sl_body(door: Arc<dyn ServiceDoor>, experience: Uuid) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let (key, value) = two_texts(args, "llCreateKeyValueSL")?;
        let result = if key.is_empty() || sl_key_too_long(key, "llCreateKeyValueSL") {
            SL_INVALID
        } else if bad_kv_value(value, "llCreateKeyValueSL") {
            SL_VALUE_TOO_LONG
        } else {
            let namespace = sl_namespace(&door, experience);
            if !door.kv_has_store() {
                SL_DUPLICATE
            } else {
                match sl_create_store(&door, namespace, key, value) {
                    Ok(result) => result,
                    Err(_) => SL_INVALID,
                }
            }
        };
        let reply = match result {
            SL_OK => xp_ok(value),
            SL_QUOTA_EXCEEDED => xp_fail(XP_ERROR_QUOTA_EXCEEDED),
            SL_VALUE_TOO_LONG => xp_fail(XP_ERROR_INVALID_PARAMETERS),
            _ => xp_fail(XP_ERROR_STORAGE_EXCEPTION),
        };
        Ok(LaneOutcome {
            value: LaneAnswer::String(reply),
            delay_ms: 0,
            event: None,
            email: None,
        })
    })
}

/// The store half of the SL create: the quota pre-check (20459-20461), which
/// reports `script.key-value-quota-bytes` with the size it projected under the
/// `llCreateKeyValueSL` route, then the write's bool (20465-20467).
fn sl_create_store(
    door: &Arc<dyn ServiceDoor>,
    namespace: Uuid,
    key: &[u8],
    value: &[u8],
) -> Result<i32, KvDoorError> {
    let projected = door.kv_size(namespace)? + kv_bytes(key) + kv_bytes(value);
    if projected > MAX_DATA_QUOTA {
        refuse(
            SCRIPT_KEY_VALUE_QUOTA_BYTES,
            Kind::Hard,
            MAX_DATA_QUOTA as u64,
            projected as u64,
            "llCreateKeyValueSL",
        );
        return Ok(SL_QUOTA_EXCEEDED);
    }
    Ok(if door.kv_create(namespace, key, value)? == "success" {
        SL_OK
    } else {
        SL_DUPLICATE
    })
}

/// `llReadKeyValueSL` (LSLSystemAPI.cs 20725-20732) over `SyncReadKeyValue`
/// (20473-20490): the only argument gate is emptiness — no length test, as
/// the create and update carry — and the wrapper answers `1,<value>` only for
/// a non-empty value, so a stored empty value reads `0,14` here where the
/// wiki form reads `1,` (20596's null test against the wrapper's
/// `IsNullOrEmpty`). A null adapter or a throw answers the empty text, which
/// the wrapper folds into the same `0,14`.
pub(crate) fn read_sl_body(door: Arc<dyn ServiceDoor>, experience: Uuid) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let [key] = args else {
            return Err(fault(
                "llReadKeyValueSL",
                "does not carry the one string argument",
            ));
        };
        let key = text_of(key, "llReadKeyValueSL")?;
        let value = if key.is_empty() {
            Vec::new()
        } else {
            let namespace = sl_namespace(&door, experience);
            if !door.kv_has_store() {
                // 20482: `expService?.ReadKeyValue` — the null adapter reads
                // nothing.
                Vec::new()
            } else {
                match door.kv_get(namespace, key) {
                    Ok(Some(value)) => value,
                    Ok(None) | Err(_) => Vec::new(),
                }
            }
        };
        let reply = if value.is_empty() {
            xp_fail(XP_ERROR_KEY_NOT_FOUND)
        } else {
            xp_ok(&value)
        };
        Ok(LaneOutcome {
            value: LaneAnswer::String(reply),
            delay_ms: 0,
            event: None,
            email: None,
        })
    })
}

/// `llUpdateKeyValueSL` (LSLSystemAPI.cs 20734-20745) over
/// `SyncUpdateKeyValue` (20492-20517): the same [`SL_INVALID`]/[`SL_VALUE_TOO_LONG`]
/// gates as the SL create, then the delta-aware quota projection
/// (20502-20506), then the store's `UpdateKeyValue` bool — a non-empty check
/// compares-and-sets against it as the original (`PhloxExperienceAdapter.cs`
/// 79-86) — answering [`SL_OK`] or the check-failed [`SL_UPDATE_FAILED`]. The
/// wrapper folds [`SL_OK`] to `1,<value>`, [`SL_QUOTA_EXCEEDED`] to `0,11`,
/// [`SL_VALUE_TOO_LONG`] to `0,3` and the rest ([`SL_INVALID`],
/// [`SL_UPDATE_FAILED`]) to `0,15`. The SL update never creates a missing
/// key: the store's `missing` status is not `"success"`, so it answers
/// [`SL_UPDATE_FAILED`] (unlike the wiki form's 20616-20618).
pub(crate) fn update_sl_body(door: Arc<dyn ServiceDoor>, experience: Uuid) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let [first, second, third] = args else {
            return Err(fault(
                "llUpdateKeyValueSL",
                "does not carry the three string arguments",
            ));
        };
        let key = text_of(first, "llUpdateKeyValueSL")?;
        let value = text_of(second, "llUpdateKeyValueSL")?;
        let check = text_of(third, "llUpdateKeyValueSL")?;
        let result = if key.is_empty() || sl_key_too_long(key, "llUpdateKeyValueSL") {
            SL_INVALID
        } else if bad_kv_value(value, "llUpdateKeyValueSL") {
            SL_VALUE_TOO_LONG
        } else {
            let namespace = sl_namespace(&door, experience);
            if !door.kv_has_store() {
                SL_UPDATE_FAILED
            } else {
                match sl_update_store(&door, namespace, key, value, check) {
                    Ok(result) => result,
                    Err(_) => SL_INVALID,
                }
            }
        };
        let reply = match result {
            SL_OK => xp_ok(value),
            SL_QUOTA_EXCEEDED => xp_fail(XP_ERROR_QUOTA_EXCEEDED),
            SL_VALUE_TOO_LONG => xp_fail(XP_ERROR_INVALID_PARAMETERS),
            _ => xp_fail(XP_ERROR_RETRY_UPDATE),
        };
        Ok(LaneOutcome {
            value: LaneAnswer::String(reply),
            delay_ms: 0,
            event: None,
            email: None,
        })
    })
}

/// The store half of the SL update: the projection (20502-20506), which
/// reports `script.key-value-quota-bytes` under the `llUpdateKeyValueSL`
/// route, then the write's bool with the adapter's own check rule
/// (20492-20517 through `PhloxExperienceAdapter.cs` 79-86).
fn sl_update_store(
    door: &Arc<dyn ServiceDoor>,
    namespace: Uuid,
    key: &[u8],
    value: &[u8],
    check: &[u8],
) -> Result<i32, KvDoorError> {
    if exceeds_quota(door, namespace, key, value, "llUpdateKeyValueSL")? {
        return Ok(SL_QUOTA_EXCEEDED);
    }
    Ok(
        if door.kv_update(namespace, key, value, !check.is_empty(), check)? == "success" {
            SL_OK
        } else {
            SL_UPDATE_FAILED
        },
    )
}

/// The six registrations the thread makes per session at admission (Q445).
///
/// Every one is [`LaneKind::Service`]: the pin's shims `Defer` all six
/// (SyscallShim.cs 6364, 6910, 6916, 6924, 6959, 6965, 6973 — the last
/// argument is `safePush`, false on all of them) and the deferral advisor's
/// switch names none of them, so the `default: return true` arm defers every
/// call (LSLSystemAPI.cs 91-177). The failure values are the shims' own: the
/// four wiki-form names defer with `NULL_KEY`, the three SL names with their
/// wrapper's worst answer (`0,13`, `0,14`, `0,15` — a deadline sweep resumes
/// the script with the text the call answers at once).
///
/// `llUpdateKeyValue` appears once: the two arities park under the one name
/// and `update_body` tells them apart (D167's overload rule, as
/// `llMapBeacon`'s).
pub(crate) fn registrations(
    door: Arc<dyn ServiceDoor>,
    experience: Uuid,
) -> Vec<(&'static str, LaneRegistration)> {
    let null_key = || LaneAnswer::Key(NULL_KEY_TEXT.as_bytes().to_vec());
    let failure_text = |reply: &'static str| LaneAnswer::String(reply.as_bytes().to_vec());
    vec![
        (
            "llCreateKeyValue",
            LaneRegistration {
                kind: LaneKind::Service,
                failure: null_key(),
                body: create_body(Arc::clone(&door), experience),
            },
        ),
        (
            "llReadKeyValue",
            LaneRegistration {
                kind: LaneKind::Service,
                failure: null_key(),
                body: read_body(Arc::clone(&door), experience),
            },
        ),
        (
            "llUpdateKeyValue",
            LaneRegistration {
                kind: LaneKind::Service,
                failure: null_key(),
                body: update_body(Arc::clone(&door), experience),
            },
        ),
        (
            "llCreateKeyValueSL",
            LaneRegistration {
                kind: LaneKind::Service,
                failure: failure_text("0,13"),
                body: create_sl_body(Arc::clone(&door), experience),
            },
        ),
        (
            "llReadKeyValueSL",
            LaneRegistration {
                kind: LaneKind::Service,
                failure: failure_text("0,14"),
                body: read_sl_body(Arc::clone(&door), experience),
            },
        ),
        (
            "llUpdateKeyValueSL",
            LaneRegistration {
                kind: LaneKind::Service,
                failure: failure_text("0,15"),
                body: update_sl_body(door, experience),
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::ServiceHost;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    /// The store's own state and knobs, mirroring the pin's
    /// `KeyValueSlFormTests.FakeStore` (31-106) over NGC's status order
    /// (`ExperienceService.cs` 622-657): the size basis is the pairs' UTF-16
    /// code-unit counts summed, the create answers `full` before `exists`,
    /// and the update answers `missing` before the check and the quota. The
    /// pin's default `ServiceQuota` is `int.MaxValue`; `extra_reported_size`
    /// and `throw` are its knobs.
    struct FakeStore {
        data: BTreeMap<Uuid, BTreeMap<String, String>>,
        extra_reported_size: i64,
        service_quota: i64,
        throw: bool,
        seen: Vec<Uuid>,
    }

    impl Default for FakeStore {
        fn default() -> Self {
            Self {
                data: BTreeMap::new(),
                extra_reported_size: 0,
                service_quota: i64::MAX,
                throw: false,
                seen: Vec::new(),
            }
        }
    }

    fn units(text: &str) -> i64 {
        text.encode_utf16().count() as i64
    }

    /// One session's mock door: the fake store behind the five reaches, the
    /// owner the SL fallback reads, and the store-present flag the wiki
    /// form's gate reads.
    struct MockDoor {
        host: ServiceHost,
        store: Mutex<FakeStore>,
        has_store: bool,
    }

    impl MockDoor {
        fn new() -> Arc<Self> {
            Self::with_store(true)
        }

        /// The door with the store-present flag the wiki form's gate reads:
        /// `false` is the region with no experience service, which
        /// `PhloxExperienceAdapter.IsAvailable` and `HasKeyValueStore` both
        /// answer null for (48, 95).
        fn with_store(has_store: bool) -> Arc<Self> {
            Arc::new(Self {
                host: ServiceHost {
                    prim: Uuid::from_u128(1),
                    owner: Uuid::from_u128(7),
                    item: Uuid::from_u128(9),
                },
                store: Mutex::new(FakeStore::default()),
                has_store,
            })
        }

        fn set_knobs(&self, extra_reported_size: i64, service_quota: i64, throw: bool) {
            let mut store = self.store.lock().unwrap();
            store.extra_reported_size = extra_reported_size;
            store.service_quota = service_quota;
            store.throw = throw;
        }

        fn data(&self, namespace: Uuid) -> BTreeMap<String, String> {
            self.store
                .lock()
                .unwrap()
                .data
                .get(&namespace)
                .cloned()
                .unwrap_or_default()
        }

        fn seen(&self) -> Vec<Uuid> {
            self.store.lock().unwrap().seen.clone()
        }
    }

    impl ServiceDoor for MockDoor {
        fn host(&self) -> ServiceHost {
            self.host
        }

        fn email_next(
            &self,
            _sender: &[u8],
            _subject: &[u8],
        ) -> Option<crate::service::ServiceMail> {
            None
        }

        fn account_email(&self, _id: Uuid) -> Option<Vec<u8>> {
            None
        }

        fn kv_has_store(&self) -> bool {
            self.has_store
        }

        fn kv_size(&self, experience: Uuid) -> Result<i64, KvDoorError> {
            let mut store = self.store.lock().unwrap();
            if store.throw {
                return Err(KvDoorError::Call("store down".to_owned()));
            }
            store.seen.push(experience);
            let used = store
                .data
                .get(&experience)
                .map(|data| data.iter().map(|(k, v)| units(k) + units(v)).sum())
                .unwrap_or(0);
            Ok(used + store.extra_reported_size)
        }

        fn kv_get(&self, experience: Uuid, key: &[u8]) -> Result<Option<Vec<u8>>, KvDoorError> {
            let mut store = self.store.lock().unwrap();
            if store.throw {
                return Err(KvDoorError::Call("store down".to_owned()));
            }
            store.seen.push(experience);
            let key = String::from_utf8_lossy(key).into_owned();
            Ok(store
                .data
                .get(&experience)
                .and_then(|data| data.get(&key))
                .map(|value| value.as_bytes().to_vec()))
        }

        fn kv_create(
            &self,
            experience: Uuid,
            key: &[u8],
            value: &[u8],
        ) -> Result<String, KvDoorError> {
            let mut store = self.store.lock().unwrap();
            if store.throw {
                return Err(KvDoorError::Call("store down".to_owned()));
            }
            store.seen.push(experience);
            let quota = store.service_quota;
            let key = String::from_utf8_lossy(key).into_owned();
            let value = String::from_utf8_lossy(value).into_owned();
            let data = store.data.entry(experience).or_default();
            let used: i64 = data.iter().map(|(k, v)| units(k) + units(v)).sum();
            // The store's own order: the quota first, then the existence
            // (`ExperienceService.cs` 622-637).
            if used + units(&key) + units(&value) > quota {
                return Ok("full".to_owned());
            }
            if data.contains_key(&key) {
                return Ok("exists".to_owned());
            }
            data.insert(key, value);
            Ok("success".to_owned())
        }

        fn kv_update(
            &self,
            experience: Uuid,
            key: &[u8],
            value: &[u8],
            check: bool,
            original: &[u8],
        ) -> Result<String, KvDoorError> {
            let mut store = self.store.lock().unwrap();
            if store.throw {
                return Err(KvDoorError::Call("store down".to_owned()));
            }
            store.seen.push(experience);
            let quota = store.service_quota;
            let key = String::from_utf8_lossy(key).into_owned();
            let value = String::from_utf8_lossy(value).into_owned();
            let original = String::from_utf8_lossy(original).into_owned();
            let Some(data) = store.data.get_mut(&experience) else {
                return Ok("missing".to_owned());
            };
            let Some(existing) = data.get(&key) else {
                return Ok("missing".to_owned());
            };
            if check && *existing != original {
                return Ok("mismatch".to_owned());
            }
            let used: i64 = data.iter().map(|(k, v)| units(k) + units(v)).sum();
            if (used - units(existing)) + units(&value) > quota {
                return Ok("full".to_owned());
            }
            data.insert(key, value);
            Ok("success".to_owned())
        }
    }

    const EXP: Uuid = Uuid::from_u128(0x6363_6363_0000_4000_8000_0000_0000_e001);

    fn s(text: &str) -> LaneArg {
        LaneArg::String(text.as_bytes().to_vec())
    }

    fn flag(value: i64) -> LaneArg {
        LaneArg::Int(value)
    }

    /// Runs one wiki-form body and returns its query key and dataserver
    /// reply.
    fn ask(body: &LaneBody, args: Vec<LaneArg>) -> (String, String) {
        let outcome = body(&args).expect("the body answers");
        let query = outcome.value.bytes().to_vec();
        assert_eq!(
            outcome.value,
            LaneAnswer::Key(query.clone()),
            "the wiki form answers the query key"
        );
        let event = outcome.event.as_ref().expect("the event");
        assert_eq!(event.key, query, "the event carries the query key");
        assert_eq!(outcome.delay_ms, 0, "the pin sleeps nothing");
        assert!(outcome.email.is_none());
        (
            String::from_utf8(query).expect("the key is text"),
            String::from_utf8(event.data.clone()).expect("the reply is text"),
        )
    }

    /// Runs one SL-form body and returns its answer text: at once, no event.
    fn say(body: &LaneBody, args: Vec<LaneArg>) -> String {
        let outcome = body(&args).expect("the body answers");
        assert!(outcome.event.is_none(), "the SL form answers at once");
        assert_eq!(outcome.delay_ms, 0);
        assert!(outcome.email.is_none());
        match &outcome.value {
            LaneAnswer::String(text) => String::from_utf8(text.clone()).expect("the text"),
            other => panic!("the SL form answers a string, got {other:?}"),
        }
    }

    /// The refusal counters are process-global and libtest runs the tests of
    /// one binary in parallel, so a delta reading of one id is only sound
    /// while no competing test raises it: every test in this module that
    /// raises or deltas one of the three key-value bounds holds this lock for
    /// its whole body, the shape `xstate.rs`'s `document_bound_lock` takes.
    fn bound_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    /// One id's `refuse` count, read off the metrics the readout serves: the
    /// counter the limit hit increments, so a gate that stopped reporting
    /// reddens the delta below rather than passing on a quieter log.
    fn refuse_hits(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(0)
    }

    /// The mock door as the trait object the bodies take.
    fn as_door(door: &Arc<MockDoor>) -> Arc<dyn ServiceDoor> {
        let cloned: Arc<MockDoor> = Arc::clone(door);
        cloned
    }

    fn create(door: &Arc<MockDoor>, experience: Uuid) -> LaneBody {
        create_body(as_door(door), experience)
    }

    fn read(door: &Arc<MockDoor>, experience: Uuid) -> LaneBody {
        read_body(as_door(door), experience)
    }

    fn update(door: &Arc<MockDoor>, experience: Uuid) -> LaneBody {
        update_body(as_door(door), experience)
    }

    /// The wiki form's whole chain, the pin's
    /// `CreateReadUpdateDeleteAnswerInDataserver` minus the delete half Q446
    /// owns: create, read, the 4-argument update unchecked and checked, the
    /// 3-argument update, the read back.
    #[test]
    fn create_read_update_answer_in_dataserver() {
        let door = MockDoor::new();
        let (create_body, read_body, update_body) =
            (create(&door, EXP), read(&door, EXP), update(&door, EXP));
        let (_, answer) = ask(&create_body, vec![s("a"), s("one")]);
        assert_eq!(answer, "1,one");
        let (_, answer) = ask(&read_body, vec![s("a")]);
        assert_eq!(answer, "1,one");
        let (_, answer) = ask(&update_body, vec![s("a"), s("two"), flag(0), s("")]);
        assert_eq!(answer, "1,two");
        let (_, answer) = ask(&update_body, vec![s("a"), s("three"), flag(1), s("two")]);
        assert_eq!(answer, "1,three");
        // A non-zero integer checks, as `isChecked != 0` (20616).
        let (_, answer) = ask(&update_body, vec![s("a"), s("four"), flag(2), s("three")]);
        assert_eq!(answer, "1,four");
        // The 3-argument form delegates: the check string is the original.
        let (_, answer) = ask(&update_body, vec![s("a"), s("five"), s("four")]);
        assert_eq!(answer, "1,five");
        let (_, answer) = ask(&read_body, vec![s("a")]);
        assert_eq!(answer, "1,five");
        assert_eq!(door.data(EXP)["a"], "five");
    }

    /// The query keys are distinct random ids, and each event carries the one
    /// the call returned (the pin's `TheCallsReturnDistinctKeysAtOnce` for
    /// the wiki form's three names).
    #[test]
    fn query_keys_are_distinct_and_ride_the_event() {
        let door = MockDoor::new();
        let mut keys = Vec::new();
        for (body, args) in [
            (create(&door, EXP), vec![s("a"), s("1")]),
            (read(&door, EXP), vec![s("a")]),
            (update(&door, EXP), vec![s("a"), s("2"), flag(0), s("")]),
        ] {
            let (query, _) = ask(&body, args);
            keys.push(query);
        }
        for key in &keys {
            assert_eq!(key.len(), 36, "the query is the key's text");
            Uuid::parse_str(key).expect("the query parses");
        }
        let unique: std::collections::HashSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), keys.len(), "the queries are distinct");
    }

    /// The wiki form's create of an existing key: the storage exception, and
    /// the stored value untouched (the pin's
    /// `CreateAnExistingKeyIsStorageException`).
    #[test]
    fn create_an_existing_key_is_storage_exception() {
        let door = MockDoor::new();
        let (create_body, read_body) = (create(&door, EXP), read(&door, EXP));
        let (_, answer) = ask(&create_body, vec![s("a"), s("1")]);
        assert_eq!(answer, "1,1");
        let (_, answer) = ask(&create_body, vec![s("a"), s("2")]);
        assert_eq!(answer, "0,13");
        let (_, answer) = ask(&read_body, vec![s("a")]);
        assert_eq!(answer, "1,1");
    }

    /// The checked update with the wrong original: the retry-update, both
    /// arities, and the stored value untouched (the pin's
    /// `CheckedUpdateWithTheWrongOriginalIsRetryUpdate`).
    #[test]
    fn checked_update_with_the_wrong_original_is_retry_update() {
        let door = MockDoor::new();
        let (create_body, update_body, read_body) =
            (create(&door, EXP), update(&door, EXP), read(&door, EXP));
        ask(&create_body, vec![s("a"), s("1")]);
        let (_, answer) = ask(&update_body, vec![s("a"), s("2"), flag(1), s("not 1")]);
        assert_eq!(answer, "0,15");
        let (_, answer) = ask(&update_body, vec![s("a"), s("3"), s("not 1")]);
        assert_eq!(answer, "0,15");
        let (_, answer) = ask(&read_body, vec![s("a")]);
        assert_eq!(answer, "1,1");
    }

    /// A missing key is created by the wiki form's update, checked or not
    /// (the pin's `UpdatingAMissingKeyCreatesIt`).
    #[test]
    fn updating_a_missing_key_creates_it() {
        let door = MockDoor::new();
        let (update_body, read_body) = (update(&door, EXP), read(&door, EXP));
        let (_, answer) = ask(&update_body, vec![s("x"), s("new"), flag(0), s("")]);
        assert_eq!(answer, "1,new");
        let (_, answer) = ask(&update_body, vec![s("y"), s("new"), flag(1), s("whatever")]);
        assert_eq!(answer, "1,new");
        let (_, answer) = ask(&read_body, vec![s("x")]);
        assert_eq!(answer, "1,new");
        let (_, answer) = ask(&read_body, vec![s("y")]);
        assert_eq!(answer, "1,new");
    }

    /// The empty value reads back as one comma, and a value with commas comes
    /// back whole (the pin's `AnEmptyValueReadsBackAsOneComma` and
    /// `AValueWithCommasComesBackWhole`).
    #[test]
    fn empty_and_comma_values_read_back() {
        let door = MockDoor::new();
        let (create_body, read_body) = (create(&door, EXP), read(&door, EXP));
        let (_, answer) = ask(&create_body, vec![s("e"), s("")]);
        assert_eq!(answer, "1,");
        let (_, answer) = ask(&read_body, vec![s("e")]);
        assert_eq!(answer, "1,");
        let (_, answer) = ask(&create_body, vec![s("c"), s("x,y,z")]);
        assert_eq!(answer, "1,x,y,z");
        let (_, answer) = ask(&read_body, vec![s("c")]);
        assert_eq!(answer, "1,x,y,z");
    }

    /// The wiki form's argument gates: an empty key, a 1012-byte key and a
    /// 506-`é` key (1012 bytes) all answer `0,3`, and a 1011-byte key writes
    /// (the pin's `AnEmptyOrTooLongKeyIsInvalidParameters`).
    #[test]
    fn empty_or_too_long_key_is_invalid_parameters() {
        // The bound this test trips reports on a process-global counter:
        // `bound_lock` keeps a competing raise out of the delta below.
        let _guard = bound_lock();
        let door = MockDoor::new();
        let (create_body, read_body, update_body) =
            (create(&door, EXP), read(&door, EXP), update(&door, EXP));
        let wide = "é".repeat(506);
        assert_eq!(wide.len(), 1012);
        let k1011 = "k".repeat(1011);
        let k1012 = format!("{k1011}k");
        for (body, args) in [
            (&create_body, vec![s(""), s("v")]),
            (&read_body, vec![s("")]),
            (&update_body, vec![s(""), s("v"), flag(0), s("")]),
            (&create_body, vec![s(&k1012), s("v")]),
            (&read_body, vec![s(&k1012)]),
            (&update_body, vec![s(&k1012), s("v"), flag(0), s("")]),
            (&create_body, vec![s(&wide), s("v")]),
        ] {
            let (_, answer) = ask(body, args);
            assert_eq!(answer, "0,3");
        }
        let (_, answer) = ask(&create_body, vec![s(&k1011), s("v")]);
        assert_eq!(answer, "1,v");
    }

    /// The two key-length rules told apart: 1011 `é` characters are 2022 UTF-8
    /// bytes and 1011 UTF-16 code units, so the wiki form refuses the key
    /// `0,3` while the SL create accepts it (20445's `key.Length` against
    /// 20562's `KvBytes`).
    #[test]
    fn the_wiki_form_counts_bytes_and_the_sl_form_counts_code_units() {
        // The bound this test trips reports on a process-global counter:
        // `bound_lock` keeps a competing raise out of the delta below.
        let _guard = bound_lock();
        let door = MockDoor::new();
        let wide = "é".repeat(1011);
        assert_eq!(wide.len(), 2022);
        assert_eq!(wide.encode_utf16().count(), 1011);
        let (_, answer) = ask(&create(&door, EXP), vec![s(&wide), s("v")]);
        assert_eq!(answer, "0,3");
        let answer = say(&create_sl_body(as_door(&door), EXP), vec![s(&wide), s("v")]);
        assert_eq!(answer, "1,v");
        let stored = door.data(EXP);
        assert_eq!(stored.len(), 1);
        let key = stored.keys().next().expect("the key");
        assert_eq!(key.encode_utf16().count(), 1011);
    }

    /// The key cap reports on `script.key-value-key-bytes` from both families
    /// and only from the length trip. The three wiki names measure UTF-8 bytes
    /// (`BadKvKey` 20562 through `KvBytes` 20426) and the two SL names measure
    /// UTF-16 code units (20445, 20494), so the five refusals below leave five
    /// refuses under the one configured value of 1,011 and the readout carries
    /// the unit each route measured — a 1012-byte wiki key and a 1012-code-unit
    /// SL key, 2024 bytes wide. Nothing else leaves one: the three empty keys
    /// name nothing and cross no bound, the two keys at the cap write, and
    /// `llReadKeyValueSL` measures no length at all (20474), so its over-long
    /// key reads and reports nothing.
    #[test]
    fn the_key_cap_reports_only_the_length_trip() {
        let _guard = bound_lock();
        let before = refuse_hits(ferroan_diag::SCRIPT_KEY_VALUE_KEY_BYTES);
        let door = MockDoor::new();
        let k1011 = "k".repeat(MAX_KEY_BYTES);
        let k1012 = format!("{k1011}k");
        let wide1011 = "é".repeat(MAX_KEY_BYTES);
        let wide1012 = "é".repeat(MAX_KEY_BYTES + 1);
        assert_eq!(wide1012.len(), 2 * (MAX_KEY_BYTES + 1), "1012 é in bytes");
        assert_eq!(
            wide1012.encode_utf16().count(),
            MAX_KEY_BYTES + 1,
            "1012 é in code units"
        );
        // The wiki form's three names refuse the 1012-byte key `0,3`.
        for (body, args) in [
            (create(&door, EXP), vec![s(&k1012), s("v")]),
            (read(&door, EXP), vec![s(&k1012)]),
            (update(&door, EXP), vec![s(&k1012), s("v"), flag(0), s("")]),
        ] {
            let (_, answer) = ask(&body, args);
            assert_eq!(answer, "0,3");
        }
        // The SL forms refuse the 1012-code-unit key, whose `-1` the two
        // wrappers fold to `0,13` (20722) and `0,15` (20744).
        assert_eq!(
            say(
                &create_sl_body(as_door(&door), EXP),
                vec![s(&wide1012), s("v")]
            ),
            "0,13"
        );
        assert_eq!(
            say(
                &update_sl_body(as_door(&door), EXP),
                vec![s(&wide1012), s("v"), s("")]
            ),
            "0,15"
        );
        assert_eq!(
            refuse_hits(ferroan_diag::SCRIPT_KEY_VALUE_KEY_BYTES) - before,
            5,
            "the five length trips left five refuses"
        );
        // The controls leave none: the three empty keys, the key at the cap on
        // both families, and the SL read's over-long key.
        assert_eq!(ask(&create(&door, EXP), vec![s(""), s("v")]).1, "0,3");
        assert_eq!(ask(&read(&door, EXP), vec![s("")]).1, "0,3");
        assert_eq!(
            ask(&update(&door, EXP), vec![s(""), s("v"), flag(0), s("")]).1,
            "0,3"
        );
        assert_eq!(ask(&create(&door, EXP), vec![s(&k1011), s("v")]).1, "1,v");
        assert_eq!(ask(&read(&door, EXP), vec![s(&k1011)]).1, "1,v");
        assert_eq!(
            say(
                &create_sl_body(as_door(&door), EXP),
                vec![s(&wide1011), s("v")]
            ),
            "1,v"
        );
        assert_eq!(
            say(&read_sl_body(as_door(&door), EXP), vec![s(&wide1012)]),
            "0,14"
        );
        assert_eq!(
            refuse_hits(ferroan_diag::SCRIPT_KEY_VALUE_KEY_BYTES) - before,
            5,
            "the seven controls left no sixth refuse"
        );
    }

    /// The value cap reports on `script.key-value-value-bytes` from all four
    /// writes that carry a value (`BadKvValue` 20572 at 20578, 20612, 20446
    /// and 20495 — one number and one unit on both families) and only from the
    /// length trip: the empty value reads back `1,` and the 4095-byte value
    /// writes, neither leaving a refuse.
    #[test]
    fn the_value_cap_reports_only_the_length_trip() {
        let _guard = bound_lock();
        let before = refuse_hits(ferroan_diag::SCRIPT_KEY_VALUE_VALUE_BYTES);
        let door = MockDoor::new();
        let v4096 = "x".repeat(MAX_VALUE_BYTES + 1);
        for (body, args) in [
            (create(&door, EXP), vec![s("a"), s(&v4096)]),
            (update(&door, EXP), vec![s("a"), s(&v4096), flag(0), s("")]),
        ] {
            let (_, answer) = ask(&body, args);
            assert_eq!(answer, "0,3");
        }
        assert_eq!(
            say(
                &create_sl_body(as_door(&door), EXP),
                vec![s("b"), s(&v4096)]
            ),
            "0,3"
        );
        assert_eq!(
            say(
                &update_sl_body(as_door(&door), EXP),
                vec![s("b"), s(&v4096), s("")]
            ),
            "0,3"
        );
        assert_eq!(
            refuse_hits(ferroan_diag::SCRIPT_KEY_VALUE_VALUE_BYTES) - before,
            4,
            "the four length trips left four refuses"
        );
        // The controls: the empty value and the value at the cap.
        assert_eq!(ask(&create(&door, EXP), vec![s("e"), s("")]).1, "1,");
        let v4095 = "x".repeat(MAX_VALUE_BYTES);
        assert_eq!(
            ask(&create(&door, EXP), vec![s("f"), s(&v4095)]).1,
            format!("1,{v4095}")
        );
        assert_eq!(
            refuse_hits(ferroan_diag::SCRIPT_KEY_VALUE_VALUE_BYTES) - before,
            4,
            "the two controls left no fifth refuse"
        );
    }

    /// The wiki form's quota gates: the 128 MiB projection answers `0,11`
    /// before any write for both the create and the update, and a pair that
    /// fits writes (the pin's `QuotaExceededFromPhloxsLimitAndFromTheStore`,
    /// its Phlox half).
    #[test]
    fn quota_exceeded_from_the_wiki_limit() {
        // The bound this test trips reports on a process-global counter:
        // `bound_lock` keeps a competing raise out of the delta below.
        let _guard = bound_lock();
        let door = MockDoor::new();
        door.set_knobs(MAX_DATA_QUOTA - 4, i64::MAX, false);
        let (create_body, update_body) = (create(&door, EXP), update(&door, EXP));
        let (_, answer) = ask(&create_body, vec![s("a"), s("1234")]);
        assert_eq!(answer, "0,11");
        let (_, answer) = ask(&update_body, vec![s("b"), s("1234"), flag(0), s("")]);
        assert_eq!(answer, "0,11");
        let (_, answer) = ask(&create_body, vec![s("c"), s("1")]);
        assert_eq!(answer, "1,1");
        // The refused calls wrote nothing: the store holds only `c`.
        assert!(!door.data(EXP).contains_key("a"));
        assert!(!door.data(EXP).contains_key("b"));
    }

    /// The update's projection is delta-aware at the boundary: with the
    /// store's reported size one byte under the quota plus the pair it holds,
    /// a same-size swap projects to exactly the quota and passes while a
    /// one-byte grow and a new key's create are both refused (20431-20438).
    #[test]
    fn the_update_projection_is_delta_aware() {
        // The bound this test trips reports on a process-global counter:
        // `bound_lock` keeps a competing raise out of the delta below.
        let _guard = bound_lock();
        let door = MockDoor::new();
        let create_body = create(&door, EXP);
        let update_body = update(&door, EXP);
        // Write the pair honestly first: a=1+4=5 units held.
        let (_, answer) = ask(&create_body, vec![s("a"), s("1234")]);
        assert_eq!(answer, "1,1234");
        // Now the store reports 5 held + (quota - 5): a same-size swap
        // projects to exactly the quota, a grow to one over.
        door.set_knobs(MAX_DATA_QUOTA - 5, i64::MAX, false);
        let (_, answer) = ask(&update_body, vec![s("a"), s("5678"), flag(0), s("")]);
        assert_eq!(
            answer, "1,5678",
            "the swap projects to the size the store holds"
        );
        let (_, answer) = ask(&update_body, vec![s("a"), s("56789"), flag(0), s("")]);
        assert_eq!(answer, "0,11", "the grow projects one byte over");
        let (_, answer) = ask(&create_body, vec![s("b"), s("1")]);
        assert_eq!(answer, "0,11", "the create's non-delta pre-check refuses");
    }

    /// A store whose reported size is smaller than the pair it returns for
    /// the key — the projection's two reaches (20431-20438 read
    /// `DataSizeKeyValue` then `ReadKeyValue`) straddling a concurrent grow
    /// of that key, or a backend whose size basis differs from the pair's —
    /// makes `used - old_pair` negative. The pin's C# computes that negative
    /// and answers no-refusal, and Rust's `i64` holds a negative without
    /// panicking — subtraction overflows only past `i64::MIN`, and the
    /// production size arrives as the store's own `i32` count through the
    /// door (`ferroan-region` `experience.rs` 649, `i64::from` at
    /// `service_door.rs` 229), with the pair capped by the key and value
    /// gates — so the projection stays far inside the range on every
    /// reachable input. It therefore neither panics nor invents a quota
    /// refusal: the call proceeds to the store's own status, as the pin's
    /// does.
    #[test]
    fn an_inconsistent_store_size_neither_panics_nor_refuses() {
        let door = MockDoor::new();
        let (create_body, update_body) = (create(&door, EXP), update(&door, EXP));
        // Write the pair honestly first: a=1234 holds 5 units.
        let (_, answer) = ask(&create_body, vec![s("a"), s("1234")]);
        assert_eq!(answer, "1,1234");
        // The store now reports 2 held — smaller than the 5-unit pair it
        // returns for `a`, the inconsistent-read case — and the swap to a
        // same-size value projects to 2, nowhere near the quota. The
        // intermediate `used - old_pair` is -3, a valid i64 the debug build's
        // overflow checks pass without a panic.
        door.set_knobs(-3, i64::MAX, false);
        let (_, answer) = ask(&update_body, vec![s("a"), s("5678"), flag(0), s("")]);
        assert_eq!(
            answer, "1,5678",
            "a negative projection is the pin's no-refusal, not a quota error"
        );
        // The write landed: the store holds the new value.
        assert_eq!(door.data(EXP).get("a").map(String::as_str), Some("5678"));
    }
    /// The store's own quota answers `full` → `0,11` for the wiki create, and
    /// the update's projection answers it too (the pin's
    /// `QuotaExceededFromPhloxsLimitAndFromTheStore`, its NGC half).
    #[test]
    fn quota_from_the_store_answers_full() {
        let door = MockDoor::new();
        door.set_knobs(0, 6, false);
        let (create_body, update_body) = (create(&door, EXP), update(&door, EXP));
        let (_, answer) = ask(&create_body, vec![s("a"), s("12345")]);
        assert_eq!(answer, "1,12345");
        let (_, answer) = ask(&create_body, vec![s("b"), s("12345")]);
        assert_eq!(answer, "0,11");
        let (_, answer) = ask(&update_body, vec![s("a"), s("123456789"), flag(0), s("")]);
        assert_eq!(answer, "0,11");
    }

    /// The SL forms' quota gates answer the pin's `0,11` before any write,
    /// which no other test in this set drives: the recording's quota and
    /// quota-store sections call only the wiki names, so the two wrappers'
    /// `SL_QUOTA_EXCEEDED` arms and the two store halves' refusals would
    /// otherwise go uncovered. `llCreateKeyValueSL`'s pre-check returns `-5`
    /// at LSLSystemAPI.cs 20459-20460, under the comment at 20456-20458 that
    /// reads "Quota check BEFORE the write ... No write.";
    /// `llUpdateKeyValueSL`'s delta-aware projection returns it at
    /// 20505-20506 over `ExceedsQuota` (20431-20438); and each wrapper folds
    /// `-5` to `"0," + XP_ERROR_QUOTA_EXCEEDED` (20717-20718,
    /// 20739-20740; SlConst.cs 429 = 11). The knobs are the wiki form's
    /// test's: the store reports `MAX_DATA_QUOTA - 4` held, so the five-unit
    /// pair is one over and the two-unit pair fits.
    #[test]
    fn sl_quota_exceeded_answers_eleven_and_writes_nothing() {
        // The bound this test trips reports on a process-global counter:
        // `bound_lock` keeps a competing raise out of the delta below.
        let _guard = bound_lock();
        let door = MockDoor::new();
        door.set_knobs(MAX_DATA_QUOTA - 4, i64::MAX, false);
        let (create_body, update_body) = (
            create_sl_body(as_door(&door), EXP),
            update_sl_body(as_door(&door), EXP),
        );
        let answer = say(&create_body, vec![s("a"), s("1234")]);
        assert_eq!(answer, "0,11");
        let answer = say(&update_body, vec![s("b"), s("1234"), s("")]);
        assert_eq!(answer, "0,11");
        let answer = say(&create_body, vec![s("c"), s("1")]);
        assert_eq!(answer, "1,1");
        // The refused calls wrote nothing: the store holds only `c`.
        assert!(!door.data(EXP).contains_key("a"));
        assert!(!door.data(EXP).contains_key("b"));
        assert_eq!(door.data(EXP).len(), 1);
    }

    /// The 128 MiB quota reports on `script.key-value-quota-bytes` from the
    /// four gates that read it and from no other: the wiki create's own
    /// pre-check (20580), the wiki update's `ExceedsQuota` (20614), the SL
    /// create's (20459-20460) and the SL update's (20505), each under its own
    /// route. A pair that fits writes without one, and the store's own quota —
    /// its `full` status answered `0,11` at 20585 and 20625, the service's
    /// 16 MiB-class `ServiceQuota` and not this number — leaves no id here, as
    /// the last door's two calls witness.
    #[test]
    fn the_quota_reports_the_four_gates_and_not_the_store_s_own_full() {
        let _guard = bound_lock();
        let before = refuse_hits(ferroan_diag::SCRIPT_KEY_VALUE_QUOTA_BYTES);
        // The wiki create and the wiki update of a new key: the store reports
        // four under the quota, so the five-unit pair projects one over.
        let door = MockDoor::new();
        door.set_knobs(MAX_DATA_QUOTA - 4, i64::MAX, false);
        assert_eq!(ask(&create(&door, EXP), vec![s("a"), s("1234")]).1, "0,11");
        assert_eq!(
            ask(&update(&door, EXP), vec![s("b"), s("1234"), flag(0), s("")]).1,
            "0,11"
        );
        // The SL create, the same shape under its own route.
        let door = MockDoor::new();
        door.set_knobs(MAX_DATA_QUOTA - 4, i64::MAX, false);
        assert_eq!(
            say(
                &create_sl_body(as_door(&door), EXP),
                vec![s("a"), s("1234")]
            ),
            "0,11"
        );
        // The SL update's delta-aware projection: the pair written first
        // leaves the store reporting exactly the quota, so the swap to a
        // five-unit value is one over.
        let door = MockDoor::new();
        door.set_knobs(MAX_DATA_QUOTA - 5, i64::MAX, false);
        assert_eq!(
            say(
                &create_sl_body(as_door(&door), EXP),
                vec![s("a"), s("1234")]
            ),
            "1,1234",
            "the pair that lands exactly on the quota writes"
        );
        assert_eq!(
            say(
                &update_sl_body(as_door(&door), EXP),
                vec![s("a"), s("56789"), s("")]
            ),
            "0,11"
        );
        assert_eq!(
            refuse_hits(ferroan_diag::SCRIPT_KEY_VALUE_QUOTA_BYTES) - before,
            4,
            "the four gates left four refuses"
        );
        // The controls: a create that fits, and the store's own `full`.
        let door = MockDoor::new();
        door.set_knobs(0, 6, false);
        assert_eq!(
            ask(&create(&door, EXP), vec![s("a"), s("12345")]).1,
            "1,12345"
        );
        assert_eq!(ask(&create(&door, EXP), vec![s("b"), s("12345")]).1, "0,11");
        assert_eq!(
            refuse_hits(ferroan_diag::SCRIPT_KEY_VALUE_QUOTA_BYTES) - before,
            4,
            "the store's own `full` left no fifth refuse"
        );
    }

    /// A throwing store is the storage exception for every wiki call
    /// (the pin's `AStoreFailureIsStorageExceptionForEveryCall`, minus the
    /// count/keys/size names Q446 owns), and the SL forms fold it into their
    /// own wrapper defaults.
    #[test]
    fn a_store_failure_is_storage_exception_for_every_call() {
        let door = MockDoor::new();
        door.set_knobs(0, i64::MAX, true);
        for (body, args) in [
            (create(&door, EXP), vec![s("a"), s("1")]),
            (read(&door, EXP), vec![s("a")]),
            (update(&door, EXP), vec![s("a"), s("2"), flag(0), s("")]),
            (update(&door, EXP), vec![s("a"), s("2"), s("")]),
        ] {
            let (_, answer) = ask(&body, args);
            assert_eq!(answer, "0,13");
        }
        let answer = say(&create_sl_body(as_door(&door), EXP), vec![s("a"), s("1")]);
        assert_eq!(answer, "0,13");
        let answer = say(
            &update_sl_body(as_door(&door), EXP),
            vec![s("a"), s("2"), s("")],
        );
        assert_eq!(answer, "0,15");
        // The SL read folds the throw into its empty text: `0,14`.
        let answer = say(&read_sl_body(as_door(&door), EXP), vec![s("a")]);
        assert_eq!(answer, "0,14");
    }

    /// A region with no store answers `0,12` for every wiki call (the pin's
    /// `ARegionWithNoExperienceServiceAnswersStoreDisabled`), and the SL
    /// forms never answer it: the null adapter falls to the owner namespace
    /// and the write answers without one.
    #[test]
    fn a_region_with_no_store_answers_store_disabled_on_the_wiki_form() {
        let door = MockDoor::with_store(false);
        for (body, args) in [
            (create(&door, EXP), vec![s("a"), s("1")]),
            (read(&door, EXP), vec![s("a")]),
            (update(&door, EXP), vec![s("a"), s("2"), flag(1), s("1")]),
            (update(&door, EXP), vec![s("a"), s("2"), s("1")]),
        ] {
            let (_, answer) = ask(&body, args);
            assert_eq!(answer, "0,12");
        }
        // The SL create with no adapter answers the duplicate without a write.
        let answer = say(&create_sl_body(as_door(&door), EXP), vec![s("a"), s("1")]);
        assert_eq!(answer, "0,13");
        // The SL update with no adapter answers the check-failed default.
        let answer = say(
            &update_sl_body(as_door(&door), EXP),
            vec![s("a"), s("2"), s("1")],
        );
        assert_eq!(answer, "0,15");
        // The SL read with no adapter reads nothing: `0,14`.
        let answer = say(&read_sl_body(as_door(&door), EXP), vec![s("a")]);
        assert_eq!(answer, "0,14");
        assert!(door.seen().is_empty(), "no store was touched");
    }

    /// A script with no experience answers `0,5` on the wiki form and the
    /// store is never touched (the pin's
    /// `EverySlNameWithNoExperienceAnswersFiveAndTouchesNothing` for the
    /// wiki names — its SL half is the owner-fallback test below).
    #[test]
    fn no_experience_answers_five_and_touches_nothing() {
        let door = MockDoor::new();
        for (body, args) in [
            (create(&door, Uuid::nil()), vec![s("a"), s("1")]),
            (read(&door, Uuid::nil()), vec![s("a")]),
            (
                update(&door, Uuid::nil()),
                vec![s("a"), s("2"), flag(1), s("1")],
            ),
            (update(&door, Uuid::nil()), vec![s("a"), s("2"), s("1")]),
        ] {
            let (_, answer) = ask(&body, args);
            assert_eq!(answer, "0,5");
        }
        assert!(door.seen().is_empty(), "the store was never called");
        assert!(door.data(EXP).is_empty());
    }

    /// The SL names with no experience keep the owner's id: the create
    /// writes under it, the checked update CASes against it and the read
    /// comes back, while the wiki read of the same key answers `0,5`
    /// (the pin's `PhloxsOwnNamesWithNoExperienceKeepTheOwnersId`, minus the
    /// clear half Q446 owns).
    #[test]
    fn sl_names_with_no_experience_keep_the_owners_id() {
        let door = MockDoor::new();
        let owner = door.host().owner;
        let answer = say(
            &create_sl_body(as_door(&door), Uuid::nil()),
            vec![s("a"), s("1")],
        );
        assert_eq!(answer, "1,1");
        let answer = say(
            &update_sl_body(as_door(&door), Uuid::nil()),
            vec![s("a"), s("2"), s("1")],
        );
        assert_eq!(answer, "1,2");
        let answer = say(&read_sl_body(as_door(&door), Uuid::nil()), vec![s("a")]);
        assert_eq!(answer, "1,2");
        let (_, answer) = ask(&read(&door, Uuid::nil()), vec![s("a")]);
        assert_eq!(answer, "0,5");
        assert_eq!(door.data(owner)["a"], "2");
        assert!(door.data(EXP).is_empty());
        assert!(door.seen().iter().all(|seen| *seen == owner));
    }

    /// The SL create and update keep the 4095-byte value limit: 4095 writes,
    /// 4096 answers `0,3` and writes nothing (the pin's
    /// `TheSlSuffixedNamesKeepTheValueLimitToo`, ASCII stand-ins for its
    /// two-byte constructions).
    #[test]
    fn sl_names_keep_the_value_limit() {
        // The bound this test trips reports on a process-global counter:
        // `bound_lock` keeps a competing raise out of the delta below.
        let _guard = bound_lock();
        let door = MockDoor::new();
        let v4095 = "x".repeat(4095);
        let v4096 = "x".repeat(4096);
        let answer = say(
            &create_sl_body(as_door(&door), EXP),
            vec![s("s"), s(&v4095)],
        );
        assert_eq!(answer, format!("1,{v4095}"));
        let answer = say(
            &create_sl_body(as_door(&door), EXP),
            vec![s("t"), s(&v4096)],
        );
        assert_eq!(answer, "0,3");
        assert!(!door.data(EXP).contains_key("t"));
        let answer = say(
            &update_sl_body(as_door(&door), EXP),
            vec![s("s"), s(&v4096), s(&v4095)],
        );
        assert_eq!(answer, "0,3");
        let answer = say(
            &update_sl_body(as_door(&door), EXP),
            vec![s("s"), s("y"), s(&v4095)],
        );
        assert_eq!(answer, "1,y");
        // The wiki form keeps the same limit on both names.
        let (_, answer) = ask(&create(&door, EXP), vec![s("u"), s(&v4096)]);
        assert_eq!(answer, "0,3");
        let (_, answer) = ask(&update(&door, EXP), vec![s("s"), s(&v4096), flag(0), s("")]);
        assert_eq!(answer, "0,3");
    }

    /// The SL forms' own gates: the empty key answers each name's wrapper
    /// default — create `0,13`, update `0,15`, read `0,14` — the SL update
    /// never creates a missing key (`0,15` and nothing written), and the SL
    /// read of a stored empty value answers `0,14` where the wiki form reads
    /// `1,` (20725-20732's `IsNullOrEmpty` against 20596's null test).
    #[test]
    fn sl_gates_and_the_empty_value_quirk() {
        let door = MockDoor::new();
        let answer = say(&create_sl_body(as_door(&door), EXP), vec![s(""), s("v")]);
        assert_eq!(answer, "0,13");
        let answer = say(
            &update_sl_body(as_door(&door), EXP),
            vec![s(""), s("v"), s("")],
        );
        assert_eq!(answer, "0,15");
        let answer = say(&read_sl_body(as_door(&door), EXP), vec![s("")]);
        assert_eq!(answer, "0,14");
        // The SL update of a missing key.
        let answer = say(
            &update_sl_body(as_door(&door), EXP),
            vec![s("zz"), s("1"), s("")],
        );
        assert_eq!(answer, "0,15");
        assert!(!door.data(EXP).contains_key("zz"));
        // The stored empty value: the wiki form reads it back, the SL form
        // answers the key-not-found.
        ask(&create(&door, EXP), vec![s("e"), s("")]);
        let (_, answer) = ask(&read(&door, EXP), vec![s("e")]);
        assert_eq!(answer, "1,");
        let answer = say(&read_sl_body(as_door(&door), EXP), vec![s("e")]);
        assert_eq!(answer, "0,14");
        // The SL read of a missing key, and the duplicate create.
        let answer = say(&read_sl_body(as_door(&door), EXP), vec![s("zz")]);
        assert_eq!(answer, "0,14");
        let answer = say(&create_sl_body(as_door(&door), EXP), vec![s("e"), s("9")]);
        assert_eq!(answer, "0,13");
    }

    /// The wiki update's arity rule: a wire that is neither three nor four
    /// arguments, nor carries the 4-argument form's integer, is the lane's
    /// own fault, as a mail call's mismatched wire is (service.rs's
    /// `two_strings`).
    #[test]
    fn update_refuses_a_wire_the_signatures_cannot_produce() {
        let door = MockDoor::new();
        let body = update(&door, EXP);
        assert!(body(&[s("a"), s("1")]).is_err());
        assert!(body(&[s("a"), s("1"), s("2"), s("3"), s("4")]).is_err());
        assert!(body(&[s("a"), s("1"), s("2"), s("3")]).is_err());
        assert!(create(&door, EXP)(&[s("a")]).is_err());
        assert!(read(&door, EXP)(&[s("a"), s("1")]).is_err());
    }

    /// The six registrations: the service lane, the shims' own failure
    /// values, and one `llUpdateKeyValue` entry covering both arities.
    #[test]
    fn registrations_carry_the_shims_failure_values() {
        let door = MockDoor::new();
        let registrations = registrations(as_door(&door), EXP);
        let names: Vec<_> = registrations.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            vec![
                "llCreateKeyValue",
                "llReadKeyValue",
                "llUpdateKeyValue",
                "llCreateKeyValueSL",
                "llReadKeyValueSL",
                "llUpdateKeyValueSL",
            ]
        );
        for (_, registration) in &registrations {
            assert_eq!(registration.kind, LaneKind::Service);
        }
        let failure = |name: &str| {
            registrations
                .iter()
                .find(|(registered, _)| *registered == name)
                .expect("the registration")
                .1
                .failure
                .clone()
        };
        assert_eq!(
            failure("llCreateKeyValue"),
            LaneAnswer::Key(NULL_KEY_TEXT.as_bytes().to_vec())
        );
        assert_eq!(
            failure("llReadKeyValue"),
            LaneAnswer::Key(NULL_KEY_TEXT.as_bytes().to_vec())
        );
        assert_eq!(
            failure("llUpdateKeyValue"),
            LaneAnswer::Key(NULL_KEY_TEXT.as_bytes().to_vec())
        );
        assert_eq!(
            failure("llCreateKeyValueSL"),
            LaneAnswer::String(b"0,13".to_vec())
        );
        assert_eq!(
            failure("llReadKeyValueSL"),
            LaneAnswer::String(b"0,14".to_vec())
        );
        assert_eq!(
            failure("llUpdateKeyValueSL"),
            LaneAnswer::String(b"0,15".to_vec())
        );
    }

    /// A key-typed argument reads as its text: LSL's implicit key-to-string
    /// cast can put a key on a string-declared argument's wire.
    #[test]
    fn a_key_argument_reads_as_its_text() {
        let door = MockDoor::new();
        let key = LaneArg::Key(EXP.as_bytes().to_vec());
        let outcome = create(&door, EXP)(&[key, s("v")]).expect("the body answers");
        assert_eq!(
            String::from_utf8(outcome.event.expect("the event").data).expect("text"),
            "1,v"
        );
        let outcome = read(&door, EXP)(&[LaneArg::Key(b"missing".to_vec())]).expect("the body");
        assert_eq!(
            String::from_utf8(outcome.event.expect("the event").data).expect("text"),
            "0,14"
        );
    }
}
