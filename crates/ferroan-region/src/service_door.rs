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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs,
//   Source/Phlox.ScriptEngine/PhloxEngine.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/PhloxExperienceAdapter.cs.
// Also cited, and carrying no notice of its own:
//   Source/OpenSim.Services.ExperienceService/ExperienceService.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/OpenSim.Region.Framework/Interfaces/IEmailModule.cs
//   Source/OpenSim.Region.CoreModules/Scripting/EMailModules/EmailModule.cs
//   Source/Phlox.ScriptEngine/PhloxExperienceAdapter.cs
//   Source/OpenSim.Services.ExperienceService/ExperienceService.cs
//   Source/OpenSim.Framework/Util.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The service door: the region's services behind one box per session (Q273a).
//!
//! The script thread registers a lane body per session over a
//! [`ServiceDoorSource`] the region hands it (`ScriptThread::set_service_source`),
//! and that source boxes one [`ScriptServiceDoor`] per session from the
//! region's shared [`RegionServices`]. This is the shape the URL module's host
//! takes at a region start (`url_host.rs`, P4.F3.9): the module is region state
//! every script shares, and the per-session part is the host facts the pin's
//! bodies read off `m_host`.
//!
//! # Why the services are held weakly
//!
//! A lane body runs on a `ferroan-service` or `ferroan-async` worker, and a
//! worker the stop join abandons — still inside its body at the 5,000 ms
//! budget, reported on `script.lane-join` — keeps running and keeps whatever
//! its closure captured past region shutdown (`lane.rs`'s rule on
//! [`LaneBody`]). A door that held the email module by `Arc` would break it:
//! the module's throttles, its mail queues and its recorded SMTP sends are
//! region state, and an abandoned body would keep them alive. So
//! [`ScriptServiceDoor`] holds [`RegionServices`] behind a [`Weak`], upgrades
//! it before every call, and answers the pin's own missing-module return when
//! the region is gone — `World.RequestModuleInterface<IEmailModule>()` null
//! makes `llGetNextEmail` return without posting
//! (`LSLSystemAPI.cs` 15456-15457 at Pin10 `7dbaf74dd6`), which is what the
//! call does there anyway.
//!
//! # Threading
//!
//! [`EmailModule`] sits behind its own [`Mutex`], as the URL module does, and
//! the door's calls run on the worker that made them: the frame thread is never
//! waited on, and the frame is never asked for anything (D6). An event the
//! body produces is not posted from the worker — it rides the lane's answer and
//! the script thread posts it prim-wide (`crate::ferroan_scripting`'s
//! `post_prim_email`), which is the pin's own ordering taken one driver later
//! (`PhloxEngine.cs` 1968-2017, 2022-2058).
//!
//! The behaviour sources are OpenSim-Tranquillity at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
//! (`Source/OpenSim.Region.Framework/Interfaces/IEmailModule.cs`,
//! `Source/OpenSim.Region.CoreModules/Scripting/EMailModules/EmailModule.cs`,
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`, and for Q445's key-value
//! reaches `Source/Phlox.ScriptEngine/PhloxExperienceAdapter.cs` and
//! `Source/OpenSim.Services.ExperienceService/ExperienceService.cs`); no code
//! is copied. The module itself is the Q332 port in [`crate::email`], and the
//! connector the key-value reaches run is the Q641/Q642 port in
//! [`crate::experience`].

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use ferroan_scripting::{
    EmailSend, KvDoorError, ServiceDoor, ServiceDoorSource, ServiceHost, ServiceMail,
};
use uuid::Uuid;

use crate::email::{EmailModule, SendRequest};
use crate::experience::{ExperienceClient, ExperienceClientError};

/// The seconds the email module charges its throttles and its queue expiry
/// against (`GetNextEmail` 580-634 sweeps three hourly maps and expires the
/// queues at `EmailModule.cs` 578-694; the ported module takes the reading as
/// its `now` argument).
///
/// The region supplies it, as it supplies every reading a ported module takes:
/// the module is clock-agnostic and the fixtures drive it with an explicit one.
pub type Now = Arc<dyn Fn() -> f64 + Send + Sync>;

/// The production [`Now`]: monotonic seconds since this process's first
/// reading, the shape `Util.GetTimeStamp` answers (`Stopwatch.GetTimestamp() *
/// TimeStampClockPeriod`, `Util.cs` 3678-3682 with the period at 154).
///
/// A monotonic counter and not a wall clock, because that is what the pin's is:
/// the module reads only differences between two of its readings and `now + cap`
/// offsets from one, so a host clock step neither expires a throttle early nor
/// holds one past its window. The epoch is this process's, as the pin's is
/// whatever `Stopwatch.GetTimestamp` counts from.
pub fn region_clock() -> Now {
    use std::sync::OnceLock;
    static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();
    let epoch = EPOCH.get_or_init(std::time::Instant::now);
    Arc::new(move || epoch.elapsed().as_secs_f64())
}

/// The account lookup the two `llTargetedEmail` forms read the recipient's
/// address from (`LSLSystemAPI.cs` 21598-21599:
/// `World.UserAccountService.GetUserAccount(World.RegionInfo.ScopeID, recipient).Email`).
///
/// A region that holds no account service supplies none, and the door answers
/// [`None`] — the pin's own answer for a missing account or an account with no
/// email (21599), for which it sends nothing. Q370 wires the targeted forms
/// over this.
pub trait AccountEmails: Send + Sync {
    /// The recipient's account email, or `None` when there is no account or it
    /// carries no email.
    fn email_of(&self, id: Uuid) -> Option<Vec<u8>>;
}

/// The region's services behind every session's door (Q273a).
///
/// One of these is region state: the email module every script shares, the
/// clock its throttles run on, and the account lookup the targeted forms read.
/// The region owns it and hands the script thread a
/// [`ScriptServiceDoorSource`] over it; the doors hold it weakly.
#[derive(Default)]
pub struct RegionServices {
    /// The region's email module, or `None` when the region holds none: the
    /// pin's `World.RequestModuleInterface<IEmailModule>()` null
    /// (`LSLSystemAPI.cs` 15456), which `llGetNextEmail` answers by returning
    /// without posting and `llEmail` answers by returning into its `finally`
    /// (15438-15439, 15446-15449).
    email: Option<Arc<Mutex<EmailModule>>>,
    /// The module's clock.
    now: Option<Now>,
    /// The account lookup, or `None` when the region holds no account service.
    accounts: Option<Arc<dyn AccountEmails>>,
    /// The region's experience connector, or `None` when the region holds
    /// none: the pin's `World.RequestModuleInterface<IExperienceService>()`
    /// null, which Q445's wiki-form key-value calls answer `0,12`
    /// (`LSLSystemAPI.cs` 20543-20544) and the SL forms fall to the owner's
    /// namespace for (20448-20451 and its arms).
    experience: Option<ExperienceClient>,
    /// The runtime handle the connector's calls block on: a lane worker is a
    /// std thread and the client's calls are async, the shape
    /// `LaneSimulatorGrid` takes (`crate::grid`, Q460), installed at the
    /// region's startup with the client.
    experience_runtime: Option<tokio::runtime::Handle>,
}

impl RegionServices {
    /// An empty set of services: every door answers the pin's missing-module
    /// and missing-account returns.
    pub fn new() -> Self {
        Self::default()
    }

    /// The services over one email module.
    pub fn with_email(mut self, email: Arc<Mutex<EmailModule>>, now: Now) -> Self {
        self.email = Some(email);
        self.now = Some(now);
        self
    }

    /// The services over one account lookup.
    pub fn with_accounts(mut self, accounts: Arc<dyn AccountEmails>) -> Self {
        self.accounts = Some(accounts);
        self
    }

    /// The services over the region's experience connector and the runtime
    /// its calls block on (Q445). A connector the config left off answers
    /// [`ExperienceClient::enabled`] false, and the door's
    /// [`ServiceDoor::kv_has_store`] false with it: the region starts with
    /// the connector off, as the pin's module system leaves the interface
    /// unregistered, and the key-value calls answer the pin's missing-store
    /// returns.
    pub fn with_experience(
        mut self,
        experience: ExperienceClient,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        self.experience = Some(experience);
        self.experience_runtime = Some(runtime);
        self
    }

    /// Whether the region holds an email module. No production path reads
    /// this: the door reaches the module through the `email` field and
    /// answers the pin's missing-module return on its `None` arm, so this
    /// accessor's only reader today is the test at the bottom of this file.
    pub fn has_email(&self) -> bool {
        self.email.is_some()
    }
}

/// Locks the module. A poisoned module keeps its state: every entry is a plain
/// map operation the pin runs without a failure path, and a panic elsewhere in
/// the region does not make the mail queues inconsistent — the same recovery
/// `url_host.rs`, `status.rs` and `staff.rs` take.
fn lock(email: &Mutex<EmailModule>) -> MutexGuard<'_, EmailModule> {
    email.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// One session's door over the region's services.
struct ScriptServiceDoor {
    /// The region's services, held weakly: see the module doc.
    services: Weak<RegionServices>,
    /// The host facts this session's script carries.
    host: ServiceHost,
}

/// The LSL text as the module's own strings.
///
/// The pin passes both arguments on as .NET strings, which are UTF-16, and the
/// module matches them with `StringComparison.InvariantCultureIgnoreCase`
/// (`EmailModule.cs` 636-692), an empty sender or subject meaning "any". A
/// script's LSL string is bytes, and the bytes that are not UTF-8 have no
/// .NET-string counterpart Ferroan can name, so they match nothing: the answer
/// is the module's lookup miss, which is the pin's return without a post. The
/// divergence is recorded in `docs/found/Q273a.md`.
fn text(bytes: &[u8]) -> Option<String> {
    std::str::from_utf8(bytes).map(str::to_owned).ok()
}

impl ServiceDoor for ScriptServiceDoor {
    fn host(&self) -> ServiceHost {
        self.host
    }

    fn email_next(&self, sender: &[u8], subject: &[u8]) -> Option<ServiceMail> {
        // A region already gone answers the pin's missing module: the worker
        // that calls this is a lane worker, and the only thing that can be gone
        // is the region behind the door.
        let services = self.services.upgrade()?;
        let email = services.email.as_ref()?;
        let now = services.now.as_ref()?;
        let sender = text(sender)?;
        let subject = text(subject)?;
        let mail = lock(email).get_next(self.host.prim, &sender, &subject, now())?;
        Some(ServiceMail {
            time: mail.time.into_bytes(),
            sender: mail.sender.into_bytes(),
            subject: mail.subject.into_bytes(),
            message: mail.message.into_bytes(),
            num_left: mail.num_left,
        })
    }

    fn account_email(&self, id: Uuid) -> Option<Vec<u8>> {
        let services = self.services.upgrade()?;
        services.accounts.as_ref()?.email_of(id)
    }

    fn email_send(&self, request: &EmailSend) -> Option<&'static str> {
        // A region already gone answers the pin's missing module, as every reach
        // here does: the worker that calls this is a lane worker.
        let services = self.services.upgrade()?;
        let email = services.email.as_ref()?;
        let now = services.now.as_ref()?;
        let address = text(&request.address)?;
        let subject = text(&request.subject)?;
        let body = text(&request.body)?;
        let facts = &request.facts;
        // The pin reads two clocks and this door has one of them: `now` is
        // `Util.GetTimeStamp()`, a `Stopwatch` reading the throttles and the
        // queue expiry run on (`EmailModule.cs` 385), while a queued
        // inter-object mail's `time` text is `Util.UnixTimeSinceEpoch()`
        // (`Util.cs` 1143-1148, read at `EmailModule.cs` 549), the wall clock.
        // `RegionServices` supplies the first — Q370b installs it beside the
        // module — and the second is read here, as the pin reads its own wall
        // clock inside `SendEmail`. `docs/found/Q273a.md` records the gap this
        // closes; `docs/found/Q370b.md` records the two clocks' difference.
        let unix_time = i64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_secs())
                .unwrap_or_default(),
        )
        .unwrap_or_default();
        let local: BTreeSet<Uuid> = facts.local.iter().copied().collect();
        let stamp = now();
        // The module's own refusal under one of its caps reports on that cap's
        // limit id and sends nothing, which is the pin's `SendEmail` returning
        // after it logs the same refusal (`EmailModule.cs` 379-382,
        // 415-419, 421-425): neither is observable to a script beyond the
        // sleep its caller's `finally` carries, so the refusal reads as the
        // pin's `emailModule?.SendEmail` no-op and the error text goes with it.
        lock(email)
            .send(SendRequest {
                object_id: request.object_id,
                owner_id: request.owner_id,
                address: &address,
                subject: &subject,
                body: &body,
                name: &facts.name,
                position: &facts.position,
                region: &facts.region,
                present: facts.present,
                now: stamp,
                unix_time,
                local: &local,
            })
            .ok()
    }

    fn kv_has_store(&self) -> bool {
        self.services
            .upgrade()
            .and_then(|services| services.experience.as_ref().map(|client| client.enabled()))
            .unwrap_or(false)
    }

    fn kv_size(&self, experience: Uuid) -> Result<i64, KvDoorError> {
        let (client, runtime) = self.store()?;
        let size = runtime
            .block_on(client.get_size(experience))
            .map_err(|error| self.call_failed("size", error))?;
        Ok(i64::from(size))
    }

    fn kv_get(&self, experience: Uuid, key: &[u8]) -> Result<Option<Vec<u8>>, KvDoorError> {
        let (client, runtime) = self.store()?;
        // The wire text is the script's own: the pin's store reads .NET
        // strings, and the bytes that are not UTF-8 decode the way the pin's
        // boundary decodes them — one U+FFFD for what they cannot carry
        // (`key_value.rs`'s `sl_key_too_long` doc).
        let key = String::from_utf8_lossy(key).into_owned();
        let value = runtime
            .block_on(client.get_key_value(experience, &key))
            .map_err(|error| self.call_failed("read", error))?;
        Ok(value.map(|value| value.into_bytes()))
    }

    fn kv_create(&self, experience: Uuid, key: &[u8], value: &[u8]) -> Result<String, KvDoorError> {
        let (client, runtime) = self.store()?;
        let key = String::from_utf8_lossy(key).into_owned();
        let value = String::from_utf8_lossy(value).into_owned();
        runtime
            .block_on(client.create_key_value(experience, &key, &value))
            .map_err(|error| self.call_failed("create", error))
    }

    fn kv_update(
        &self,
        experience: Uuid,
        key: &[u8],
        value: &[u8],
        check: bool,
        original: &[u8],
    ) -> Result<String, KvDoorError> {
        let (client, runtime) = self.store()?;
        let key = String::from_utf8_lossy(key).into_owned();
        let value = String::from_utf8_lossy(value).into_owned();
        let original = String::from_utf8_lossy(original).into_owned();
        runtime
            .block_on(client.update_key_value(experience, &key, &value, check, &original))
            .map_err(|error| self.call_failed("update", error))
    }
}

impl ScriptServiceDoor {
    /// The region's store behind this door's call: the weak upgrade and the
    /// runtime handle together. The region gone — or the connector off or
    /// gone with it — answers [`KvDoorError::NoStore`], the abandoned-worker
    /// case the module doc names: the bodies fold it into the pin's
    /// storage-exception and `-1` answers (Q445), which is what the call does
    /// there anyway.
    ///
    /// The calls these hand out block: they run on the lane worker that made
    /// them, never on a runtime thread ([`ServiceDoor`]'s threading rule and
    /// D6), and the worker is a std thread the handle blocks on the same way
    /// `LaneSimulatorGrid`'s does (Q460).
    fn store(&self) -> Result<(ExperienceClient, tokio::runtime::Handle), KvDoorError> {
        let services = self.services.upgrade().ok_or(KvDoorError::NoStore)?;
        let experience = services
            .experience
            .as_ref()
            .filter(|client| client.enabled())
            .cloned()
            .ok_or(KvDoorError::NoStore)?;
        let runtime = services
            .experience_runtime
            .clone()
            .ok_or(KvDoorError::NoStore)?;
        Ok((experience, runtime))
    }

    /// A failed store call, logged as the pin's catch-all logs the throw it
    /// folds into `0,13` (`LSLSystemAPI.cs` 20552-20556 carries the call's
    /// name and the exception's text) and carried on to the bodies, which
    /// answer the code.
    fn call_failed(&self, call: &str, error: ExperienceClientError) -> KvDoorError {
        tracing::warn!("ferroan-region: [EXPERIENCE]: the key-value {call} call failed: {error}");
        KvDoorError::Call(error.to_string())
    }
}

/// The region's services behind one door per session.
///
/// The script thread holds one of these for the region and boxes a door per
/// session at the start. It holds the services weakly too, so a thread that
/// outlives the region — and a body a worker carried past it — keeps neither
/// alive.
pub struct ScriptServiceDoorSource {
    services: Weak<RegionServices>,
}

impl ScriptServiceDoorSource {
    /// The source over the region's services.
    pub fn new(services: &Arc<RegionServices>) -> Arc<Self> {
        Arc::new(Self {
            services: Arc::downgrade(services),
        })
    }
}

impl ServiceDoorSource for ScriptServiceDoorSource {
    fn door(&self, host: ServiceHost) -> Arc<dyn ServiceDoor> {
        Arc::new(ScriptServiceDoor {
            services: self.services.clone(),
            host,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::email::{Email, EmailConfig, EmailModule, QueueState};

    /// The configuration the Q332 fixtures drive the module with: an
    /// inter-object host of `lsl.secondlife.com`, which is the host that makes
    /// a queued mail object mail and not SMTP (`check_spec_name` false), and a
    /// queue and a timeout long enough for the cases below.
    fn config() -> EmailConfig {
        EmailConfig {
            enabled: true,
            host_name: "ferroan.invalid".to_owned(),
            inter_object_host: "lsl.secondlife.com".to_owned(),
            external_objects: false,
            smtp: false,
            owner_per_hour: 100,
            prim_per_hour: 100,
            smtp_per_day: 100,
            smtp_addr_per_hour: 100,
            smtp_addr_rate_per_hour: 100,
            max_email_size: 4096,
            max_queue: 50,
            queue_timeout: 3600.0,
            smtp_from: None,
            start: 1000.0,
        }
    }

    fn module() -> Arc<Mutex<EmailModule>> {
        Arc::new(Mutex::new(
            EmailModule::new(config()).expect("the config builds a module"),
        ))
    }

    fn clock(value: f64) -> Now {
        Arc::new(move || value)
    }

    fn prim(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn mail() -> Email {
        Email {
            time: "1700000000".to_owned(),
            sender: "sender@example.com".to_owned(),
            subject: "subj".to_owned(),
            message: "body".to_owned(),
            num_left: 2,
        }
    }

    fn host(object: Uuid) -> ServiceHost {
        ServiceHost {
            prim: object,
            owner: Uuid::from_u128(7),
            item: Uuid::from_u128(8),
        }
    }

    /// A region's services, its door over one session, and the module behind
    /// them.
    ///
    /// The fixture holds the services by `Arc` because that is what a region
    /// does: the door keeps only the weak handle, so a fixture that dropped its
    /// own would answer the missing module and every test would pass on the
    /// wrong path.
    struct Fixture {
        services: Arc<RegionServices>,
        door: Arc<dyn ServiceDoor>,
        /// The module the services hold, for a test that reads the queue back.
        module: Option<Arc<Mutex<EmailModule>>>,
    }

    impl Fixture {
        /// A region holding one email module with `count` mails queued for
        /// `object`, queued through the module's own `add_mailbox` and
        /// `insert_email`.
        fn queued(object: Uuid, count: usize) -> Self {
            let module = module();
            lock(&module)
                .add_mailbox(object)
                .expect("a fresh mailbox is inside the cap");
            for _ in 0..count {
                assert!(
                    lock(&module)
                        .insert_email(object, mail(), 1000.0)
                        .expect("the queue is inside the cap"),
                    "the mailbox took the mail"
                );
            }
            let services =
                Arc::new(RegionServices::new().with_email(Arc::clone(&module), clock(1000.0)));
            let door = ScriptServiceDoorSource::new(&services).door(host(object));
            Self {
                services,
                door,
                module: Some(module),
            }
        }

        /// The module this fixture queued through.
        fn queued_module(&self) -> Arc<Mutex<EmailModule>> {
            self.module
                .as_ref()
                .map(Arc::clone)
                .expect("a queued fixture carries its module")
        }
    }

    #[test]
    fn the_door_answers_the_mail_the_module_holds() {
        let object = prim(1);
        let fixture = Fixture::queued(object, 1);
        let answer = fixture
            .door
            .email_next(b"", b"")
            .expect("the queued mail is the pin's answer");
        assert_eq!(
            answer,
            ServiceMail {
                time: b"1700000000".to_vec(),
                sender: b"sender@example.com".to_vec(),
                subject: b"subj".to_vec(),
                message: b"body".to_vec(),
                // The module's own rule, `EmailModule.cs` 663-672: the mail that
                // was alone in the queue leaves the queue nulled and answers
                // numLeft 0, which is what the pin's event carries.
                num_left: 0,
            },
            "the five values the pin's email event carries, in its order"
        );
        assert_eq!(
            fixture.door.host(),
            host(object),
            "the door carries its session's host facts"
        );
        // The mail left the queue, as `GetNextEmail` removes it, and the last
        // one out leaves the pin's null queue.
        assert_eq!(
            lock(&fixture.queued_module()).queue(object),
            QueueState::Null,
            "the queue is the pin's null after the last mail"
        );
    }

    #[test]
    fn the_door_matches_the_sender_and_the_subject_the_module_was_given() {
        let object = prim(2);
        let fixture = Fixture::queued(object, 2);
        let module = fixture.queued_module();
        // The miss first: a matching call would take a mail and the assertion
        // after it would pass on a shorter queue instead of on the match.
        assert_eq!(
            fixture.door.email_next(b"other@example.com", b""),
            None,
            "a sender the queue does not hold is the module's lookup miss"
        );
        assert_eq!(
            lock(&module).queue(object),
            QueueState::Count(2),
            "the miss left both mails queued"
        );
        let matched = fixture
            .door
            .email_next(b"SENDER@EXAMPLE.COM", b"SUBJ")
            .expect("the module's own match is case-insensitive");
        assert_eq!(
            matched.num_left, 1,
            "the mail taken from a queue of two answers the one left"
        );
        assert_eq!(
            lock(&module).queue(object),
            QueueState::Count(1),
            "the match took one mail"
        );
        let last = fixture
            .door
            .email_next(b"", b"subj")
            .expect("an empty sender and subject match any mail");
        assert_eq!(last.num_left, 0, "the last mail out answers numLeft 0");
        assert_eq!(
            lock(&module).queue(object),
            QueueState::Null,
            "the last mail out nulls the queue, as the pin does"
        );
        assert_eq!(
            fixture.door.email_next(b"", b""),
            None,
            "an empty queue is the pin's null return"
        );
    }

    #[test]
    fn a_door_of_a_region_with_no_module_answers_none() {
        let services = Arc::new(RegionServices::new());
        assert!(!services.has_email(), "the region holds no email module");
        let door = ScriptServiceDoorSource::new(&services).door(host(prim(3)));
        assert_eq!(
            door.email_next(b"", b""),
            None,
            "the pin's missing-module return is no mail"
        );
    }

    #[test]
    fn a_door_of_a_region_gone_answers_none() {
        let object = prim(4);
        let fixture = Fixture::queued(object, 1);
        assert!(
            fixture.door.email_next(b"", b"").is_some(),
            "the mail is there"
        );
        // The region's own handle goes, and the door keeps only the weak one.
        let door = Arc::clone(&fixture.door);
        let weak = Arc::downgrade(&fixture.services);
        drop(fixture);
        assert!(weak.upgrade().is_none(), "the region is gone");
        assert_eq!(
            door.email_next(b"", b""),
            None,
            "an abandoned worker's door answers the missing module, and keeps \
             the module's state alive for nothing"
        );
    }

    #[test]
    fn text_that_is_not_utf8_matches_nothing() {
        let object = prim(5);
        let fixture = Fixture::queued(object, 1);
        assert_eq!(
            fixture.door.email_next(&[0xff, 0xfe], b""),
            None,
            "the bytes have no .NET-string counterpart, so the match misses"
        );
        assert_eq!(
            lock(&fixture.queued_module()).queue(object),
            QueueState::Count(1),
            "the miss left the mail queued, so the assertion above is the miss \
             and not a taken mail"
        );
    }

    #[test]
    fn the_account_lookup_answers_what_the_region_supplied() {
        struct Accounts;
        impl AccountEmails for Accounts {
            fn email_of(&self, id: Uuid) -> Option<Vec<u8>> {
                (id == prim(11)).then(|| b"owner@example.com".to_vec())
            }
        }
        let services = Arc::new(RegionServices::new().with_accounts(Arc::new(Accounts)));
        let door = ScriptServiceDoorSource::new(&services).door(host(prim(6)));
        assert_eq!(
            door.account_email(prim(11)).as_deref(),
            Some(&b"owner@example.com"[..]),
            "the account the lookup holds"
        );
        assert_eq!(door.account_email(prim(12)), None);
        // A region with no account service answers the pin's missing account.
        let bare =
            ScriptServiceDoorSource::new(&Arc::new(RegionServices::new())).door(ServiceHost::nil());
        assert_eq!(bare.account_email(prim(11)), None);
    }

    /// Q370's send half: the door's `email_send`, which the scripting crate's
    /// three bodies call and whose own tests run against a fake door. Driven here
    /// over the region's real module, so the weak upgrade, the module's clock
    /// reading, the three text decodes, the membership set and the `SendRequest`
    /// the door assembles are all executed and their result is read back out of
    /// the module's queue: `send_inter` builds the mail's text from the request's
    /// name, region and position (`object_body`, `EmailModule.cs` 552-554) and
    /// queues it to the address's local-part id only when the membership set the
    /// door built holds it.
    #[test]
    fn the_door_sends_the_facts_to_the_module_and_answers_no_module_with_nothing() {
        let object = prim(21);
        let owner = Uuid::from_u128(0x370_0004);
        // The recipient, whose id the address carries and whose mailbox the mail
        // is queued to.
        let to = Uuid::from_u128(0x370_0006);
        let address = format!("{to}@lsl.secondlife.com");
        let first_module = module();
        for mailbox in [object, to] {
            lock(&first_module)
                .add_mailbox(mailbox)
                .expect("a fresh mailbox is inside the cap");
        }
        let services =
            Arc::new(RegionServices::new().with_email(Arc::clone(&first_module), clock(1000.0)));
        let sender = ScriptServiceDoorSource::new(&services).door(host(object));
        let recipient = ScriptServiceDoorSource::new(&services).door(host(to));

        let refusal = sender.email_send(&send_request(object, owner, &address, true));
        assert_eq!(refusal, Some("queued"), "the module took the send");

        // Read back out of the recipient's queue, which is the only place the
        // facts the door assembled can be seen: the mail's text carries the
        // request's name, region and position, and its sender carries the object
        // id the door was given.
        let mail = recipient
            .email_next(b"", b"")
            .expect("the send queued a mail for the recipient");
        assert_eq!(mail.subject, b"subj".to_vec());
        assert_eq!(
            mail.message,
            b"Object-Name: Q370 prim\nRegion: Unit test region (256000, 256000)\nLocal-Position: (12, 40, 23)\n\nbody"
                .to_vec(),
            "object_body over the four texts the door passed on"
        );
        assert_eq!(
            mail.sender,
            format!("{object}@lsl.secondlife.com").into_bytes(),
            "the module builds the sender from the object id and its own host"
        );
        // The wall clock the door reads itself, because `RegionServices` supplies
        // no production path for it yet and Q370b supplies one: a plausible
        // unix-seconds reading, and not the module's `now`, which is 1000.
        let time: i64 = std::str::from_utf8(&mail.time)
            .expect("the time is text")
            .parse()
            .expect("and a number");
        assert!(
            time > 1_700_000_000 && time < 4_000_000_000,
            "the mail's time is the wall clock, {time}"
        );

        // The membership set is what decides it: the same send with the
        // recipient out of `local` is the pin's other-region send, which this
        // configuration switches off, and nothing is queued.
        let outside_module = module();
        for mailbox in [object, to] {
            lock(&outside_module)
                .add_mailbox(mailbox)
                .expect("a fresh mailbox is inside the cap");
        }
        let other_services =
            Arc::new(RegionServices::new().with_email(Arc::clone(&outside_module), clock(1000.0)));
        let other = ScriptServiceDoorSource::new(&other_services).door(host(object));
        assert_eq!(
            other.email_send(&send_request(object, owner, &address, false)),
            Some("externaloff"),
            "a recipient the region does not hold is not mailed when external              objects are off"
        );
        let other_recipient = ScriptServiceDoorSource::new(&other_services).door(host(to));
        assert_eq!(other_recipient.email_next(b"", b""), None);

        // A region with no module answers the pin's missing-module return and
        // sends nothing: `World.RequestModuleInterface<IEmailModule>()` null at
        // `LSLSystemAPI.cs` 15456 and the targeted form's `emailModule?.`.
        let bare =
            ScriptServiceDoorSource::new(&Arc::new(RegionServices::new())).door(host(object));
        assert_eq!(
            bare.email_send(&send_request(object, owner, &address, true)),
            None
        );
    }

    /// One `EmailSend` as the scripting crate's bodies build it, with the
    /// membership set holding the recipient when `held` and not when it does not.
    fn send_request(object: Uuid, owner: Uuid, address: &str, held: bool) -> EmailSend {
        let to = Uuid::from_u128(0x370_0006);
        EmailSend {
            object_id: object,
            owner_id: owner,
            address: address.as_bytes().to_vec(),
            subject: b"subj".to_vec(),
            body: b"body".to_vec(),
            facts: ferroan_scripting::PartFacts {
                name: "Q370 prim".to_owned(),
                position: "(12, 40, 23)".to_owned(),
                region: "Unit test region (256000, 256000)".to_owned(),
                present: true,
                local: if held { vec![object, to] } else { vec![object] },
                group_owner: owner,
                group_id: Uuid::nil(),
                root_creator: Uuid::from_u128(0x370_0005),
                item_present: true,
                item_creator: Uuid::from_u128(0x370_0005),
            },
        }
    }
}
