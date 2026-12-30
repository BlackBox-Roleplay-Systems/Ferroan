// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The scene-call path of a script (Q432c): the values that cross the
//! boundary, the bounded list codec both ends share, the charging the two
//! bounds report through, the thread-local host context a drive installs and
//! the bridge trait the region frame answers through.
//!
//! A scene binding is a script function whose answer is scene state or whose
//! change is scene state: the shim's trampoline marshals the arguments into
//! the `FerroanSceneArgs` block (executor.cpp), `ferroan_scene_call` decodes
//! it and hands the call to the [`SceneBridge`] the region frame installed on
//! this thread (executor.rs), and the frame reads or writes the part that
//! owns the script and answers on the script thread's own wait (D39: the
//! frame owns scene state, and the writes it applies run in frame order
//! because the frame applies them). This module holds everything on both
//! sides of that hop except the foreign-pointer work itself, which stays in
//! the executor module: the flat element views ([`RawElement`] in,
//! [`EncodedElement`] out), the codec that walks them, and the charging.
//!
//! The pin's own bodies are cited where the values get their meaning:
//! `llGetScale` is `m_host?.Scale ?? Vector3.One` and `llSetScale` the
//! clamp-and-resize of `LSLSystemAPI.cs` 2033 and 2039-2049 at the pin in
//! `REFERENCES.md`, and the frame's handlers cite them there.

use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::Arc;

use ferroan_diag::{Kind, SCRIPT_SCENE_LIST_BYTES, SCRIPT_SCENE_LIST_DEPTH, refuse};
use uuid::Uuid;

use crate::runtime::SharedRuntime;

/// The bytes one scene-call list carries (docs/LIMITS.md,
/// `script.scene-list-bytes`): every element is charged its
/// [`SCENE_ELEMENT_BYTES`] block and every text element its bytes, and the
/// charges accumulate across the list's nesting. The charge is the same
/// shape the JSON list marshalling runs (`script.json-bytes`), and the same
/// reasoning holds below it: the engine's script memory budget usually
/// refuses a script-built list first, but the boundary does not rely on that.
pub(crate) const SCENE_LIST_BYTES: u64 = 1_048_576;

/// The nesting depth one scene-call list may carry (docs/LIMITS.md,
/// `script.scene-list-depth`): the argument list itself is depth 0, and a
/// list nested in it is depth 1, and so on. The pin caps no list; the depth
/// bounds the recursion the walk and the push run on both sides.
pub(crate) const SCENE_LIST_DEPTH: u64 = 16;

/// The bytes one scene-call key argument may carry (docs/LIMITS.md,
/// `script.scene-key-bytes`). The pin's keys are UUID text (36 bytes, or the
/// engine's compressed form rendered shorter); 64 is the same cap the host
/// keys ride under (`script.perms-key`), and a key element inside a list is
/// bounded by [`SCENE_LIST_BYTES`] instead, as every text in that list is.
pub(crate) const SCENE_KEY_BYTES: u64 = 64;

/// The block one element charges: the element's own wire width — one
/// `FerroanSceneElement` is 64 bytes on the wire (28 bytes of fields, 4 of
/// padding to the pointer, the four 8-byte fields after it), and the flat
/// block the boundary copies is that width per element. Sixty-four keeps the
/// count past [`SCENE_LIST_BYTES`] at 16,384 elements, far above any list the
/// engine's own memory budget lets a script build, so a numeric list cannot
/// ride the byte charge past it.
pub(crate) const SCENE_ELEMENT_BYTES: u64 = 64;

/// The charge both ends run before they copy: the shim's list walk reports
/// through the entry that calls this before it resizes, and the answer
/// encoder runs it while it builds the block. `false` means a refusal was
/// reported on the limit that tripped.
pub(crate) fn charge_ok(entries: u64, text: u64, depth: u64) -> bool {
    if depth > SCENE_LIST_DEPTH {
        refuse(
            SCRIPT_SCENE_LIST_DEPTH,
            Kind::Hard,
            SCENE_LIST_DEPTH,
            depth,
            "script.scene",
        );
        return false;
    }
    let charged = entries
        .saturating_mul(SCENE_ELEMENT_BYTES)
        .saturating_add(text);
    if charged > SCENE_LIST_BYTES {
        refuse(
            SCRIPT_SCENE_LIST_BYTES,
            Kind::Hard,
            SCENE_LIST_BYTES,
            charged,
            "script.scene",
        );
        return false;
    }
    true
}

/// The answer-side charge over one batch of answers a frame-side walk
/// appended, run with the encoder's own accounting (Q501's review round):
/// one element per item, every text and key element its bytes, a nested
/// list's children at the depth the encoder would recurse them, and a
/// refusal reported on the limit that tripped — the same [`charge_ok`]
/// [`encode_items`] runs per item as it encodes. A frame's answer walk
/// charges what it appends through this before it appends more, so an
/// answer past the budget is refused before the frame builds it, on the
/// id and the numbers the encoder's charge would have used; the prim-params
/// getter walk is the first to run it. `false` means a refusal was reported
/// and the walk must stop.
pub fn charge_answer_items(
    items: &[ListValue],
    entries: &mut u64,
    text: &mut u64,
    depth: u64,
) -> bool {
    for item in items {
        *entries = entries.saturating_add(1);
        if !charge_ok(*entries, *text, depth) {
            return false;
        }
        match item {
            ListValue::List(children) => {
                if !charge_answer_items(children, entries, text, depth + 1) {
                    return false;
                }
            }
            ListValue::Text(bytes) | ListValue::Key(bytes) => {
                *text = (*text).saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
                if !charge_ok(*entries, *text, depth) {
                    return false;
                }
            }
            ListValue::Null
            | ListValue::Int(_)
            | ListValue::Float(_)
            | ListValue::Vector(_)
            | ListValue::Rotation(_) => {}
        }
    }
    true
}

/// The part a script belongs to, as the scene call names it. A region-start
/// session knows its part by UUID (`StartRouting.object`); a rezzed script
/// knows it by the part's local id (`RezRouting.object`, the `LocalId` the
/// pin's `TriggerRezScript` posts). Both resolve on the frame, which owns
/// the scene state (D39).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneOwner {
    /// A region-start session's part, by UUID.
    Part(Uuid),
    /// A rezzed script's part, by local id.
    Local(u64),
}

/// One script session's identity, the key its run-time mark is kept
/// under (Q510). The pin keeps every script's run time in its own
/// `RuntimeState` (`m_thisScript?.ScriptState`, `LSLSystemAPI.cs` 1932),
/// so two scripts in one part have two run times and the mark cannot key
/// on the part alone. The owner names the part a call belongs to; this
/// names the script that made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SessionId {
    /// A region-start session, by its item id — the key the script
    /// thread's held-session map holds and the frame's region start
    /// carries.
    Item(Uuid),
    /// A rezzed default script, by the local id its rez named — the id
    /// `Command::RezScript` carries and `derez` retires.
    Rez(u64),
}

/// One element of a script's LSL list, as the flat array carries it: the
/// engine's own type numbers (`LSLIType`, llsl.h) say the kind, and a nested
/// list's children are the slots that follow its element, `child_span` of
/// them in preorder. The executor module reads the C array into this view;
/// [`decode_list`] walks it.
pub(crate) enum RawElement<'a> {
    /// A null element (LSL lists hold none; the kind exists for the
    /// round trip's honesty).
    Null,
    Int(i32),
    Float(f32),
    Text(&'a [u8]),
    Key(&'a [u8]),
    Vector([f32; 3]),
    Rotation([f32; 4]),
    List {
        /// The list's own top-level child count.
        child_count: usize,
        /// The slots the children's subtrees occupy after this element.
        child_span: usize,
    },
}

/// One element of a scene-call answer's list, as the flat block carries it:
/// the same preorder shape [`RawElement`] reads, with the text as an offset
/// into the block's strings. The executor module materializes the C block
/// from it, and the C block's own counts are `size_t`, the widths these
/// already are.
#[derive(Debug)]
pub(crate) enum EncodedElement {
    Null,
    Int(i32),
    Float(f32),
    Text {
        /// The text's offset into the block's strings.
        offset: usize,
        len: usize,
    },
    Key {
        offset: usize,
        len: usize,
    },
    Vector([f32; 3]),
    Rotation([f32; 4]),
    List {
        child_count: usize,
        child_span: usize,
    },
}

/// A scene-call answer's list: the flat preorder elements, the strings they
/// point into and the top-level child count. Built by [`encode_list`] under
/// the charging, and bounded by it.
#[derive(Debug, Default)]
pub(crate) struct EncodedList {
    pub elements: Vec<EncodedElement>,
    pub strings: Vec<u8>,
    pub top_count: usize,
}

/// One value of a script's LSL list, as the codec carries it.
#[derive(Clone, Debug, PartialEq)]
pub enum ListValue {
    Null,
    Int(i32),
    Float(f32),
    Text(Vec<u8>),
    Key(Vec<u8>),
    Vector([f32; 3]),
    Rotation([f32; 4]),
    List(Vec<ListValue>),
}

/// What one scene call answered.
#[derive(Clone, Debug, PartialEq)]
pub enum SceneValue {
    /// A call the pin's body answers with nothing (`llSetScale`).
    Void,
    Int(i32),
    Float(f32),
    Vector([f32; 3]),
    Rotation([f32; 4]),
    Text(Vec<u8>),
    Key(Vec<u8>),
    List(Vec<ListValue>),
}

/// The answer kind a scene marker's `result` names, and the only kind the
/// generated arm admits from the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneExpect {
    Void,
    Int,
    Float,
    Vector,
    Rotation,
    Text,
    Key,
    List,
}

impl SceneValue {
    /// The kind this value is. The generated arm compares it against the
    /// marker's: a frame that answers another kind than its binding names is
    /// an internal mismatch, refused as an internal error rather than pushed
    /// as the wrong LSL type.
    pub fn expect(&self) -> SceneExpect {
        match self {
            Self::Void => SceneExpect::Void,
            Self::Int(_) => SceneExpect::Int,
            Self::Float(_) => SceneExpect::Float,
            Self::Vector(_) => SceneExpect::Vector,
            Self::Rotation(_) => SceneExpect::Rotation,
            Self::Text(_) => SceneExpect::Text,
            Self::Key(_) => SceneExpect::Key,
            Self::List(_) => SceneExpect::List,
        }
    }
}

/// The decoded arguments of one scene call, in the marker's `args` order
/// within each kind: the text arguments (a `s` and a `k` share the slots),
/// the integers, floats, vectors, rotations and lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneArgs {
    pub texts: Vec<Vec<u8>>,
    pub ints: Vec<i32>,
    pub floats: Vec<f32>,
    pub vectors: Vec<[f32; 3]>,
    pub rotations: Vec<[f32; 4]>,
    pub lists: Vec<Vec<ListValue>>,
}

/// One scene call: the id, the part that owns the calling script, the
/// script itself, the item that made it and its arguments. The bridge
/// carries it to the frame, which resolves the owner and the item against
/// the scene state it owns, and the session against the run-time marks
/// it shares with the script thread (Q510).
#[derive(Clone, Debug, PartialEq)]
pub struct SceneCall {
    /// The scene function id, a `crate::scene_ids::SCENE_*` constant.
    pub func: i32,
    /// The part the calling script belongs to.
    pub owner: SceneOwner,
    /// The calling script's session, the key its run-time mark is kept
    /// under (Q510).
    pub session: SessionId,
    /// The item the calling script is stored in — the pin's `m_itemID`, the
    /// key the script's own permissions hang off (`TaskInventoryItem`,
    /// `LSLSystemAPI.cs` 527-554 at Pin10) and the remote-data bodies key
    /// their channels and events by (Q443:
    /// `OpenXMLRPCChannel(m_localID, m_itemID, ...)` and
    /// `PostScriptEvent(m_itemID, ...)`, `LSLSystemAPI.cs` 15494 and 15498).
    /// `None` when the thread does not know it: a rezzed script's drive runs
    /// without one, because `Command::Rez` knows the script by its local id
    /// (`u64`), not by an item UUID. The region-start and held-session
    /// drives carry their own item. A handler reads `None` as the pin's null
    /// item — the animation handlers' silent branch — and the remote-data
    /// handlers refuse it as the internal mismatch it is: every script the
    /// pin runs has an item id (Q443).
    pub item: Option<Uuid>,
    /// The decoded arguments.
    pub args: SceneArgs,
}

/// What the bridge answered: a value, a value with the pause or the shout
/// the pin's body runs inside the call, a refusal whose text stops the
/// script the way the pin's kill stops it, a refusal with the shout the
/// pin spoke inside the call before it threw, and — where one call speaks
/// more than once — either of the last two carrying every shout it spoke,
/// in order.
#[derive(Clone, Debug, PartialEq)]
pub enum SceneAnswer {
    /// The frame's answer.
    Value(SceneValue),
    /// The frame's answer with the call's own pause and error shout: `value`
    /// the call returns, `sleep_ms` the milliseconds the pin's `ScriptSleep`
    /// leaves on the script — which replaces the wake, so the engine sets the
    /// sleep the way `format_invoke`'s answer sets it, and zero leaves the
    /// script alone — and `shout` the DEBUG_CHANNEL text the pin's
    /// `ShoutError` runs inside the call, already cut to the chat's 1024
    /// bytes with the `"Script error: "` prefix (the pin cuts the whole line,
    /// `LSLSystemAPI.cs` 657-662 at Pin10). The shim speaks the shout first,
    /// protected, sets the sleep, then pushes `value` — the order the pin's
    /// bodies run in — and adds nothing to that sleep, so `sleep_ms` is the
    /// whole pause and the pin's two forms are told apart: the bare `ShoutError`
    /// above answers zero, `ScriptShoutError` (269-273) `ChatSleep`'s fifteen
    /// under the region's switch. Q375's notecard reads carry the pause;
    /// Q432d's inventory reads (Q557's, Q558's `iwGetLinkInventory*`) the
    /// shout alone, naming the item the selection has no and splitting the
    /// same way: `llGetInventoryDesc` bare (5478) and zero,
    /// `iwGetLinkInventoryCreator` the wrapper's (6039-6041) and fifteen.
    /// A value without either rides [`SceneAnswer::Value`], as does every
    /// answer here, admitting the kind its marker names. The sleep suspends
    /// the handler where the pin's does — the engine's interrupt yields it
    /// at the next checkpoint once the sleep is set, and the scheduler
    /// resumes it when the wake is served, as `Sleeps.cs`'s notecard reads it.
    ValueDelayed {
        /// The frame's answer.
        value: SceneValue,
        /// The milliseconds the call leaves asleep; 0 leaves the script alone.
        sleep_ms: u32,
        /// The shout the call runs, cut and prefixed as the pin cuts and
        /// prefixes it; `None` runs no shout.
        shout: Option<String>,
    },
    /// The frame's answer with every shout the pin's bodies ran inside the
    /// call, in the order it spoke them: `value` the call returns, `sleep_ms`
    /// the milliseconds the pin's `ScriptSleep` leaves on the script — 0
    /// leaves it alone — and `shouts` the DEBUG_CHANNEL texts the pin's
    /// `ShoutError` ran, each cut to the chat's 1024 bytes and prefixed the
    /// way [`Self::ValueDelayed`]'s one is. The shim speaks them all, in this
    /// order, before it pushes `value`, because one call can speak more than
    /// once: the pin's `SetPrimParams` lets `ShoutError` speak each miss and
    /// the walk run on (`LSLSystemAPI.cs` 7801-7854 at Pin10), so a list
    /// whose two collision-sound names miss speaks twice inside the call and
    /// neither may wait for the command loop a posted repeat rides — a say the
    /// script runs after the call must not precede either (Q504's review
    /// FIX). An answer with no shout rides [`Self::Value`]; one that speaks
    /// once may ride either, and [`Self::ValueDelayed`] is the shape the rows
    /// that speak once keep.
    ValueSpoken {
        /// The frame's answer.
        value: SceneValue,
        /// The milliseconds the call leaves asleep; 0 leaves the script alone.
        sleep_ms: u32,
        /// Every shout the call runs, in the order the pin spoke them; empty
        /// when the call runs none.
        shouts: Vec<String>,
    },
    /// The frame refused the call.
    Failed(Cow<'static, str>),
    /// The frame refused the call after the pin had already spoken inside it:
    /// `shout` the DEBUG_CHANNEL text the pin's `ShoutError` ran before the
    /// exception left the syscall, cut and prefixed the way [`Self::ValueDelayed`]'s
    /// is, and `message` the refusal's text. The shim speaks the shout and then
    /// raises the kill, the order the pin's bodies run in — the projector's
    /// missing texture speaks at `LSLSystemAPI.cs` 7701 through 662 and
    /// `case PRIM_TYPE`'s conversion throws at 8398 — so a diagnostic the call
    /// already issued is not lost to the termination that follows it. A refusal
    /// with nothing spoken before it rides [`Self::Failed`].
    FailedShouted {
        /// The shout the call ran before the refusal, cut and prefixed as the
        /// pin cuts and prefixes it.
        shout: String,
        /// The refusal's text, which stops the script the way [`Self::Failed`]'s
        /// does.
        message: Cow<'static, str>,
    },
    /// The frame refused the call after the pin had already spoken inside it,
    /// and spoke more than once: `shouts` every DEBUG_CHANNEL text the pin ran
    /// before the exception left the syscall, in the order it ran them and cut
    /// and prefixed the way [`Self::FailedShouted`]'s is, and `message` the
    /// refusal's text. The shim speaks them all and then raises the kill, so a
    /// list whose rules missed twice and whose `case PRIM_TYPE` then threw
    /// (`LSLSystemAPI.cs` 8398 at Pin10) carries both diagnostics ahead of the
    /// termination that follows them (Q504's review FIX). A refusal that spoke
    /// once rides [`Self::FailedShouted`] and one that spoke nothing rides
    /// [`Self::Failed`].
    FailedSpoken {
        /// Every shout the call ran before the refusal, in the order the pin
        /// spoke them; empty when it ran none.
        shouts: Vec<String>,
        /// The refusal's text, which stops the script the way [`Self::Failed`]'s
        /// does.
        message: Cow<'static, str>,
    },
}

/// The scene-call answerer. The region frame installs one on the script
/// thread at startup ([`crate::ScriptThread::set_scene_bridge`]); the shim's
/// entries hand every call the thread's context carries to it, and the
/// script thread blocks for the answer. One call is in flight per thread:
/// the script thread is one, and the frame's own bridge refuses a second
/// concurrent caller rather than queue it (the `object_say` one-say rule's
/// shape).
pub trait SceneBridge: Send + Sync {
    /// Answers one scene call. Runs on the script thread, inside the drive
    /// the call was made in; the implementation may block as long as the
    /// thread it answers from does.
    fn call(&self, call: SceneCall) -> SceneAnswer;

    /// Releases one script item's listen registrations at an end the pin
    /// releases on, and answers when they have gone.
    ///
    /// The pin's four ends all reach the engine's listen manager from
    /// `LSLSystemAPI`: `OnScriptReset` (691–697), `OnFreshStart` (703) and
    /// `OnStateChange` (704) through `ReleaseScriptResources` (807–811), which
    /// calls `PhloxListenManager.Remove(UUID)` (415–423), and `OnScriptUnloaded`
    /// (705–712) through the same arm with `Forget` (429–439), which also frees
    /// the item's listen-rate record. `forget` is that second end. A stop is not
    /// one of them (`OnScriptStopped` 720–725 releases nothing), and neither is
    /// a kill or a fault.
    ///
    /// It is a method of its own and not a scene call because no LSL function
    /// reaches it: the drive makes it at the point the session's own listen
    /// count goes back, before the drive's next slice arms the fresh state's
    /// registrations, and a release that landed after the drive would drop
    /// those with the old ones.
    ///
    /// The region frame answers this on the thread that owns the registrations
    /// (D39) and the script thread waits for it, as it waits for [`Self::call`],
    /// so a test that drives an end and then reads the store reads the released
    /// one. The default is the no-op: a bridge with no listen store has nothing
    /// there to release, which is the honest answer for one. `None` is the pin's
    /// null item and releases nothing, as `Remove(UUID)`'s empty-map guard is.
    fn release_listens(&self, _item: Option<Uuid>, _forget: bool) {}

    /// Ends one script item's permissions at a script reset (Q809's review
    /// FIX), and answers when they have gone.
    ///
    /// The pin's `OnScriptReset` (`LSLSystemAPI.cs` 691-697 at Pin10
    /// `7dbaf74dd6`) runs `ReleaseScriptResources(ScriptEnd.Reset)`, then
    /// `ClearGrantClaim`, then `EndPermissions(ALL_PERMISSIONS, releaseControls:
    /// true, forgetControls: true)`. The release's first half is the listen
    /// removal [`Self::release_listens`] carries; `CancelPermissionRequests`
    /// (3186-3194), reached from `ReleaseScriptResources` at 837 under
    /// `end != ScriptEnd.StateChange`, ends the item's open question, and
    /// `EndPermissions` (3472-3502) releases the controls taken under the grant
    /// and zeroes the grant's two words. This is those two, in that order, and
    /// it posts no event: neither half of the pin's raises one.
    ///
    /// It is a method of its own and not a scene call for the reason
    /// [`Self::release_listens`] states — no LSL function reaches it — and it
    /// takes the same shape for the same reason: the frame answers it on the
    /// thread that owns the grant and the controls (D39) while the script thread
    /// waits, so the reset's own ordering is a fact and not an argument about
    /// the channel. A state change does not reach it (`OnStateChange` 704 runs
    /// `ReleaseScriptResources(ScriptEnd.StateChange)`, whose guard at 829
    /// excludes the cancel), and neither does a fresh start (`OnFreshStart` 703
    /// removes the listens only).
    ///
    /// The default is the no-op: a bridge with no frame behind it holds no
    /// question, no grant and no registration to end, which is the honest answer
    /// for one. `None` is the pin's null item, which `CancelPermissionRequests`
    /// still reaches — it sits outside `ReleaseScriptResources`' `WhileHeld`
    /// (830-838) and so runs with no inventory — but Ferroan's registry is keyed
    /// by the item, so an end naming no script names no entry and the end itself
    /// has no item to end.
    fn end_permissions(&self, _owner: SceneOwner, _item: Option<Uuid>) {}

    /// Releases one script item's movement-control registrations at a stop, and
    /// answers when they have gone (Q799's review FIX 3).
    ///
    /// The pin's `ApplyEnableDisable` disable arm calls `api.OnScriptStopped`
    /// when the script was enabled (`PhloxExecutionScheduler.cs` 2071 at Pin10
    /// `7dbaf74dd6`), and that is `LSLSystemAPI.OnScriptStopped` (720-725):
    /// `PauseSensorForParcel()`, `m_PendingDataserver.Clear()` and
    /// `ReleaseControlsOnUnload()` (761-773). The last of the three is this —
    /// it finds the avatar holding the item's registration
    /// (`ControlsHolder(UUID.Zero, hadRecord: true)`, 3509-3527), unregisters
    /// it under `WhileHeld` and `OwnControlChange`, and **keeps the `Control`
    /// record** for [`Self::retake_controls`] to take up again. The grant is
    /// not touched here, which is what separates this from
    /// [`Self::end_permissions`]: a stop leaves `PermsGranter` and `PermsMask`
    /// alone, so the start's retake still passes the grant's own gate.
    ///
    /// Of the other two halves of `OnScriptStopped` Ferroan has none to run:
    /// `llSensorRepeat` is unimplemented and `src/sensors.rs` is test-only
    /// until Q242, and the engine records no owed dataserver query id for the
    /// pin's clear at 723 to empty (`docs/found/Q799.md`).
    ///
    /// It takes the shape [`Self::release_listens`] takes and for the same
    /// reasons — no LSL function reaches it, so it is a method of its own, and
    /// no owner rides it, because the pin's holder scan reads the record and the
    /// avatars and not the part: a session the frame cannot resolve to one still
    /// releases what it took. The frame answers it on the thread that owns the
    /// registrations (D39) while the script thread waits, so the stop's release is
    /// a fact by the time the stop returns. The default is the no-op: a bridge
    /// with no frame behind it holds no registration.
    fn release_controls(&self, _item: Option<Uuid>) {}

    /// Takes one script item's movement-control registrations again at the
    /// owner's start (Q799's review FIX 3).
    ///
    /// The pin's `StartAfterStop` ends with `script.OnScriptInjected(false)`
    /// (`PhloxExecutionScheduler.cs` 2135 at Pin10 `7dbaf74dd6`), whose
    /// `Control` arm (910-936) runs `TakeControlsInternal(c[0], c[1], c[2],
    /// UUID.Zero)` for a non-attachment or a non-crossing start. That reads the
    /// item's own grant — `item.PermsGranter`, `item.PermsMask &
    /// PERMISSION_TAKE_CONTROLS`, the granter's presence and not a child
    /// (1323-1340) — and re-registers the three words the record kept, so the
    /// avatar's movement is suppressed again exactly as the `llTakeControls`
    /// that wrote the record left it. A record no `llTakeControls` ever wrote, or
    /// a grant the item no longer holds, takes nothing: the pin's silent returns.
    ///
    /// The required-avatar argument is `UUID.Zero` here because `OnScriptInjected`
    /// passes it, so the granter is the item's own and no second agent is
    /// demanded; the crossing's `true` arm is a vehicle's and Ferroan holds no
    /// crossing path for one.
    ///
    /// The owner rides this one, where [`Self::release_controls`] takes none: the
    /// grant the pin's gates read is keyed by the part, and the frame resolves the
    /// local id from the owner. Otherwise the shape is
    /// [`Self::release_controls`]'s and the reasons are its, this being its pair —
    /// and the release keeps the record and so does this, which takes the words
    /// back without spending them, as the pin's walk over `MiscAttributes` removes
    /// nothing and a second start retakes the same three.
    fn retake_controls(&self, _owner: SceneOwner, _item: Option<Uuid>) {}

    /// Writes one script item's stored Running flag at an act that moves the
    /// script's running state (Q878, P4.G12.12a1), and answers when the write
    /// has landed.
    ///
    /// The pin's door is `PhloxEngine.SetItemRunningFlag`
    /// (`PhloxEngine.cs` 1000-1008 at Pin10 `7dbaf74dd6`), which the item's
    /// row takes: the flag is the word the viewer's checkbox and
    /// `llSetScriptState` persist, and the region database never stores it
    /// (`PhloxExecutionScheduler.cs` 485-489), so a script's three acts write
    /// it here or not at all. The three acts are `TerminateWithError`'s kill
    /// (3463, off), `ResetNow`'s crashed arm (866, on) and the restore of a
    /// stopped row (488, off, to push the checkbox back to where the saved
    /// engine choice says it is). `llSetScriptState` reaches the same door
    /// (`LSLSystemAPI.cs` 2959) and is P4.G12.12b (Q509a), which is why this
    /// is a method of its own and not a scene call: no LSL function reaches it
    /// on any of the three acts.
    ///
    /// `local` is the part's local id the session carries from its start, which
    /// the pin reads as `script.HostLocalId` and the door as
    /// `GetSceneObjectPart(localId)` (1002); `None` is a session with no part —
    /// a restore the restart carried no routing for — and writes nothing, as
    /// the pin's null part does. The frame answers on the thread that owns the
    /// row (D39) while the script thread waits, so the write is a fact by the
    /// time the act returns and a save taken behind it reads the flag the act
    /// wrote. The default is the no-op: a bridge with no frame behind it holds
    /// no row.
    fn set_item_running(&self, _local: Option<u32>, _item: Uuid, _running: bool) {}
}

/// Decodes one list argument's flat array into the value tree. `tops` is the
/// argument's own top-level child count; every nested list's extent is the
/// `child_span` its element carries, and a subtree that does not fit the
/// array, a depth past [`SCENE_LIST_DEPTH`] or a tree that does not end where
/// the slots run out is the malformed shape the shim's charged walk cannot
/// produce: the decoder refuses it rather than read past the array.
pub(crate) fn decode_list(
    elements: &[RawElement<'_>],
    tops: usize,
) -> Result<Vec<ListValue>, String> {
    let mut pos = 0usize;
    let values = decode_children(elements, &mut pos, tops, 0)?;
    if pos != elements.len() {
        return Err("scene list argument does not end where its slots run out".to_string());
    }
    Ok(values)
}

/// The walk [`decode_list`] runs: `count` children from `pos`, each
/// consuming its slot plus, for a list, its children's `child_span` slots.
fn decode_children(
    elements: &[RawElement<'_>],
    pos: &mut usize,
    count: usize,
    depth: usize,
) -> Result<Vec<ListValue>, String> {
    if depth as u64 > SCENE_LIST_DEPTH {
        return Err(format!(
            "scene list argument is nested past the depth of {SCENE_LIST_DEPTH}"
        ));
    }
    let mut out = Vec::new();
    for _ in 0..count {
        let Some(element) = elements.get(*pos) else {
            return Err("scene list argument is truncated".to_string());
        };
        *pos += 1;
        out.push(match element {
            RawElement::Null => ListValue::Null,
            RawElement::Int(value) => ListValue::Int(*value),
            RawElement::Float(value) => ListValue::Float(*value),
            RawElement::Text(text) => ListValue::Text(text.to_vec()),
            RawElement::Key(text) => ListValue::Key(text.to_vec()),
            RawElement::Vector(components) => ListValue::Vector(*components),
            RawElement::Rotation(components) => ListValue::Rotation(*components),
            RawElement::List {
                child_count,
                child_span,
            } => {
                let end = pos
                    .checked_add(*child_span)
                    .ok_or_else(|| "scene list argument is malformed".to_string())?;
                if end > elements.len() {
                    return Err("scene list argument is malformed".to_string());
                }
                let children = decode_children(elements, pos, *child_count, depth + 1)?;
                *pos = end;
                ListValue::List(children)
            }
        });
    }
    Ok(out)
}

/// Encodes one answer's list into the flat preorder the C block carries,
/// under the charging: every element its [`SCENE_ELEMENT_BYTES`] block,
/// every text its bytes, every nesting level its depth. A list past either
/// bound is refused on the id that tripped and answered with the refusal's
/// text.
pub(crate) fn encode_list(items: &[ListValue]) -> Result<EncodedList, String> {
    let mut out = EncodedList {
        top_count: items.len(),
        ..Default::default()
    };
    let mut entries = 0u64;
    let mut text = 0u64;
    encode_items(items, &mut out, &mut entries, &mut text, 0)?;
    Ok(out)
}

/// The walk [`encode_list`] runs: the items in preorder, each its slot, a
/// nested list's children the slots after it, and the span the whole call
/// consumed. The placeholders a nested list's element carries are written
/// once its children's span is known — the flat array is index-addressed, so
/// the growth the recursion causes cannot move an element under it.
fn encode_items(
    items: &[ListValue],
    out: &mut EncodedList,
    entries: &mut u64,
    text: &mut u64,
    depth: usize,
) -> Result<usize, String> {
    if depth as u64 > SCENE_LIST_DEPTH {
        refuse(
            SCRIPT_SCENE_LIST_DEPTH,
            Kind::Hard,
            SCENE_LIST_DEPTH,
            depth as u64,
            "script.scene",
        );
        return Err(format!(
            "scene list answer is nested past the depth of {SCENE_LIST_DEPTH}"
        ));
    }
    let mut span = 0usize;
    for item in items {
        *entries += 1;
        if !charge_ok(*entries, *text, depth as u64) {
            return Err("scene list answer is past its budget".to_string());
        }
        span += match item {
            ListValue::List(children) => {
                let at = out.elements.len();
                out.elements.push(EncodedElement::List {
                    child_count: 0,
                    child_span: 0,
                });
                let child_span = encode_items(children, out, entries, text, depth + 1)?;
                out.elements[at] = EncodedElement::List {
                    child_count: children.len(),
                    child_span,
                };
                1 + child_span
            }
            ListValue::Null => {
                out.elements.push(EncodedElement::Null);
                1
            }
            ListValue::Int(value) => {
                out.elements.push(EncodedElement::Int(*value));
                1
            }
            ListValue::Float(value) => {
                out.elements.push(EncodedElement::Float(*value));
                1
            }
            ListValue::Text(bytes) | ListValue::Key(bytes) => {
                *text += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
                if !charge_ok(*entries, *text, depth as u64) {
                    return Err("scene list answer is past its budget".to_string());
                }
                let offset = out.strings.len();
                out.strings.extend_from_slice(bytes);
                out.elements.push(match item {
                    ListValue::Text(_) => EncodedElement::Text {
                        offset,
                        len: bytes.len(),
                    },
                    _ => EncodedElement::Key {
                        offset,
                        len: bytes.len(),
                    },
                });
                1
            }
            ListValue::Vector(components) => {
                out.elements.push(EncodedElement::Vector(*components));
                1
            }
            ListValue::Rotation(components) => {
                out.elements.push(EncodedElement::Rotation(*components));
                1
            }
        };
    }
    Ok(span)
}

// ── The thread's host context ─────────────────────────────────────────────

/// The bridge, the owner, the session and the script item a drive runs under.
#[derive(Clone)]
struct SceneContext {
    bridge: Arc<dyn SceneBridge>,
    owner: SceneOwner,
    session: SessionId,
    item: Option<Uuid>,
}

thread_local! {
    static CONTEXT: RefCell<Option<SceneContext>> = const { RefCell::new(None) };
}

/// Installs the host context for one drive: the bridge the thread was given,
/// the part the driven session belongs to, the session's own identity (Q510)
/// and the item its script is stored in (Q443: the remote-data bodies key
/// their channels and events by it, the pin's `m_item.ItemID`). `None` when
/// either of the first two is absent — a
/// thread with no bridge installed, or a session with no owner (a restore
/// outside a region; Q802 wires a region restart's routing) — and no
/// context is installed: a
/// scene call there is refused by the entry with its own text, as a call from
/// a script the region did not start on a part is. The item rides the context
/// as the thread knows it: a region-start drive carries its item, a rezzed
/// drive carries none (its command has no item id), and a handler reads
/// `None` as the pin's null item — the internal shape [`SceneCall::item`]
/// documents, not a drive installed differently.
///
/// The guard restores whatever context the thread ran under before, so the
/// drives nest and a drive that ends leaves the thread as it found it.
pub(crate) fn drive_context(
    bridge: Option<&Arc<dyn SceneBridge>>,
    owner: Option<SceneOwner>,
    session: SessionId,
    item: Option<Uuid>,
) -> Option<SceneDriveGuard> {
    let (bridge, owner) = (bridge?, owner?);
    let context = SceneContext {
        bridge: Arc::clone(bridge),
        owner,
        session,
        item,
    };
    let previous = CONTEXT.with(|cell| cell.replace(Some(context)));
    Some(SceneDriveGuard { previous })
}

/// The drive's context for as long as it lives.
pub(crate) struct SceneDriveGuard {
    previous: Option<SceneContext>,
}

impl Drop for SceneDriveGuard {
    fn drop(&mut self) {
        CONTEXT.with(|cell| {
            *cell.borrow_mut() = self.previous.take();
        });
    }
}

/// Runs `f` under the thread's installed context, or answers `None` when
/// the thread runs no drive: the entries call this to reach the bridge
/// without holding the thread-local's borrow across the call itself.
pub(crate) fn with_scene_context<T>(
    f: impl FnOnce(SceneOwner, SessionId, Option<Uuid>, Arc<dyn SceneBridge>) -> T,
) -> Option<T> {
    let context = CONTEXT.with(|cell| cell.borrow().clone());
    let context = context?;
    Some(f(
        context.owner,
        context.session,
        context.item,
        context.bridge,
    ))
}

/// Whether the calling thread runs under a region drive's context — the
/// presence [`with_scene_context`] reports `None` without. Q475's
/// reconciliation reads it through the host-presence export in `executor.rs`:
/// the region start's reconciled slots — three since Q809 — answer from the
/// frame when the thread has the host and from the session's own record when it
/// does not
/// (docs/decisions/D-Q475-host-less-controls-answer-from-the-session-record.md).
pub(crate) fn scene_context_present() -> bool {
    CONTEXT.with(|cell| cell.borrow().is_some())
}

// ── The thread's accounting runtime (Q772) ────────────────────────────────

thread_local! {
    /// The script thread's accounting runtime, installed once at the
    /// thread's start by [`install_accounting`]. The four object-detail
    /// accounting codes read their per-session figures through it, and the
    /// scene-call entry publishes each call's live VM memory sample
    /// through it ([`note_call_memory`]). A thread-local and not a field
    /// of [`SceneContext`]: the context is installed and restored per
    /// drive and its helpers carry the runtime as a borrow, while the
    /// runtime is the thread's for its whole life and the entry that
    /// publishes through it is a free function the shim calls.
    static ACCOUNTING: RefCell<Option<Arc<SharedRuntime>>> = const { RefCell::new(None) };
}

/// Installs the thread's accounting runtime (Q772). The script thread
/// calls it once at its start; a thread that installs another replaces
/// the first, as a test worker restarted on its own runtime does.
pub(crate) fn install_accounting(runtime: &Arc<SharedRuntime>) {
    ACCOUNTING.with(|cell| {
        *cell.borrow_mut() = Some(Arc::clone(runtime));
    });
}

/// Publishes one scene call's live VM memory sample for the session
/// (Q772): the shim sampled `Script::getUsedMemory` at the call and the
/// entry hands it here, the way the pin's `ScriptTotal` reads
/// `ScriptState.MemInfo.MemoryUsed` at the call it answers
/// (`PhloxEngine.cs` 2278-2290). A thread that installed no runtime — a
/// test driving a script directly — publishes nothing: the four codes
/// read only a live region's sessions, and an id the thread published no
/// mark under is nothing to update.
pub(crate) fn note_call_memory(session: SessionId, used_memory: i32) {
    let runtime = ACCOUNTING.with(|cell| cell.borrow().clone());
    if let Some(runtime) = runtime {
        runtime.note_memory(session, used_memory);
    }
}

/// The drive's session and the thread's runtime (Q474): what the
/// hand-written `llAdjustDamage` entry reads to reach the running damage
/// event's handoff, the pin's body reading the same two off
/// `m_thisScript?.ScriptState` and its `RunningEvent`
/// (`LSLSystemAPI.cs` 20143-20155). `None` when the thread runs no drive or
/// installed no runtime — a call outside any handler, where the pin's
/// `RunningEvent` is null and `llAdjustDamage` shouts.
pub(crate) fn drive_session_runtime() -> Option<(SessionId, Arc<SharedRuntime>)> {
    let session = CONTEXT.with(|cell| cell.borrow().as_ref().map(|context| context.session))?;
    let runtime = ACCOUNTING.with(|cell| cell.borrow().clone())?;
    Some((session, runtime))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The codec's round trip: a nested tree comes back the way it went,
    /// through the flat preorder both sides share.
    #[test]
    fn a_list_round_trips_through_the_flat_preorder() {
        let tree = vec![
            ListValue::Int(-3),
            ListValue::Float(2.5),
            ListValue::Text(b"channel".to_vec()),
            ListValue::Key(b"00000000-0000-0000-0000-000000000001".to_vec()),
            ListValue::Vector([1.0, 2.0, 3.0]),
            ListValue::Rotation([0.0, 0.0, 0.0, 1.0]),
            ListValue::Null,
            ListValue::List(vec![
                ListValue::Int(7),
                ListValue::List(vec![ListValue::Text(b"deep".to_vec())]),
                ListValue::List(vec![]),
            ]),
            ListValue::List(vec![]),
        ];
        let encoded = encode_list(&tree).expect("the tree is inside the budget");
        let raw: Vec<RawElement<'_>> = encoded
            .elements
            .iter()
            .map(|element| match element {
                EncodedElement::Null => RawElement::Null,
                EncodedElement::Int(value) => RawElement::Int(*value),
                EncodedElement::Float(value) => RawElement::Float(*value),
                EncodedElement::Text { offset, len } => {
                    RawElement::Text(&encoded.strings[*offset..*offset + *len])
                }
                EncodedElement::Key { offset, len } => {
                    RawElement::Key(&encoded.strings[*offset..*offset + *len])
                }
                EncodedElement::Vector(components) => RawElement::Vector(*components),
                EncodedElement::Rotation(components) => RawElement::Rotation(*components),
                EncodedElement::List {
                    child_count,
                    child_span,
                } => RawElement::List {
                    child_count: *child_count,
                    child_span: *child_span,
                },
            })
            .collect();
        let decoded = decode_list(&raw, encoded.top_count).expect("the flat array is well formed");
        assert_eq!(decoded, tree);
    }

    /// The depth bound: a list nested past it is refused, on the id the
    /// readout names, and the encoder answers the refusal's text.
    #[test]
    fn a_list_nested_past_the_depth_is_refused() {
        let mut tree = vec![ListValue::Int(1)];
        for _ in 0..=SCENE_LIST_DEPTH {
            tree = vec![ListValue::List(tree)];
        }
        let error = encode_list(&tree).expect_err("the nesting is past the depth");
        assert!(error.contains("depth"), "{error}");
        // Inside the bound the same tree answers.
        let mut inside = vec![ListValue::Int(1)];
        for _ in 0..SCENE_LIST_DEPTH {
            inside = vec![ListValue::List(inside)];
        }
        assert!(encode_list(&inside).is_ok());
    }

    /// The byte bound: a text past the budget is refused on the list-bytes
    /// id, before the block grows past it.
    #[test]
    fn a_list_text_past_the_budget_is_refused() {
        let tree = vec![ListValue::Text(vec![b'x'; SCENE_LIST_BYTES as usize])];
        let error = encode_list(&tree).expect_err("the text is past the budget");
        assert!(error.contains("budget"), "{error}");
    }

    /// The decoder's bounds: a subtree that does not fit the array, a tree
    /// that overshoots it and a truncated array are all refused rather than
    /// read past the end.
    #[test]
    fn a_malformed_flat_array_is_refused() {
        let truncated = vec![RawElement::List {
            child_count: 1,
            child_span: 4,
        }];
        assert!(decode_list(&truncated, 1).is_err());

        let overshoot = vec![RawElement::List {
            child_count: 1,
            child_span: 0,
        }];
        // One child was named but the array holds only the list element.
        assert!(decode_list(&overshoot, 1).is_err());

        let trailing = vec![RawElement::Int(1), RawElement::Int(2)];
        // Two children were named but only one slot is under them... the
        // walk reads both, and the tree ends where the slots do: this one
        // is well formed and answers both.
        assert_eq!(
            decode_list(&trailing, 2).expect("two children over two slots"),
            vec![ListValue::Int(1), ListValue::Int(2)]
        );

        let short = vec![RawElement::Int(1)];
        // One slot but two children named: truncated.
        assert!(decode_list(&short, 2).is_err());
    }

    /// The decoder's half of the depth bound: an argument tree nested past
    /// it is refused here, and the walks the frame's handlers run — the
    /// notecard list spelling's recursion included — only ever see the
    /// trees that passed this refusal and the shim's charged walk before
    /// it, so their recursion depth is bounded by the bound and not by the
    /// script. The mutation that dropped the decoder's depth check
    /// reddens it.
    #[test]
    fn a_list_argument_nested_past_the_depth_is_refused() {
        // The refused shape: the argument list's one element is a chain of
        // seventeen nested lists over an integer — the wrappers in preorder,
        // each naming its child span, the innermost last.
        let past: Vec<RawElement<'static>> = (0..=SCENE_LIST_DEPTH)
            .map(|i| RawElement::List {
                child_count: 1,
                child_span: (SCENE_LIST_DEPTH + 1 - i) as usize,
            })
            .chain([RawElement::Int(1)])
            .collect();
        let error = decode_list(&past, 1).expect_err("the nesting is past the depth");
        assert!(error.contains("depth"), "{error}");
        // Inside the bound the same shape answers: sixteen wrappers.
        let inside: Vec<RawElement<'static>> = (0..SCENE_LIST_DEPTH)
            .map(|i| RawElement::List {
                child_count: 1,
                child_span: (SCENE_LIST_DEPTH - i) as usize,
            })
            .chain([RawElement::Int(1)])
            .collect();
        assert!(decode_list(&inside, 1).is_ok());
    }

    /// The charging's arithmetic: the block charge plus the text charge,
    /// and the depth checked ahead of the bytes.
    #[test]
    fn the_charge_adds_the_block_and_the_text() {
        // Inside: 64 per element plus the text, and 16,384 elements alone
        // exactly fill the budget.
        assert!(charge_ok(100, 1000, 0));
        assert!(charge_ok(16_384, 0, 0));
        // Past the bytes: one element more is past 1 MiB.
        assert!(!charge_ok(16_385, 0, 0));
        // The depth is checked ahead of the bytes and refuses on its own id.
        assert!(!charge_ok(0, 0, SCENE_LIST_DEPTH + 1));
        assert!(charge_ok(0, 0, SCENE_LIST_DEPTH));
    }
}
