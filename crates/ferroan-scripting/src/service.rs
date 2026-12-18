// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The service door: the region's services a lane body reaches (Q273a).
//!
//! Q273 gave the service-call lane its park, its workers, its deadline and its
//! answer path, and left one thing out: no production [`LaneRegistration`]
//! existed, so a script that made a yielding call parked and then faulted with
//! the lane's own message. This module is the other half — the per-session door
//! a registered body runs through, and the production body of the call this row
//! proves.
//!
//! # The rule a body lives by, and how the door keeps it
//!
//! [`LaneBody`](crate::LaneBody) is documented in `lane.rs` as capturing
//! nothing the region owns, because a worker the stop join abandons — still
//! inside its body at the 5,000 ms budget, reported on `script.lane-join` —
//! keeps running and keeps whatever its closure captured past region shutdown.
//! A body that reached the region through an `Arc` would break that rule, so
//! the region's implementation of [`ServiceDoor`] holds the region's state
//! **weakly** and upgrades it before it touches anything. An abandoned body
//! therefore holds a weak reference and an owned [`ServiceHost`], and once the
//! region is gone every call answers the pin's own missing-module return —
//! `World.RequestModuleInterface<IEmailModule>()` null
//! (`LSLSystemAPI.cs` 15456-15457 at Pin10 `7dbaf74dd6`) — which is what the
//! call does there anyway.
//!
//! # Threading
//!
//! A body runs on a `ferroan-service` or `ferroan-async` worker, never on the
//! script thread and never on the frame thread (D6). The door's calls therefore
//! take the region's own locks and block nothing the frame needs: the email
//! module sits behind its own mutex, as the region's URL module sits behind
//! [`UrlHost`](crate::UrlHost)'s, and the frame is never waited on. An event the
//! body produces is not posted from the worker: it rides the lane's answer
//! ([`LaneOutcome::email`]) and the script thread posts it prim-wide, which is
//! the pin's own ordering taken one driver later — `PostObjectEvent` enqueues
//! into a per-prim lane and a thread-pool work item delivers it
//! (`PhloxEngine.cs` 1968-2017, 2022-2058), while Ferroan's driver is the
//! script thread's lane step, as every other driver is
//! (`crates/ferroan-scene/src/frame.rs`, `pump_remote_data`).
//!
//! # Bounds
//!
//! The body's arguments are the script's own strings and keys, already bounded
//! by the engine's memory account before the shim packed them and by
//! `parse_request` on the wire. What leaves the door is bounded here: the four
//! texts of one posted `email` event together at [`EMAIL_POST_BYTES`], refused
//! before any session's queue is touched under `script.email-post-bytes`, and
//! the address, the subject and the body under the email module's own caps
//! (`email.address-chars`, `email.message-chars`, `email.queue`).
//!
//! The behaviour sources are OpenSim-Tranquillity at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
//! (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs`,
//! `Source/InWorldz.Phlox/Glue/SyscallShim.cs`,
//! `Source/OpenSim.Region.Framework/Interfaces/IEmailModule.cs`,
//! `Source/Phlox.ScriptEngine/PhloxEngine.cs`); no code is copied. The
//! recording that proves the match is `fixtures/script-oracle/service_email.txt`
//! and its replay is `crates/ferroan-region/tests/service_email.rs`.

use std::sync::Arc;

use ferroan_diag::{Kind, drop_bound};
use uuid::Uuid;

use crate::lane::{
    LaneAnswer, LaneArg, LaneBody, LaneFault, LaneKind, LaneOutcome, LaneRegistration,
};
use crate::part_facts::{PartFacts, PartFactsAsk};

/// The bytes the four texts of one posted `email` event may carry together
/// (docs/LIMITS.md, `script.email-post-bytes`).
///
/// Ferroan's own bound, not the pin's: `llGetNextEmail` passes `email.time`,
/// `email.sender`, `email.subject` and `email.message` straight into the event
/// with no length test (`LSLSystemAPI.cs` 15461-15470), and the offer to the
/// other engines null-coalesces the same four (15475-15477). The queue the
/// event reads came from `InsertEmail`, which the pin bounds only by
/// `m_MaxQueueSize` — a count, not a size (`EmailModule.cs` 292-314).
///
/// The number is the send path's own budget four times over.
/// `EmailModule.SendEmail` refuses `subject.Length + body.Length >
/// m_MaxEmailSize` (`EmailModule.cs` 418-422) — the two together, not each —
/// whose shipped default is 4,096 and whose configured ceiling is 1,000,000
/// (`EmailModule.cs` 191, which Ferroan ports as `MESSAGE_CHAR_DEFAULT` and
/// `MESSAGE_CHAR_MAX` in `crates/ferroan-region/src/email.rs`). This bound
/// counts UTF-8 bytes and the module counts UTF-16 code units, and a code unit
/// outside ASCII costs up to three of them, so a mail at the shipped default
/// carries at most about 12,288 bytes of subject and body; the
/// sender is an address under the module's own 320-character cap, at most 960
/// bytes, and the time is a timestamp text, which leaves the remaining 4,096
/// bytes of the four times for both. A deployment that raises `email_max_size`
/// past about 5,100 code units can therefore queue a mail this bound drops, and
/// `docs/LIMITS.md` carries the row and the divergence.
pub const EMAIL_POST_BYTES: usize = 16_384;

/// The diagnostic route the door's refusals report under.
const ROUTE: &str = "script email";

/// One queued mail, as the pin's `Email` carries it
/// (`Source/OpenSim.Region.Framework/Interfaces/IEmailModule.cs` 32-39: four
/// `string` fields and one `int`, all public fields). These are the five values
/// the pin's `email` object event carries, in the event's own order
/// (`LSLSystemAPI.cs` 15462-15469).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceMail {
    /// `Email.time`, the first event parameter.
    pub time: Vec<u8>,
    /// `Email.sender`, the second.
    pub sender: Vec<u8>,
    /// `Email.subject`, the third.
    pub subject: Vec<u8>,
    /// `Email.message`, the fourth.
    pub message: Vec<u8>,
    /// `Email.numLeft`, the fifth: the mail's integer.
    pub num_left: i32,
}

impl ServiceMail {
    /// The four texts' combined byte count, the quantity [`EMAIL_POST_BYTES`]
    /// bounds. `num_left` is an integer and is not counted.
    pub fn text_bytes(&self) -> usize {
        self.time.len() + self.sender.len() + self.subject.len() + self.message.len()
    }

    /// Whether the mail fits [`EMAIL_POST_BYTES`].
    pub fn fits(&self) -> bool {
        self.text_bytes() <= EMAIL_POST_BYTES
    }
}

/// The host facts one session's door carries: what the pin's bodies read off
/// `m_host` and `m_itemID`.
///
/// The three are the session's own routing, taken at the region start and not
/// region state, so a body holding them outlives the region harmlessly. A
/// session started with no gate facts (the pin's `m_host` null case, and a
/// restored session until P4.27c wires it) carries the nil host, and the door
/// answers the missing-module path for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceHost {
    /// `m_host.UUID`, the part the session's script belongs to. The pin reads
    /// it as the mail queue's key (`LSLSystemAPI.cs` 15458) and as the object
    /// id of a send (15440).
    pub prim: Uuid,
    /// `m_host.OwnerID`, the owner a send is charged to (`LSLSystemAPI.cs`
    /// 15440). Nil when the session was started with no gate facts.
    pub owner: Uuid,
    /// `m_itemID`, the script's own inventory item.
    pub item: Uuid,
}

impl ServiceHost {
    /// The nil host: a session with no routing, which the door answers as the
    /// pin answers a missing module.
    pub fn nil() -> Self {
        Self {
            prim: Uuid::nil(),
            owner: Uuid::nil(),
            item: Uuid::nil(),
        }
    }
}

/// The region's services behind one session's door (Q273a).
///
/// Every method answers the pin's own return for the case it cannot serve:
/// `None` is the missing module, the missing mail or the missing account. A
/// body never sees a panic from here. A bound is not the door's to answer: the
/// mail's own size is bounded at the post (`admit_email_post`), and the lane
/// carries a body's fault as the session's fault.
///
/// These are the reaches the email family's calls make. The send half of the
/// email module — `IEmailModule.SendEmail`, the call `llEmail` and
/// `llTargetedEmail` make (`LSLSystemAPI.cs` 15440, 21602) — was the one D240
/// kept off the trait, because it needs five facts the door does not have: the
/// prim's name, its position text, the region's name, whether the prim is
/// present in this instance, and the set of local prims (`EmailModule.SendRequest`,
/// ported at `crates/ferroan-region/src/email.rs` 187-206). D240 directed this
/// row to take them over the Q432c scene bridge, and the paragraph above that
/// sentence closed that route: a body's reach into scene *state* stays on the
/// bridge, which is installed per drive on the script thread and permits one
/// call in flight per thread, and a lane worker is neither.
///
/// `docs/decisions/D-Q370-service-lane-prim-facts-request.md` amends the clause
/// and names the route the maintainer chose: the five facts and the
/// three-argument form's four come from the frame over a part-facts request on
/// the Q460 pattern ([`PartFactsAsk`](crate::PartFactsAsk)), and the send itself
/// is a door reach, because the module is the region's service and not scene
/// state. A second door onto scene state is still not added: the facts cross
/// once, as owned data, and the door never reaches the frame.
pub trait ServiceDoor: Send + Sync {
    /// The host facts this door's session carries.
    fn host(&self) -> ServiceHost;

    /// `IEmailModule.GetNextEmail(m_host.UUID, sender, subject)`
    /// (`EmailModule.cs` 578-694, the call at `LSLSystemAPI.cs` 15458).
    /// `None` is the missing module, the missing mailbox or the empty queue,
    /// and all three the pin answers by returning without posting
    /// (15457-15459).
    fn email_next(&self, sender: &[u8], subject: &[u8]) -> Option<ServiceMail>;

    /// `World.UserAccountService.GetUserAccount(World.RegionInfo.ScopeID,
    /// recipient).Email` (`LSLSystemAPI.cs` 21598-21599), the address the
    /// three-argument `llTargetedEmail` sends to. `None` is the missing account
    /// or the account with no email, and the pin sends nothing for either
    /// (21599).
    ///
    /// Q273a's row registered `llGetNextEmail`, which reads no account, and
    /// Q370's two `llTargetedEmail` forms are the bodies that call it
    /// (`targeted_email_body` below). A region that holds no account service
    /// answers `None`, which is what the pin answers when
    /// `World.UserAccountService` is null (21598).
    fn account_email(&self, id: Uuid) -> Option<Vec<u8>>;

    /// `IEmailModule.SendEmail(objectID, ownerID, address, subject, body)`
    /// (`EmailModule.cs` 376-440), the send `llEmail` makes at
    /// `LSLSystemAPI.cs` 15440 and the three-argument `llTargetedEmail` at
    /// 21602. `None` is no send having happened: the missing module — the pin's
    /// `World.RequestModuleInterface<IEmailModule>()` null for `llEmail`
    /// (15456) and its `emailModule?.` for the targeted form (21602) — or the
    /// module's own refusal under one of its caps, which reports on that cap's
    /// limit id. Both callers answer it by returning into their own `finally`,
    /// which is the sleep and nothing else, and so does the pin's `SendEmail`
    /// returning after it logs a refusal.
    ///
    /// `Some` carries the module's own outcome name, the string the ported
    /// `send` answers (`crates/ferroan-region/src/email.rs` 320-357); no script
    /// observes it, and it is here so a test can tell the pin's five outcomes
    /// apart instead of counting that a send happened.
    ///
    /// The five facts [`PartFacts`](crate::PartFacts) carries are inputs and not
    /// reads: the pin resolves them inside `SendEmail` from `m_Scenes`
    /// (`findPrim`, `resolveNamePositionRegionName`, `IsLocal`,
    /// `EmailModule.cs` 316-360) and a door holds no scenes, so the body asks
    /// the frame for them and passes them on. A door that invented them would
    /// send a mail the pin would not.
    fn email_send(&self, request: &EmailSend) -> Option<&'static str>;
}

/// One `IEmailModule.SendEmail` the door makes (Q370).
///
/// The pin's five arguments and the five facts its `SendEmail` resolves from
/// `m_Scenes`, crossing as owned bytes: a body runs on a lane worker, and the
/// texts are the script's own strings, which the wire carries as bytes and the
/// module's own comparisons need as `String`s. A text that is not UTF-8 has no
/// .NET-string counterpart, so the region's door answers the lookup miss for
/// it — the same divergence `email_next`'s sender and subject carry
/// (`docs/found/Q273a.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmailSend {
    /// `objectID`, `m_host.UUID` (15440, 21602): the prim the mail is charged
    /// to and the key its mailbox is read under.
    pub object_id: Uuid,
    /// `ownerID`: `m_host.OwnerID` for `llEmail` (15440) and `parent.OwnerID`
    /// for the targeted form (21602), which is the group's owner and not the
    /// part's.
    pub owner_id: Uuid,
    /// `address`: the script's first argument, or the recipient's account email
    /// in the targeted form (21599, 21602).
    pub address: Vec<u8>,
    /// `subject`.
    pub subject: Vec<u8>,
    /// `body`.
    pub body: Vec<u8>,
    /// The five facts, taken from [`PartFacts`](crate::PartFacts) verbatim.
    pub facts: PartFacts,
}

/// The region's services behind one door per session.
///
/// The thread holds one of these for the region and boxes a [`ServiceDoor`] per
/// session at the start, the shape the URL module's host takes at a region
/// start (`crates/ferroan-region/src/url_host.rs`, P4.F3.9). The door is
/// per-session because the body is: a body's registration closes over its own
/// session's host facts, and the lane hands it nothing else (`lane.rs`
/// 342-358).
pub trait ServiceDoorSource: Send + Sync {
    /// The door for one session's host facts.
    fn door(&self, host: ServiceHost) -> Arc<dyn ServiceDoor>;
}

/// The door of a region with no services behind it.
///
/// The thread boxes one for a session when the region handed it no
/// [`ServiceDoorSource`], so the call still parks and resumes as the pin's
/// `RunAsync` does while answering the pin's own missing-module return:
/// `World.RequestModuleInterface<IEmailModule>()` null makes `llGetNextEmail`
/// return without posting (`LSLSystemAPI.cs` 15456-15457), and
/// `RequestModuleInterface` null makes `llEmail` return into its `finally`
/// (15438-15439). Without this the call would fault with the lane's own
/// "no service body is registered" message, which is Q273's shipped path for a
/// thread nothing registered and not what the pin does with no module.
struct NoServices {
    host: ServiceHost,
}

impl ServiceDoor for NoServices {
    fn host(&self) -> ServiceHost {
        self.host
    }

    fn email_next(&self, _sender: &[u8], _subject: &[u8]) -> Option<ServiceMail> {
        None
    }

    fn account_email(&self, _id: Uuid) -> Option<Vec<u8>> {
        None
    }

    fn email_send(&self, _request: &EmailSend) -> Option<&'static str> {
        None
    }
}

/// The no-services door for one session's host facts.
pub(crate) fn no_services_door(host: ServiceHost) -> Arc<dyn ServiceDoor> {
    Arc::new(NoServices { host })
}

/// Reads the two string arguments `llGetNextEmail` carries.
///
/// The arity and the kinds are fixed by the declared signature the engine
/// compiles against (`builtins.txt` 158, `void llGetNextEmail( string address,
/// string subject )`), and the shim packs what the stack carries
/// (`executor.cpp`, `ferroan_lane_call`). A wire that does not carry two strings
/// is therefore a wiring bug no running script can reach, and it is reported as
/// the lane's own fault rather than guessed at.
fn two_strings(args: &[LaneArg]) -> Result<(&[u8], &[u8]), LaneFault> {
    let [LaneArg::String(first), LaneArg::String(second)] = args else {
        return Err(LaneFault {
            message: "llGetNextEmail's wire does not carry two string arguments".to_owned(),
        });
    };
    Ok((first, second))
}

/// The production body of `llGetNextEmail` (Q273a).
///
/// The pin's shim routes it through `RunAsync` (`SyscallShim.cs` 2345-2357), so
/// the registration is [`LaneKind::Async`](crate::LaneKind) and the body never
/// sees a deadline. The body itself is `LSLSystemAPI.cs` 15451-15483: the
/// module's `GetNextEmail` on the host's own queue, the mail posted as the
/// prim-wide `email` event when there is one, and no sleep on any path — the
/// syscall's delay stays 0 (`docs/plans/PHASE4-FUNCTIONS-COMMS.md` 189).
///
/// The post is not made here. The body answers with the mail on
/// [`LaneOutcome::email`] and the script thread posts it to every script of the
/// prim, which is the pin's ordering — the post is enqueued inside the body,
/// before the async return — without a worker holding a path to the sessions.
pub(crate) fn email_next_body(door: Arc<dyn ServiceDoor>) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let (address, subject) = two_strings(args)?;
        // The pin passes the two LSL strings on unchanged; the module's own
        // match is `StringComparison.InvariantCultureIgnoreCase` over the
        // queued sender and subject (`EmailModule.cs` 636-692), and a sender or
        // subject the module cannot match is its lookup miss, which is `None`
        // here and the pin's return without a post.
        let mail = door.email_next(address, subject);
        Ok(LaneOutcome {
            value: LaneAnswer::Void,
            delay_ms: 0,
            event: None,
            email: mail,
        })
    })
}

/// The sleep `llEmail` and both `llTargetedEmail` forms carry (Q370).
///
/// `ScriptSleep(20000)` is in a `finally` on all three (`LSLSystemAPI.cs`
/// 15446-15449, 21608-21610, 21664), so the twenty seconds are on every path
/// the body survives — no module, a caught exception, a group-owned target, a
/// text over the cap — and the four-argument form's type 2 carries forty: its
/// `llEmail` call's own `finally` has already added 20000 and the outer one adds
/// 20000 again (21649-21665), which is TB173 and
/// `docs/plans/PHASE4-FUNCTIONS-COMMS.md` 324. The lane carries the sleep with
/// the answer ([`LaneOutcome::delay_ms`]) as the pin's `AddDelay` does for a
/// deferred call, and it accumulates the way the pin's does for the nested
/// case, so the two wakes are 20000 and 40000 and not one of each.
pub(crate) const EMAIL_SLEEP_MS: u32 = 20_000;

/// The subject-plus-message cap of the three-argument `llTargetedEmail` (Q370).
///
/// `(subject ?? "").Length + (message ?? "").Length > 4096` (21580), a count of
/// .NET `string.Length`, so UTF-16 code units and not bytes. The cap is checked
/// before the group and creator rules and before the account lookup, so a text
/// over it returns with no frame round trip and no send, and the sleep still
/// runs.
pub(crate) const TARGETED_TEXT_CAP: usize = 4_096;

/// The three-argument form's two targets (Q370), `LSLSystemAPI.cs` 21576.
const TARGET_ROOT_CREATOR: i64 = 1;
const TARGET_OBJECT_OWNER: i64 = 2;

/// The four-argument form's one type that sends (Q370), 21650-21663. Its 2 is
/// "external email — same as `llEmail`" and not the three-argument form's
/// target 2, "the object owner": the same number means two different things in
/// the two bodies, and a body that read one as the other would mail an object
/// owner an external address or stub an external send.
const TARGETED_EXTERNAL: i64 = 2;

/// The UTF-16 code-unit count of two byte strings taken as .NET `string.Length`
/// would (Q370).
///
/// A byte that is not UTF-8 decodes to one U+FFFD per invalid sequence, the
/// replacement the .NET conversion the pin's own strings came through writes;
/// the cap sits at 4096 units and only the boundary case can tell the two
/// counts apart, and it is the same divergence `email_next`'s sender and
/// subject carry (`docs/found/Q273a.md`).
fn targeted_units(subject: &[u8], message: &[u8]) -> usize {
    let subject = std::str::from_utf8(subject).map_or(0, |text| text.encode_utf16().count());
    let message = std::str::from_utf8(message).map_or(0, |text| text.encode_utf16().count());
    subject + message
}

/// Reads the arguments one of the three bodies carries (Q370).
///
/// The arity and the kinds are fixed by the declared signatures the engine
/// compiles against (`builtins.txt` 75 and 502, and
/// `slua-patch/ll-builtins.txt` for the four-argument form the engine does not
/// declare), and the shim packs what the stack carries (`executor.cpp`,
/// `ferroan_lane_call`). A wire that does not carry them is a wiring bug no
/// running script can reach, and it is reported as the lane's own fault rather
/// than guessed at, as `two_strings` reports `llGetNextEmail`'s.
/// One send call's three texts in the order the pin reads them: address,
/// subject and message (`LSLSystemAPI.cs` 15432-15450, 21574-21612).
type SendTexts<'a> = (&'a [u8], &'a [u8], &'a [u8]);

fn send_strings<'a>(args: &'a [LaneArg], function: &str) -> Result<SendTexts<'a>, LaneFault> {
    let [
        LaneArg::String(first),
        LaneArg::String(second),
        LaneArg::String(third),
    ] = args
    else {
        return Err(LaneFault {
            message: format!("{function}'s wire does not carry three string arguments"),
        });
    };
    Ok((first, second, third))
}

/// `IEmailModule.SendEmail(m_host.UUID, owner, address, subject, body)` over the
/// facts the frame answered (Q370).
///
/// The frame's answer is `None` where the frame is gone, which is the pin's
/// `World?.RequestModuleInterface<IEmailModule>()` null for `llEmail` (15438)
/// and its `World == null` return for the targeted form (21579): no send, and
/// the body's own `finally` sleep still runs. The door answers `None` where the
/// region holds no module, which is the same return the pin gives with
/// `RequestModuleInterface` null and `emailModule?.` (15439, 21602). Neither is
/// observable to a script beyond the sleep, which is why the no-module case is
/// the case a shipped region runs (Q370b supplies the module).
///
/// The facts are asked for on every call and not only where a send will be
/// made, which the pin cannot do: it resolves them *inside* `SendEmail`, after
/// its module lookup (`EmailModule.cs` 424-425), and a door holding no scenes
/// cannot. The extra round trip is one channel message answered on the frame's
/// own loop, at a rate the call's own 20-second sleep bounds, and it changes no
/// answer.
fn door_send(
    door: &dyn ServiceDoor,
    ask: Option<&Arc<dyn PartFactsAsk>>,
    host: ServiceHost,
    owner: Uuid,
    address: Vec<u8>,
    subject: Vec<u8>,
    body: Vec<u8>,
) {
    let Some(facts) = ask.and_then(|ask| ask.part_facts(host.prim, host.item)) else {
        return;
    };
    let _ = door.email_send(&EmailSend {
        object_id: host.prim,
        owner_id: owner,
        address,
        subject,
        body,
        facts,
    });
}

/// The production body of `llEmail` (Q370).
///
/// The pin's shim routes it through `RunAsync` (`SyscallShim.cs` 2331-2343), so
/// the registration is [`LaneKind::Async`](crate::LaneKind) and the body never
/// sees a deadline. The body is `LSLSystemAPI.cs` 15432-15450: the module
/// lookup, the send charged to `m_host.OwnerID`, the caught exception logged and
/// the `finally` sleep. No address is rewritten, no event is posted, and the
/// sleep is 20000 on every path including no module.
pub(crate) fn email_body(
    door: Arc<dyn ServiceDoor>,
    ask: Option<Arc<dyn PartFactsAsk>>,
) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let (address, subject, body) = send_strings(args, "llEmail")?;
        let host = door.host();
        door_send(
            door.as_ref(),
            ask.as_ref(),
            host,
            host.owner,
            address.to_vec(),
            subject.to_vec(),
            body.to_vec(),
        );
        Ok(LaneOutcome {
            value: LaneAnswer::Void,
            delay_ms: EMAIL_SLEEP_MS,
            event: None,
            email: None,
        })
    })
}

/// The production body of both `llTargetedEmail` forms (Q370).
///
/// One registration serves both overloads, as the pin's one LSL name does: the
/// engine declares the three-argument form (`builtins.txt` 502) and the
/// four-argument one the region appends (`slua-patch/ll-builtins.txt`, the pin's
/// `Defaults.cs` 4617-4622, table index 653), the compiler picks by the call's
/// argument count (D167's overload rule) and the shim packs what the stack
/// carries, so the body reads the arity off the wire. The pin's shims are two
/// (`Shim_llTargetedEmail3` 6350-6356 and `Shim_llTargetedEmail` 7148-7155),
/// both `Defer` with the needs-service argument `true`, so the registration is
/// [`LaneKind::Service`](crate::LaneKind) and the body runs inside the lane's
/// deadline.
///
/// The three-argument form is `LSLSystemAPI.cs` 21574-21612 in the pin's order:
/// the null-host guard, the 4096-unit cap, the parent's null, the target's
/// recipient rule — target 2 refuses a group-owned part and mails the group's
/// owner, target 1 mails the root creator only when this script's own item was
/// created by that creator, and any other target returns — the account lookup,
/// the send charged to `parent.OwnerID`, and the `finally` sleep. The
/// four-argument form is 21649-21665: type 2 calls `llEmail`, whose own
/// `finally` has already added 20000, and then adds 20000 again for 40000
/// (TB173); the other types call `Stub`, which logs and does not shout
/// (238-239), and sleep 20000.
pub(crate) fn targeted_email_body(
    door: Arc<dyn ServiceDoor>,
    ask: Option<Arc<dyn PartFactsAsk>>,
) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let host = door.host();
        // The four-argument form first: its first argument is an integer and
        // its second a string, and the three-argument form's is too, so the
        // arity is the only thing that tells them apart.
        let delay = match args {
            [
                LaneArg::Int(target),
                LaneArg::String(subject),
                LaneArg::String(message),
            ] => three_arg_targeted(door.as_ref(), ask.as_ref(), host, *target, subject, message),
            [
                LaneArg::Int(target_type),
                LaneArg::String(address),
                LaneArg::String(subject),
                LaneArg::String(message),
            ] => four_arg_targeted(
                door.as_ref(),
                ask.as_ref(),
                host,
                *target_type,
                address,
                subject,
                message,
            ),
            _ => {
                return Err(LaneFault {
                    message: "llTargetedEmail's wire carries neither of its two declared \
                              arities"
                        .to_owned(),
                });
            }
        };
        Ok(LaneOutcome {
            value: LaneAnswer::Void,
            delay_ms: delay,
            event: None,
            email: None,
        })
    })
}

/// The three-argument form's half of [`targeted_email_body`] (Q370).
fn three_arg_targeted(
    door: &dyn ServiceDoor,
    ask: Option<&Arc<dyn PartFactsAsk>>,
    host: ServiceHost,
    target: i64,
    subject: &[u8],
    message: &[u8],
) -> u32 {
    // `if (m_host == null || World == null) return;` (21579): the session with
    // no routing, and the frame gone. The sleep still runs.
    if host.prim.is_nil() {
        return EMAIL_SLEEP_MS;
    }
    // The cap (21580), before the group and creator rules and before the
    // account lookup, so a text over it costs no frame round trip.
    if targeted_units(subject, message) > TARGETED_TEXT_CAP {
        return EMAIL_SLEEP_MS;
    }
    let Some(facts) = ask.and_then(|ask| ask.part_facts(host.prim, host.item)) else {
        return EMAIL_SLEEP_MS;
    };
    // `parent == null` (21583): the region holds no such part.
    if !facts.present {
        return EMAIL_SLEEP_MS;
    }
    let recipient = if target == TARGET_OBJECT_OWNER {
        // `parent.OwnerID == parent.GroupID` (21587): a group-owned part
        // returns before the send.
        if facts.group_owner == facts.group_id {
            return EMAIL_SLEEP_MS;
        }
        facts.group_owner
    } else if target == TARGET_ROOT_CREATOR {
        // `item == null || item.CreatorID != parent.RootPart.CreatorID`
        // (21593): upstream's guard against creator spam.
        if !facts.item_present || facts.item_creator != facts.root_creator {
            return EMAIL_SLEEP_MS;
        }
        facts.root_creator
    } else {
        return EMAIL_SLEEP_MS;
    };
    // `GetUserAccount(...)` (21598) and its two refusals (21599).
    let Some(account) = door.account_email(recipient) else {
        return EMAIL_SLEEP_MS;
    };
    door_send(
        door,
        ask,
        host,
        facts.group_owner,
        account,
        subject.to_vec(),
        message.to_vec(),
    );
    EMAIL_SLEEP_MS
}

/// The four-argument form's half of [`targeted_email_body`] (Q370).
fn four_arg_targeted(
    door: &dyn ServiceDoor,
    ask: Option<&Arc<dyn PartFactsAsk>>,
    host: ServiceHost,
    target_type: i64,
    address: &[u8],
    subject: &[u8],
    message: &[u8],
) -> u32 {
    if target_type != TARGETED_EXTERNAL {
        // `Stub` (238-239): a warning log and nothing a script hears. The pin's
        // text names the type and the item.
        log::warn!(
            "[PhloxAPI]: STUB llTargetedEmail(targetType={target_type}) called from {}",
            host.item
        );
        return EMAIL_SLEEP_MS;
    }
    // `llEmail(address, subject, message)` (21655), whose own `finally` has
    // already added the first 20000 (15446-15449).
    door_send(
        door,
        ask,
        host,
        host.owner,
        address.to_vec(),
        subject.to_vec(),
        message.to_vec(),
    );
    // TB173: the outer `ScriptSleep(20000)` (21664) on top of the inner one.
    EMAIL_SLEEP_MS * 2
}

/// The three per-item email registrations one session's door and the region's
/// part-facts seat make (Q370).
///
/// The thread boxes them at the region start beside `llGetNextEmail`'s, because
/// a body's own context is one per script — the pin's `LSLSystemAPI` reads
/// `m_host` and `m_itemID` off itself (15440, 15458) — and the lane's
/// thread-level map holds one entry per function. A thread the region handed no
/// part-facts seat boxes the bodies with `None`, which answers the pin's
/// `World == null` on every path and still sleeps.
pub(crate) fn email_registrations(
    door: Arc<dyn ServiceDoor>,
    ask: Option<Arc<dyn PartFactsAsk>>,
) -> Vec<(String, LaneRegistration)> {
    vec![
        (
            "llEmail".to_owned(),
            LaneRegistration {
                // `Shim_llEmail` routes it through `RunAsync`
                // (`SyscallShim.cs` 2331-2343), so the call runs on the async
                // lane: no deadline, and the failure value is never used.
                kind: LaneKind::Async,
                failure: LaneAnswer::Void,
                body: email_body(Arc::clone(&door), ask.clone()),
            },
        ),
        (
            "llTargetedEmail".to_owned(),
            LaneRegistration {
                // Both shims `Defer` with the needs-service argument `true`
                // (`SyscallShim.cs` 6350-6356 and 7148-7155), so the call runs
                // on the service lane and carries the deadline. The failure
                // value is what the script sees when the deadline wins; both
                // forms answer nothing, so it is the void answer the pin's
                // `Defer` pushes for a null result (1136-1143).
                kind: LaneKind::Service,
                failure: LaneAnswer::Void,
                body: targeted_email_body(door, ask),
            },
        ),
    ]
}

/// Whether one mail may be posted, reporting the drop.
///
/// Returns `false` when the mail's four texts pass [`EMAIL_POST_BYTES`]. Called
/// on the script thread, at the post, before any session's queue is touched, so
/// a dropped mail is never copied into one. The action is a drop and not a
/// refusal, as the posted queue's own depth drops are (`events.rs`): no caller
/// is answered with an error, the mail is simply not delivered, and cutting it
/// would tell a script a sender or a subject the queue does not hold.
pub(crate) fn admit_email_post(mail: &ServiceMail) -> bool {
    if mail.fits() {
        return true;
    }
    drop_bound(
        ferroan_diag::SCRIPT_EMAIL_POST,
        Kind::Hard,
        EMAIL_POST_BYTES as u64,
        mail.text_bytes() as u64,
        ROUTE,
    );
    false
}

/// The tests that read or move the `script.email-post-bytes` counter serialize
/// on this guard.
///
/// The counter is process-global and this crate's tests run in parallel in one
/// binary, so a test measuring a delta across its run sees another test's
/// increment land inside the window. Three touch it: the bound's own count
/// test below, the drop test in `thread.rs` (`FixedMail::Oversize` drops one
/// mail through the real post), and the no-source probe in `thread.rs`, which
/// reads the counter to prove the missing-module path leaves no readout. One
/// guard per test, held for the test's whole body, keeps the three windows from
/// overlapping. A panicking test must not strand the other two, so a poisoned
/// guard is taken over rather than propagated.
#[cfg(test)]
pub(crate) mod bound_series {
    use std::sync::{Mutex, MutexGuard};

    static SERIES: Mutex<()> = Mutex::new(());

    /// The series guard, held until dropped.
    pub(crate) fn take() -> MutexGuard<'static, ()> {
        SERIES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A door over fixed answers, for the body tests.
    struct FixedDoor {
        host: ServiceHost,
        mail: Option<ServiceMail>,
        asked: std::sync::Mutex<Vec<(Vec<u8>, Vec<u8>)>>,
    }

    impl FixedDoor {
        fn new(mail: Option<ServiceMail>) -> Arc<Self> {
            Arc::new(Self {
                host: ServiceHost {
                    prim: Uuid::from_u128(1),
                    owner: Uuid::from_u128(2),
                    item: Uuid::from_u128(3),
                },
                mail,
                asked: std::sync::Mutex::new(Vec::new()),
            })
        }

        fn taken(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
            self.asked.lock().unwrap_or_else(|p| p.into_inner()).clone()
        }
    }

    impl ServiceDoor for FixedDoor {
        fn host(&self) -> ServiceHost {
            self.host
        }

        fn email_next(&self, sender: &[u8], subject: &[u8]) -> Option<ServiceMail> {
            self.asked
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push((sender.to_vec(), subject.to_vec()));
            self.mail.clone()
        }

        fn account_email(&self, _id: Uuid) -> Option<Vec<u8>> {
            None
        }

        fn email_send(&self, _request: &EmailSend) -> Option<&'static str> {
            // This door holds a mail to read and no module to send through:
            // the send's own proofs build their door (Q370).
            None
        }
    }

    fn args(strings: &[&[u8]]) -> Vec<LaneArg> {
        strings
            .iter()
            .map(|text| LaneArg::String(text.to_vec()))
            .collect()
    }

    fn mail(message: usize) -> ServiceMail {
        ServiceMail {
            time: b"1700000000".to_vec(),
            sender: b"sender@example.com".to_vec(),
            subject: b"subj".to_vec(),
            message: vec![b'm'; message],
            num_left: 2,
        }
    }

    #[test]
    fn the_email_next_body_answers_the_mail_and_no_value() {
        let want = mail(4);
        let body = email_next_body(FixedDoor::new(Some(want.clone())));
        let outcome = body(&args(&[b"filter@example.com", b"subj"])).expect("the body answers");
        assert_eq!(
            outcome,
            LaneOutcome {
                value: LaneAnswer::Void,
                delay_ms: 0,
                event: None,
                email: Some(want),
            },
            "llGetNextEmail answers no value, sleeps nothing and carries the mail"
        );
    }

    #[test]
    fn the_email_next_body_passes_the_two_arguments_on_unchanged() {
        let door = FixedDoor::new(None);
        let body = email_next_body(Arc::clone(&door) as Arc<dyn ServiceDoor>);
        body(&args(&[b"", b""])).expect("the body answers");
        assert_eq!(
            door.taken().as_slice(),
            [(b"".to_vec(), b"".to_vec())],
            "the pin passes both LSL strings on, empty included"
        );
    }

    #[test]
    fn the_email_next_body_answers_no_mail_when_the_module_has_none() {
        let body = email_next_body(FixedDoor::new(None));
        let outcome = body(&args(&[b"", b""])).expect("the body answers");
        assert_eq!(outcome.email, None, "the missing mail is the pin's return");
        assert_eq!(outcome.delay_ms, 0, "llGetNextEmail sleeps on no path");
    }

    #[test]
    fn a_wire_that_is_not_two_strings_faults() {
        let body = email_next_body(FixedDoor::new(None));
        let fault = body(&[LaneArg::Int(1), LaneArg::Int(2)]).expect_err("the kinds are wrong");
        assert!(
            fault.message.contains("two string arguments"),
            "the fault names the shape: {}",
            fault.message
        );
        let short = body(&args(&[b"only one"])).expect_err("the arity is wrong");
        assert!(
            short.message.contains("two string arguments"),
            "the one-argument wire is the same fault: {}",
            short.message
        );
    }

    #[test]
    fn the_post_bound_counts_the_four_texts_together() {
        // The bound's counter is read and moved by two other tests in this
        // binary; the series guard keeps their windows apart from this one's
        // drop below (`bound_series`).
        let _series = bound_series::take();
        assert!(admit_email_post(&mail(64)), "an ordinary mail passes");
        // The three short texts are the pin suite's own stand-in's — 10 bytes of
        // time, 18 of sender and 4 of subject — so the message is what reaches
        // the cap, and the bound counts the four together and not the message
        // alone. The count is read off an empty-message mail rather than written
        // down twice, and the writing-down is what the last line holds.
        let fixed = mail(0).text_bytes();
        assert_eq!(fixed, 32, "the three short texts' own count");
        let at = mail(EMAIL_POST_BYTES - fixed);
        assert_eq!(at.text_bytes(), EMAIL_POST_BYTES);
        assert!(admit_email_post(&at), "the cap itself passes");
        let over = mail(EMAIL_POST_BYTES - fixed + 1);
        assert_eq!(over.text_bytes(), EMAIL_POST_BYTES + 1);
        assert!(!admit_email_post(&over), "one byte past is dropped");
    }

    // ── Q370: the three send calls ────────────────────────────────────────
    //
    // Every expected value below is read off the pin's own lines at Pin10
    // `7dbaf74dd6d4c520d31875b7e37a31fade29323a` and named at the assertion,
    // not derived from this code: the bodies are `LSLSystemAPI.cs` 15432-15450
    // (`llEmail`), 21574-21612 (the three-argument `llTargetedEmail`) and
    // 21649-21665 (the four-argument one), and the module the send lands in is
    // `EmailModule.cs` 376-440.

    /// A door over one module, one account and a record of every send.
    struct SendDoor {
        host: ServiceHost,
        module: bool,
        account: Option<Vec<u8>>,
        sends: std::sync::Mutex<Vec<EmailSend>>,
        accounts: std::sync::Mutex<Vec<Uuid>>,
    }

    impl SendDoor {
        fn new(module: bool) -> Arc<Self> {
            Arc::new(Self {
                host: ServiceHost {
                    prim: Uuid::from_u128(0x370_0001),
                    owner: Uuid::from_u128(0x370_0002),
                    item: Uuid::from_u128(0x370_0003),
                },
                module,
                account: Some(b"recipient@example.invalid".to_vec()),
                sends: std::sync::Mutex::new(Vec::new()),
                accounts: std::sync::Mutex::new(Vec::new()),
            })
        }

        fn taken(&self) -> Vec<EmailSend> {
            self.sends.lock().unwrap_or_else(|p| p.into_inner()).clone()
        }

        fn asked_accounts(&self) -> Vec<Uuid> {
            self.accounts
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone()
        }
    }

    impl ServiceDoor for SendDoor {
        fn host(&self) -> ServiceHost {
            self.host
        }

        fn email_next(&self, _sender: &[u8], _subject: &[u8]) -> Option<ServiceMail> {
            None
        }

        fn account_email(&self, id: Uuid) -> Option<Vec<u8>> {
            self.accounts
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(id);
            self.account.clone()
        }

        fn email_send(&self, request: &EmailSend) -> Option<&'static str> {
            if !self.module {
                return None;
            }
            self.sends
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(request.clone());
            Some("smtp")
        }
    }

    /// The frame's answer, fixed: `None` is the frame gone.
    struct FixedAsk(Option<PartFacts>);

    impl PartFactsAsk for FixedAsk {
        fn part_facts(&self, _prim: Uuid, _item: Uuid) -> Option<PartFacts> {
            self.0.clone()
        }
    }

    /// One present part with the ids the three-argument form's rules read.
    fn facts() -> PartFacts {
        PartFacts {
            name: "Q370 prim".to_owned(),
            position: "(12, 40, 23)".to_owned(),
            region: "Unit test region (256000, 256000)".to_owned(),
            present: true,
            local: vec![Uuid::from_u128(0x370_0001)],
            group_owner: Uuid::from_u128(0x370_0004),
            group_id: Uuid::nil(),
            root_creator: Uuid::from_u128(0x370_0005),
            item_present: true,
            item_creator: Uuid::from_u128(0x370_0005),
        }
    }

    fn text(value: &str) -> LaneArg {
        LaneArg::String(value.as_bytes().to_vec())
    }

    fn run(body: &LaneBody, args: &[LaneArg]) -> LaneOutcome {
        match body(args) {
            Ok(outcome) => outcome,
            Err(fault) => panic!("the body faulted: {}", fault.message),
        }
    }

    /// `llEmail` sends the pin's five arguments and carries 20000 ms
    /// (15432-15450): the send is charged to `m_host.OwnerID` (15440) and the
    /// object id is `m_host.UUID`, and the `finally` sleep is on the send path
    /// as it is on every other.
    #[test]
    fn ll_email_sends_the_pins_five_arguments_and_sleeps_twenty_seconds() {
        let door = SendDoor::new(true);
        let ask: Arc<dyn PartFactsAsk> = Arc::new(FixedAsk(Some(facts())));
        let outcome = run(
            &email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::clone(&ask)),
            ),
            &[text("sender@example.invalid"), text("sub"), text("body")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS, "15446-15449");
        assert_eq!(outcome.value, LaneAnswer::Void);
        assert!(outcome.event.is_none(), "no event is posted (15432-15450)");
        assert!(outcome.email.is_none(), "llEmail posts no mail");
        let sends = door.taken();
        assert_eq!(sends.len(), 1);
        assert_eq!(sends[0].object_id, door.host.prim, "m_host.UUID (15440)");
        assert_eq!(sends[0].owner_id, door.host.owner, "m_host.OwnerID (15440)");
        assert_eq!(sends[0].address, b"sender@example.invalid");
        assert_eq!(sends[0].subject, b"sub");
        assert_eq!(sends[0].body, b"body");
        let sent = &sends[0].facts;
        assert_eq!(sent.name, "Q370 prim");
        assert_eq!(sent.position, "(12, 40, 23)");
        assert_eq!(sent.region, "Unit test region (256000, 256000)");
        assert!(sent.present);
        assert_eq!(sent.local, vec![Uuid::from_u128(0x370_0001)]);
    }

    /// The three no-send paths of `llEmail`, each still carrying 20000 ms: a
    /// missing module (15438-15439, the case a shipped region runs until Q370b
    /// supplies one), a frame gone — the pin's `World?.` null, which is the same
    /// return — and a wire that is not three strings, which is the lane's own
    /// fault and not a send.
    #[test]
    fn ll_email_sleeps_twenty_seconds_with_no_module_and_with_no_frame() {
        let no_module = SendDoor::new(false);
        let outcome = run(
            &email_body(
                Arc::clone(&no_module) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[text("a@example.invalid"), text("s"), text("b")],
        );
        assert_eq!(
            outcome.delay_ms, EMAIL_SLEEP_MS,
            "the finally sleeps either way"
        );
        assert!(no_module.taken().is_empty(), "15438-15439 sends nothing");

        let gone = SendDoor::new(true);
        let outcome = run(
            &email_body(
                Arc::clone(&gone) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(None))),
            ),
            &[text("a@example.invalid"), text("s"), text("b")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(gone.taken().is_empty(), "World?. null is the same return");

        // No ask at all: a region start the frame installed no seat for.
        let seatless = SendDoor::new(true);
        let outcome = run(
            &email_body(Arc::clone(&seatless) as Arc<dyn ServiceDoor>, None),
            &[text("a@example.invalid"), text("s"), text("b")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(seatless.taken().is_empty());

        let fault = email_body(
            SendDoor::new(true) as Arc<dyn ServiceDoor>,
            Some(Arc::new(FixedAsk(Some(facts())))),
        )(&[text("only-one")]);
        assert!(fault.is_err(), "a wire that is not three strings faults");
    }

    /// Target 2 of the three-argument form mails the object owner and is charged
    /// to `parent.OwnerID` (21585-21588, 21602), and carries 20000 ms (21608-21610).
    #[test]
    fn the_three_argument_form_mails_the_object_owner() {
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[LaneArg::Int(2), text("sub"), text("msg")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        let sends = door.taken();
        assert_eq!(sends.len(), 1);
        assert_eq!(
            sends[0].address, b"recipient@example.invalid",
            "21599, 21602"
        );
        assert_eq!(
            sends[0].owner_id,
            facts().group_owner,
            "parent.OwnerID, not m_host.OwnerID (21602)"
        );
        assert_eq!(sends[0].object_id, door.host.prim, "m_host.UUID (21602)");
        assert_eq!(door.asked_accounts(), vec![facts().group_owner], "21598");
    }

    /// The three-argument form's four returns before the send, each carrying
    /// 20000 ms: a group-owned target 2 (21587), target 1 whose item's creator
    /// is not the root creator's (21593), a target neither 1 nor 2 (21596), and
    /// an account with no email (21599).
    #[test]
    fn the_three_argument_form_returns_before_the_send_on_its_four_guards() {
        // A group-owned part: OwnerID == GroupID.
        let mut group_owned = facts();
        group_owned.group_id = group_owned.group_owner;
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(group_owned)))),
            ),
            &[LaneArg::Int(2), text("s"), text("m")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(door.taken().is_empty(), "21587 returns before the send");
        assert!(door.asked_accounts().is_empty(), "and before the lookup");

        // Target 1 whose item was made by someone else.
        let mut other = facts();
        other.item_creator = Uuid::from_u128(0x370_0009);
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(other)))),
            ),
            &[LaneArg::Int(1), text("s"), text("m")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(
            door.taken().is_empty(),
            "21593 is upstream's creator-spam guard"
        );

        // Target 1 with no item at all is the same return.
        let mut no_item = facts();
        no_item.item_present = false;
        let door = SendDoor::new(true);
        run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(no_item)))),
            ),
            &[LaneArg::Int(1), text("s"), text("m")],
        );
        assert!(door.taken().is_empty(), "item == null (21593)");

        // Any other target.
        let door = SendDoor::new(true);
        for target in [0, 3, -1] {
            let outcome = run(
                &targeted_email_body(
                    Arc::clone(&door) as Arc<dyn ServiceDoor>,
                    Some(Arc::new(FixedAsk(Some(facts())))),
                ),
                &[LaneArg::Int(target), text("s"), text("m")],
            );
            assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS, "target {target}");
        }
        assert!(
            door.taken().is_empty(),
            "21596 returns for every other target"
        );

        // An account with no email, which `SendDoor`'s fixed account cannot be:
        // the miss is proved through a door that answers none, the same `None`
        // the pin's `account == null || string.IsNullOrEmpty(account.Email)`
        // reads (21599).
        struct NoAccount;
        impl ServiceDoor for NoAccount {
            fn host(&self) -> ServiceHost {
                ServiceHost::nil()
            }
            fn email_next(&self, _: &[u8], _: &[u8]) -> Option<ServiceMail> {
                None
            }
            fn account_email(&self, _: Uuid) -> Option<Vec<u8>> {
                None
            }
            fn email_send(&self, _: &EmailSend) -> Option<&'static str> {
                panic!("a door with no account must not reach the send (21599)")
            }
        }
        let outcome = run(
            &targeted_email_body(Arc::new(NoAccount), Some(Arc::new(FixedAsk(Some(facts()))))),
            &[LaneArg::Int(2), text("s"), text("m")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
    }

    /// The 4096-unit cap is checked before the group and creator rules and
    /// before the account lookup (21580), in .NET `string.Length` units, and
    /// the sleep still runs.
    #[test]
    fn the_three_argument_form_caps_the_text_before_it_asks_the_frame() {
        let door = SendDoor::new(true);
        // 4096 units exactly: the cap is `> 4096`, so this one sends.
        let at_cap = "a".repeat(4096);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[LaneArg::Int(2), text(&at_cap), text("")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert_eq!(door.taken().len(), 1, "21580 admits exactly 4096");

        // One unit over: nothing is asked of the frame and nothing is sent.
        let over = SendDoor::new(true);
        struct CountingAsk;
        impl PartFactsAsk for CountingAsk {
            fn part_facts(&self, _: Uuid, _: Uuid) -> Option<PartFacts> {
                panic!("the cap is checked before the frame round trip (21580)")
            }
        }
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&over) as Arc<dyn ServiceDoor>,
                Some(Arc::new(CountingAsk)),
            ),
            &[LaneArg::Int(2), text(&"a".repeat(4097)), text("")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS, "21608-21610");
        assert!(over.taken().is_empty());

        // An astral character counts as two units, the way `string.Length` does.
        let wide = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&wide) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[LaneArg::Int(2), text(&"a".repeat(4095)), text("\u{1f600}")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(
            wide.taken().is_empty(),
            "4095 + 2 units is over the cap, and the pin counts a surrogate pair as two"
        );
    }

    /// The four-argument form: type 2 calls `llEmail` and carries 40000 ms
    /// because the inner `finally` has already added 20000 (21649-21665, TB173),
    /// and types 0 and 1 stub and carry 20000 with no send (238-239).
    #[test]
    fn the_four_argument_form_doubles_the_sleep_for_type_two() {
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[
                LaneArg::Int(2),
                text("external@example.invalid"),
                text("sub"),
                text("msg"),
            ],
        );
        assert_eq!(
            outcome.delay_ms,
            EMAIL_SLEEP_MS * 2,
            "TB173: the inner finally added 20000 and the outer adds 20000 (21655, 21664)"
        );
        let sends = door.taken();
        assert_eq!(sends.len(), 1, "one send, as llEmail makes");
        assert_eq!(sends[0].address, b"external@example.invalid", "21655");
        assert_eq!(
            sends[0].owner_id, door.host.owner,
            "llEmail's own owner, m_host.OwnerID (15440), not parent.OwnerID"
        );

        for target_type in [0, 1, 3] {
            let stub = SendDoor::new(true);
            let outcome = run(
                &targeted_email_body(
                    Arc::clone(&stub) as Arc<dyn ServiceDoor>,
                    Some(Arc::new(FixedAsk(Some(facts())))),
                ),
                &[
                    LaneArg::Int(target_type),
                    text("external@example.invalid"),
                    text("sub"),
                    text("msg"),
                ],
            );
            assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS, "type {target_type}");
            assert!(stub.taken().is_empty(), "type {target_type} sends nothing");
        }
    }

    /// The three-argument form's null-host guard: a session with no routing
    /// answers the pin's `m_host == null` return (21579) with the sleep and no
    /// frame round trip.
    #[test]
    fn the_three_argument_form_answers_a_nil_host_without_asking_the_frame() {
        struct NilHostDoor;
        impl ServiceDoor for NilHostDoor {
            fn host(&self) -> ServiceHost {
                ServiceHost::nil()
            }
            fn email_next(&self, _: &[u8], _: &[u8]) -> Option<ServiceMail> {
                None
            }
            fn account_email(&self, _: Uuid) -> Option<Vec<u8>> {
                None
            }
            fn email_send(&self, _: &EmailSend) -> Option<&'static str> {
                panic!("a nil host must not send (21579)")
            }
        }
        struct CountingAsk;
        impl PartFactsAsk for CountingAsk {
            fn part_facts(&self, _: Uuid, _: Uuid) -> Option<PartFacts> {
                panic!("a nil host must not ask the frame (21579)")
            }
        }
        let outcome = run(
            &targeted_email_body(Arc::new(NilHostDoor), Some(Arc::new(CountingAsk))),
            &[LaneArg::Int(2), text("s"), text("m")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
    }

    /// A wire carrying neither declared arity is the lane's own fault, as
    /// `two_strings` reports `llGetNextEmail`'s: the arity is fixed by the
    /// signatures the engine compiles against and a script cannot reach the
    /// other shape.
    #[test]
    fn a_wire_of_another_arity_faults_the_session() {
        let door = SendDoor::new(true);
        let body = targeted_email_body(door, Some(Arc::new(FixedAsk(Some(facts())))));
        let two = body(&[LaneArg::Int(2), text("s")]);
        assert!(two.is_err(), "neither arity");
        let five = body(&[LaneArg::Int(2), text("a"), text("b"), text("c"), text("d")]);
        assert!(five.is_err(), "and not three of them");
    }
}
