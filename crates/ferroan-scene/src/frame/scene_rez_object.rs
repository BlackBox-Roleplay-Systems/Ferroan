// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q450f (P4.G6.4 part (b)), the two rez lane calls `llRezObject` and
//! `llRezAtRoot`: the per-session bodies and the factory the region frame
//! installs on the script thread at startup.
//!
//! The row lands here and not in `frame.rs` because that file is busy: this
//! module is the factory and the two bodies and nothing else, and `frame.rs`
//! carries the one `mod` line and the two refusal shouts. The rez path itself
//! is [`crate::script_rez`]'s — `checked`, the queue, the plan and the
//! placement — which Q450d and Q450e landed, and the binding is
//! `crates/ferroan-scripting/src/bindings/rez_object.cpp`. What was missing
//! between the two is this module: the marker declared the two names, and the
//! lane had no body for either, so a script calling one faulted with the
//! lane's own "no service body is registered for" message.
//!
//! The pin's bodies are `LSLSystemAPI.cs` 6403-6407 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` — `llRezObject` and
//! `llRezAtRoot`, five operands each, both delegating to `RezObjectInternal`
//! and differing in nothing but the `atRoot` flag — with `RezChecked` 6456-6497
//! behind them and the two shims `SyscallShim.cs` 2198-2211 and 3869-3882.
//! Both shims pop last argument first and then hand the body to `RunAsync`, so
//! the call leaves the script thread; Ferroan's counterpart is the async lane's
//! drain worker, which is why [`rez_lane_factory`] registers `LaneKind::Async`
//! and why the body below may block on the frame's answer. The flag moves the
//! position only for a group of more than one prim (`Scene.Inventory.cs`
//! 3376-3420), which the scene cannot add after startup, so it changes nothing
//! here and is carried for the binding's shape, as
//! [`crate::script_rez::ScriptRezRequest::at_root`] says.
//!
//! Two things the body carries out of the frame's
//! [`crate::script_rez::ScriptRezAnswer`] are the pin's own, and they are the
//! whole of what crosses back: `sleep_ms` as [`LaneOutcome::delay_ms`], which
//! is `ScriptSleep(100)` at 6476 on a missing item and at 6496 on a success and
//! nothing on the other four of `RezChecked`'s six branches — the NaN rotation
//! at 6463, the distance at 6466-6469, the not-an-object at 6479-6483 and the
//! world's own refusal at 6485-6494 — and nothing at all for the refusal's
//! text. The pin's `ShoutError` (658-662) reaches
//! `HostSimChat` (670-683), which is `Scene.SimChat` from the body's own
//! thread, and the frame owns the scene (D39), so the frame speaks it at the
//! point of refusal — before the reply, in the pin's order — and the lane's
//! outcome carries no shout slot, the same split Q451's transfer refusal took
//! ([`super::scene_derez_transfer_ownership`]). `HostSimChat` runs no
//! `ChatSleep`, so the line costs the call nothing and the two pauses this row
//! has are `ScriptSleep(100)`'s alone.

use super::*;

use crate::script_rez::{ScriptRezAnswer, ScriptRezRequest};
use ferroan_scripting::{
    LaneAnswer, LaneArg, LaneFault, LaneKind, LaneOutcome, LaneRegistration, RezLaneFactory,
    SceneOwner, ServiceHost,
};

/// The void outcome both bodies answer with: neither pin shim returns anything
/// to the script. `Shim_llRezObject`'s delegate is `void` and calls
/// `self._systemAPI.llRezObject(...)` (`SyscallShim.cs` 2207-2211), whose own
/// `string` return the `public void` declaration at 6403 drops, and
/// `Shim_llRezAtRoot` is the same shape at 3878-3882. The key
/// `RezObjectInternal` keeps (6439-6445) reaches a script only through
/// `iwRezObject`'s and `iwRezAtRoot`'s `SysReturn` (6510-6515), and that is the
/// `iw` family, not these two.
fn void_outcome() -> LaneOutcome {
    LaneOutcome {
        value: LaneAnswer::Void,
        delay_ms: 0,
        event: None,
        email: None,
    }
}

/// The factory the region frame installs on the script thread at startup
/// (Q450f): one body per name, built over the frame's own request channel,
/// because each carries the host the script runs on and the frame thread owns
/// the scene state (D39). The shape is [`super::scene_damage_health::damage_lane_factory`]'s
/// and [`super::scene_derez_transfer_ownership::transfer_lane_factory`]'s: the
/// pin's `LSLSystemAPI` is a per-script object and reads `m_host` off itself, so
/// every session gets its own body and a name the factory does not build
/// answers `None`, which leaves the call faulting with the lane's own message.
///
/// `llRezObject` and `llRezAtRoot` differ in nothing but the flag, so the two
/// arms build the same body over a different `at_root`.
pub(crate) fn rez_lane_factory(requests: Sender<Request>) -> RezLaneFactory {
    Arc::new(move |name: &str, host: &ServiceHost| {
        // One clone of the channel per registration: the factory is an `Fn`, so
        // it cannot move the one it holds, and every body it builds owns a
        // sender of its own.
        // The name crosses as a `&'static str` and not as the caller's `&str`:
        // the body is an `Arc<dyn Fn>` and has to outlive this call, and the
        // two names it may hold are the two it matches.
        let (at_root, name) = match name {
            "llRezObject" => (false, "llRezObject"),
            "llRezAtRoot" => (true, "llRezAtRoot"),
            _ => return None,
        };
        let requests = requests.clone();
        let caller = SceneOwner::Part(host.prim);
        Some(LaneRegistration {
            kind: LaneKind::Async,
            failure: LaneAnswer::Void,
            body: Arc::new(move |args: &[LaneArg]| {
                ll_rez_body(args, name, at_root, &requests, caller)
            }),
        })
    })
}

/// `llRezObject(string inventory, Vector3 pos, Vector3 vel, Quaternion rot,
/// integer param)`'s body, and `llRezAtRoot`'s with `at_root` true (Q450f).
///
/// The five operands cross as the wire carries them — `svvri`, the order the
/// pin's two shims pop them in last-argument-first — and the frame runs
/// [`crate::script_rez::checked`]'s checks, queues the job and answers. The
/// wire's own bound is the parser's (`ferroan_scripting::lane::parse_request`
/// checks every length against the wire before it copies) and the item name's
/// is [`crate::script_rez::ITEM_NAME_BYTES`], which `checked` enforces and
/// reports; this body bounds nothing further.
///
/// The wait is this worker's and not the frame's, and that is the whole of the
/// split. The pin blocks the thread that raised the rez — `RunAsync`'s pool
/// worker under `Task.Run` (`SyscallShim.cs` 1086-1104) — inside
/// `World.RezObject` (6485), which fetches the item's asset through the
/// region; a scene-call handler running on the frame thread could not do that,
/// because the frame thread is what produces the answer. The async lane's drain
/// worker is Ferroan's counterpart, it is a plain thread and not a tokio one
/// (`ferroan_scripting::lane::spawn_worker`), and the async lane has no
/// deadline and no sweep, so the block ends when the frame answers.
///
/// A frame that has stopped answers at once with nothing rezzed, the pin's
/// `World == null` return (6464): the send fails, or the reply is dropped
/// before it is sent, and both read as that guard. The pin's `m_host == null`
/// half of the same test is the frame's, which answers
/// [`crate::script_rez::Refusal::RezFailed`] for a part it does not hold.
fn ll_rez_body(
    args: &[LaneArg],
    name: &str,
    at_root: bool,
    requests: &Sender<Request>,
    caller: SceneOwner,
) -> Result<LaneOutcome, LaneFault> {
    let (item, item_unpaired_unit) = text_arg(args, name, 0)?;
    let position = vector_arg(args, name, 1)?;
    let velocity = vector_arg(args, name, 2)?;
    let rotation = rotation_arg(args, name, 3)?;
    let parameter = int_arg(args, name, 4)?;
    let request = ScriptRezRequest {
        caller,
        item,
        item_unpaired_unit,
        position,
        velocity,
        rotation,
        parameter,
        at_root,
    };
    let (reply, answer) = pending();
    if requests
        .send(Request::ScriptRez {
            request: Box::new(request),
            reply,
        })
        .is_err()
    {
        return Ok(void_outcome());
    }
    let Ok(result) = answer.blocking_wait() else {
        return Ok(void_outcome());
    };
    Ok(outcome(result))
}

/// What the frame's answer becomes for the script (Q450f): nothing to push and
/// the pin's `ScriptSleep`. `sleep_ms` is [`crate::script_rez::SLEEP_MS`] or
/// zero — [`crate::script_rez::Refusal::sleep_ms`] and the success branch are
/// its only two producers — so the narrowing to the wire's `u32` saturates on
/// no value this row can produce, and the saturating form is taken anyway
/// because the field is the frame's to fill and not this body's.
fn outcome(result: ScriptRezAnswer) -> LaneOutcome {
    LaneOutcome {
        value: LaneAnswer::Void,
        delay_ms: u32::try_from(result.sleep_ms).unwrap_or(u32::MAX),
        event: None,
        email: None,
    }
}

/// The text argument at `index`, read the way the pin's `ConvToString` reads
/// it (`SyscallShim.cs` 53-58, whose first arm is `if (o is string s) return
/// s;`): the engine's own bytes as the .NET string the pin holds, which for a
/// name the script *built* means the units it was built from rejoined and not
/// replaced. An LSL string is bytes, a code point outside the BMP reaches the
/// engine as two UTF-16 units, and each unit is handed on in its three-byte
/// surrogate form (`executor.cpp` 811-813), so `box` and U+1F600 arrive as
/// nine bytes where the pin's string holds seven. `Op_Concat`
/// (`Source/InWorldz.Phlox/VM/Interpreter.Actions.cs` 1756) rejoins what `+=`
/// accumulated and `FindInventoryItem` (19519-19527, the comparison at 19524)
/// compares the rejoined name against `TaskInventoryItem.Name` ordinally, so a
/// bare lossy read misses an item the prim holds: `ED` is a three-byte lead
/// only with a second byte in `80..=9F`, so each of those six bytes is its own
/// invalid part and answers a replacement character of its own — six for the
/// pair. [`strict_text_and_unpaired`](crate::dialog::strict_text_and_unpaired)
/// is the pin's rule — the pair rejoined into the pin's own four bytes, a lone
/// unit answered with U+FFFD as .NET's decoder answers it, every other byte
/// through — and the flag it answers beside the text is the one figure the bytes
/// cannot carry.
///
/// **The rule on its own was not enough, and the clause this paragraph carried
/// until Q450f's second review said so was false.** It claimed that what is left
/// lossy matches no stored name either, so the read could still only refuse where
/// the pin's would have found nothing rather than finding the wrong item. A name
/// the script cut in half renders to the six bytes a genuine U+FFFD name already
/// is — .NET's own encoder answers a lone half with U+FFFD too, so the pin's
/// *shout* carries the same six bytes either way, and only `added` and the three
/// permission lines tell the two runs apart — and the rejoined text matches the
/// stored row, so the read finds an item the pin's 19524 would not have and takes
/// the success branch at 6496. The flag closes it: a stored name on this side is
/// a Rust `String`, which holds no unpaired unit, so a name whose replacements
/// came from one matches nothing, `find_inventory_item` answers `None`, and
/// `RezChecked`'s own miss at 6472-6477 supplies the error and the delay. The
/// set's tenth section `lone` and its eleventh `genuine` are the two witnesses,
/// the review's own repro being the first of them.
///
/// It never grows (three bytes to three for a lone unit, six to four for a
/// joined pair), so `ITEM_NAME_BYTES` still bounds what arrives at
/// `script_rez.rs` 598 and no limit row moves. A missing or wrongly typed
/// argument faults the session: the declared signature fixes it, so one that
/// is not there is the wiring's bug and not the script's.
fn text_arg(args: &[LaneArg], name: &str, index: usize) -> Result<(String, bool), LaneFault> {
    match args.get(index) {
        Some(LaneArg::String(text)) => Ok(crate::dialog::strict_text_and_unpaired(text)),
        _ => Err(LaneFault {
            message: format!("{name} arrived without its text"),
        }),
    }
}

/// The vector argument at `index`, the three components the engine's own reader
/// hands over in its own order. A missing or wrongly typed argument faults the
/// session, for the reason [`text_arg`] gives.
fn vector_arg(args: &[LaneArg], name: &str, index: usize) -> Result<[f32; 3], LaneFault> {
    match args.get(index) {
        Some(LaneArg::Vector(components)) => Ok(*components),
        _ => Err(LaneFault {
            message: format!("{name} arrived without its vector"),
        }),
    }
}

/// The rotation argument at `index`, four components x y z w, the order the
/// engine's own quaternion reader writes and the wire carries. A NaN component
/// crosses as its bit pattern, which is what
/// [`crate::script_rez::Refusal::InvalidRotation`] needs of it: a port that
/// turned the NaN into a number would answer the success branch and rez the
/// object the pin refuses at 6463. The recording's `nan` section and
/// `the_nan_rotation_rez_says_what_the_recording_says_places_nothing_and_pauses_nothing`
/// in `crate::frame::tests::rez_lane_replay` are that branch's witness end to
/// end; the two gates behind it are witnessed separately, at
/// [`crate::script_rez::Refusal::InvalidRotation`]'s own unit test and at
/// `a_nan_rotation_component_crosses_as_its_bits` in `ferroan_scripting::lane`.
fn rotation_arg(args: &[LaneArg], name: &str, index: usize) -> Result<[f32; 4], LaneFault> {
    match args.get(index) {
        Some(LaneArg::Rotation(components)) => Ok(*components),
        _ => Err(LaneFault {
            message: format!("{name} arrived without its rotation"),
        }),
    }
}

/// The integer argument at `index`. The pin's `ConvToInt` (`SyscallShim.cs`
/// 59-65) answers an `int` for an LSL integer and the engine boxes one as 32
/// bits, while the wire carries the VM's 64-bit reading, so the narrowing is
/// the one a C# `(int)` cast takes — the low 32 bits, wrapping — and the two
/// agree on every value the pin's own box can hold. The same narrowing
/// [`super::scene_damage_health::int_arg`] takes, written here rather than
/// shared because that module's readers are its own and Q451's are beside
/// theirs; a third copy is the row's to add, not a refactor's to make.
fn int_arg(args: &[LaneArg], name: &str, index: usize) -> Result<i32, LaneFault> {
    match args.get(index) {
        Some(LaneArg::Int(value)) => Ok(*value as i32),
        _ => Err(LaneFault {
            message: format!("{name} arrived without its integer"),
        }),
    }
}
