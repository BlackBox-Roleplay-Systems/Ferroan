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

use crate::lane::{LaneAnswer, LaneArg, LaneBody, LaneFault, LaneOutcome};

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

/// What a key-value store reach answered when the store could not serve it:
/// the throw the pin's store work raises and `KeyValueRequest`'s catch-all
/// folds into `0,13` (`LSLSystemAPI.cs` 20550-20557 at Pin10), or the pin's
/// synchronous bodies fold into their `-1` (20468-20471, 20511-20515). The
/// text names the failure for the log the door writes at its end; the bodies
/// answer the code, not the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KvDoorError {
    /// The region holds no experience key-value store — the pin's null
    /// adapter or `HasKeyValueStore`-false adapter
    /// (`PhloxExperienceAdapter.cs` 48, 95). The bodies gate on
    /// [`ServiceDoor::kv_has_store`] before they reach here, so this arm is
    /// the abandoned-worker case: the region behind the door is gone.
    NoStore,
    /// A call to the store failed: transport, reply parse or the service's
    /// own error. The region's door logs the detail.
    Call(String),
}

impl std::fmt::Display for KvDoorError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoStore => write!(formatter, "the region holds no experience store"),
            Self::Call(what) => write!(formatter, "the experience store call failed: {what}"),
        }
    }
}

impl std::error::Error for KvDoorError {}

/// The region's services behind one session's door (Q273a).
///
/// Every method answers the pin's own return for the case it cannot serve:
/// `None` is the missing module, the missing mail or the missing account; the
/// key-value reaches answer [`KvDoorError::NoStore`], which the bodies fold
/// into the pin's storage-exception and `-1` answers. A body never sees a
/// panic from here. A bound is not the door's to answer: the mail's own size
/// is bounded at the post (`admit_email_post`), and the lane carries a body's
/// fault as the session's fault.
///
/// These are the reaches this row's call and the account lookup the email
/// family next to it needs, plus the five key-value reaches Q445's six bodies
/// read through. Two email reaches are not here, and D240 records why. The
/// send half of the email module — `IEmailModule.SendEmail`, the call
/// `llEmail` and `llTargetedEmail` make (`LSLSystemAPI.cs` 15440, 21602) —
/// needs five facts the door does not have: the prim's name, its position
/// text, the region's name, whether the prim is present in this instance, and
/// the set of local prims (`EmailModule.SendRequest`, ported at
/// `crates/ferroan-region/src/email.rs` 192-205). Those are scene reads, and
/// a row that invented them would send a mail the pin would not. A body's
/// reach into scene *state* — a part's values, a write the frame applies —
/// stays on the Q432c scene bridge ([`SceneBridge`](crate::SceneBridge)),
/// which is installed per drive on the script thread and permits one call in
/// flight per thread; a lane worker is neither.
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
    /// No production body calls this yet: this row registers `llGetNextEmail`,
    /// which reads no account, and Q370 wires the two `llTargetedEmail` forms
    /// over it. It is here because the account lookup is one of the reaches the
    /// row names, and a region that holds no account service answers `None`,
    /// which is what the pin answers when `World.UserAccountService` is null.
    fn account_email(&self, id: Uuid) -> Option<Vec<u8>>;

    /// Whether the region holds an experience key-value store: the pin's
    /// `store == null || !store.HasKeyValueStore` gate
    /// (`LSLSystemAPI.cs` 20543-20544), and the synchronous bodies'
    /// `expService != null` tests (20459, 20465, 20482, 20505, 20510). False
    /// is the pin's null adapter or module-only adapter: Ferroan's client has
    /// no module-only shape, so one flag answers both
    /// (`PhloxExperienceAdapter.cs` 48, 95).
    fn kv_has_store(&self) -> bool {
        false
    }

    /// `PhloxExperienceAdapter.DataSizeKeyValue(experienceId)`
    /// (`PhloxExperienceAdapter.cs` 118-119), the used size the quota
    /// projections read — UTF-8 bytes of the pairs the store holds
    /// (`LSLSystemAPI.cs` 20426's basis; the pin's store answers
    /// `SUM(LENGTH(key)+LENGTH(value))` in .NET units,
    /// `ExperienceService.cs` `GetSize`).
    fn kv_size(&self, _experience: Uuid) -> Result<i64, KvDoorError> {
        Err(KvDoorError::NoStore)
    }

    /// `PhloxExperienceAdapter.ReadKeyValue(experienceId, key)`
    /// (`PhloxExperienceAdapter.cs` 73-74): `None` is the missing key — the
    /// pin's null — and a stored empty value is `Some(empty)`, the distinction
    /// the wiki read's `0,14` and the SL read's `0,14`-for-empty turn on
    /// (20596, 20728-20730).
    fn kv_get(&self, _experience: Uuid, _key: &[u8]) -> Result<Option<Vec<u8>>, KvDoorError> {
        Err(KvDoorError::NoStore)
    }

    /// `PhloxExperienceAdapter.CreateKeyValueStatus(experienceId, key, value)`
    /// (`PhloxExperienceAdapter.cs` 98-99): the store's own status text —
    /// `"success"`, `"exists"`, `"full"` or `"error"`
    /// (`ExperienceService.cs` 622-637) — exactly as the service answers it;
    /// the bodies map the statuses.
    fn kv_create(
        &self,
        _experience: Uuid,
        _key: &[u8],
        _value: &[u8],
    ) -> Result<String, KvDoorError> {
        Err(KvDoorError::NoStore)
    }

    /// `PhloxExperienceAdapter.UpdateKeyValueStatus(experienceId, key, value,
    /// check, original)` (`PhloxExperienceAdapter.cs` 102-103): the store's
    /// status text — `"success"`, `"mismatch"`, `"missing"`, `"full"` or
    /// `"error"` (`ExperienceService.cs` 639-657), never a create. The
    /// synchronous bodies read the same call's bool form, `"success"` and
    /// nothing else (`PhloxExperienceAdapter.cs` 79-86), which the SL bodies
    /// map over this reach's status.
    fn kv_update(
        &self,
        _experience: Uuid,
        _key: &[u8],
        _value: &[u8],
        _check: bool,
        _original: &[u8],
    ) -> Result<String, KvDoorError> {
        Err(KvDoorError::NoStore)
    }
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
}
