// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The P4.21a service door (Q273a) against the pin's recording.
//!
//! `fixtures/script-oracle/service-email.txt` is the pin's: one prim holding
//! three scripts, the driver making `llGetNextEmail("", "")` on a real Phlox
//! engine at the pin, and the pin posting the `email` object event to every
//! script of that prim whatever runs it (`LSLSystemAPI.cs` 15451-15481,
//! `PostObjectEvent` 15461-15470, `PhloxEngine.PostObjectEvent` 1968-2017 and
//! `DrainPrimLane` 2022-2058). The second section runs the same three scripts
//! with no email module on the scene, the pin's
//! `World.RequestModuleInterface<IEmailModule>()` null (15456-15457), which the
//! call answers by returning without posting.
//!
//! Each section is replayed here on the Ferroan engine through the production
//! door and nothing else: the region's `RegionServices` over the ported email
//! module (`email.rs`, Q332), boxed one per session by
//! `ScriptServiceDoorSource` and installed with `ScriptThread::set_service_source`
//! before the starts, exactly as a frame that opened an email module will. The
//! module holds the pin suite's own stand-in mail
//! (`CrossEngineEventsTests.cs` 50-53) — three of them, because the ported
//! module recomputes `numLeft` from what is left in the queue the way
//! `EmailModule.cs` 663-680 does, and three minus the one taken is the two the
//! pin's stand-in answers.
//!
//! Every said line must match the recording, and so must the arguments the
//! module was asked for, each script's event log, the driver's queue and the
//! state each script ended in. The recording's `arg` lines carry the CLR type
//! of each posted parameter beside its value; that half is the pin's own
//! readout and no say can tell it apart, so those lines and the two others a
//! script cannot observe are accounted for in [`NOT_REPLAYED`] with what pins
//! the same fact on this side, and
//! [`every_recorded_line_is_replayed_or_accounted_for`] fails when a recording
//! gains a line neither this file replays nor that table names.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use ferroan_region::{
    email::{Email, EmailConfig, EmailModule, QueueState},
    service_door::{Now, RegionServices, ScriptServiceDoorSource},
};
use ferroan_scripting::{
    CHANGED_REGION_START, EngineLayout, HeadOutcome, HostSay, RanEvent, RegionNote, RegionSink,
    ScriptThread, ServiceDoor, ServiceDoorSource, ServiceHost, ServiceMail, StartRouting,
};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The pin's fixed window that proves something did not happen
/// (`tools/region-trace-oracle` `Settle`: 200 ms).
const SETTLE: Duration = Duration::from_millis(200);

/// The clock the module's throttles and its queue expiry run on. The recording
/// reads no time-dependent value, so the reading is fixed and the queue's
/// hour-long timeout cannot expire inside a run.
const NOW: f64 = 1000.0;

/// The replay's own ids. None of them appears in the recording: the pin's
/// harness rezzes its three scripts into a prim of its own.
fn part_id() -> Uuid {
    Uuid::from_u128(0x0273_0000_0000_0000_0000_0000_0000_0001)
}
fn asset_id() -> Uuid {
    Uuid::from_u128(0x0273_0000_0000_0000_0000_0000_0000_0002)
}
fn item_id(n: u128) -> Uuid {
    Uuid::from_u128(0x0273_0000_0000_0000_0000_0000_0000_0010 + n)
}

/// The driver, the second script and the third, in the order the recording
/// names them.
const SCRIPTS: [&str; 3] = ["driver", "hearer", "silent"];

const RECORDING: &str = include_str!("../../../fixtures/script-oracle/service-email.txt");
const DIGEST: &str = include_str!("../../../fixtures/script-oracle/service-email.sha256");
const SOURCES: [&str; 3] = [
    include_str!("../../../fixtures/script-oracle/service-email-driver.lsl"),
    include_str!("../../../fixtures/script-oracle/service-email-hearer.lsl"),
    include_str!("../../../fixtures/script-oracle/service-email-silent.lsl"),
];

/// A recorded line: the section it belongs to — empty for the header lines —
/// and its text, in the recording's order.
struct Line {
    section: &'static str,
    text: String,
}

/// Every recorded line in the recording's order, header lines included.
fn lines() -> Vec<Line> {
    let mut out = Vec::new();
    let mut section = "";
    for text in RECORDING.lines() {
        if let Some(name) = text.strip_prefix("section ") {
            section = match name {
                "mail" => "mail",
                "no-module" => "no-module",
                other => panic!("the recording holds an unknown section: {other}"),
            };
        }
        out.push(Line {
            section,
            text: text.to_owned(),
        });
    }
    assert_eq!(
        section, "no-module",
        "the recording does not end in the no-module section"
    );
    out
}

/// The recorded lines of one section, header lines excluded.
fn section_lines(name: &str) -> Vec<String> {
    lines()
        .into_iter()
        .filter(|line| line.section == name)
        .map(|line| line.text)
        .collect()
}

/// The recorded lines this replay does not reproduce, each with the reason and
/// what pins the same fact on this side. A recording that gains a line none of
/// these prefixes names fails
/// [`every_recorded_line_is_replayed_or_accounted_for`].
const NOT_REPLAYED: &[(&str, &str)] = &[
    (
        "arg ",
        "the CLR type of a posted parameter is the pin's readout of the event \
         itself and no say can tell it apart: an `integer` parameter and a \
         `string` one both say `2`. What pins the same fact here is the wire \
         `push_email_args` unpacks — four length-prefixed texts and one \
         little-endian `i32` (executor.cpp 8558, executor.rs 1809-1837), which \
         `email_wire_fits` refuses at the boundary (executor.cpp 10448). The \
         value half is matched by the `said` lines.",
    ),
    (
        "detect ",
        "the pin posts `new DetectParams[0]` (LSLSystemAPI.cs 15470), and \
         Ferroan's posted queue attaches no detect record to any kind, the mail \
         included: `PostedQueue::push` builds every event with `PostedEvent::new` \
         (events.rs 477-489), which is the empty array. \
         `the_queue_carries_each_events_detect_array` (events.rs 611) is the \
         readout that an event posted without one carries it empty. Nothing on \
         this side counts the records of a posted event, so there is no number \
         for this replay to compare.",
    ),
    (
        "sends ",
        "the pin's stand-in counts its `SendEmail` calls and this row's script \
         makes none. The service door's trait carries no send call at all — \
         `ServiceDoor` has `host`, `email_next` and `account_email` — so there \
         is no path by which a replay of this row could send. Q370 wires the \
         sends over the door and records their own count.",
    ),
];

/// Whether a recorded line is accounted for by [`NOT_REPLAYED`], with the
/// reason.
fn not_replayed(text: &str) -> Option<&'static str> {
    NOT_REPLAYED
        .iter()
        .find(|(prefix, _)| text.starts_with(prefix))
        .map(|(_, reason)| *reason)
}

/// What one recorded line asks the replay for.
enum Fact {
    /// The section the line opens, which must be the one being compared.
    Section(&'static str),
    /// The script's said lines, compared as a whole against the recording's.
    Says(usize),
    /// How many events the prim was posted.
    Posted(usize),
    /// How many times the door was asked.
    AskedCount(usize),
    /// The part every ask named.
    AskedObject,
    /// The sender every ask carried.
    AskedSender(Vec<u8>),
    /// The subject every ask carried.
    AskedSubject(Vec<u8>),
    /// One script's event log.
    Log(usize, String),
    /// One script's posted queue.
    Queue(usize, usize),
    /// The state each script ended in.
    States(Vec<String>),
    /// A line [`NOT_REPLAYED`] accounts for.
    Accounted,
    /// A line this replay has no answer for, which fails the test.
    Other,
}

/// Which script a recorded line names.
fn script_of(rest: &str, line: &str) -> usize {
    SCRIPTS
        .iter()
        .position(|name| rest.starts_with(&format!("{name} ")))
        .unwrap_or_else(|| panic!("a recorded line names no script: {line}"))
}

fn fact(line: &str) -> Fact {
    if not_replayed(line).is_some() {
        return Fact::Accounted;
    }
    if let Some(name) = line.strip_prefix("section ") {
        return match name {
            "mail" => Fact::Section("mail"),
            "no-module" => Fact::Section("no-module"),
            _ => Fact::Other,
        };
    }
    if let Some(rest) = line.strip_prefix("said ") {
        return Fact::Says(script_of(rest, line));
    }
    if let Some(value) = line.strip_prefix("asked ") {
        return Fact::AskedCount(number(value, line));
    }
    if line == "asked-object prim" {
        return Fact::AskedObject;
    }
    if let Some(value) = line.strip_prefix("asked-sender ") {
        return Fact::AskedSender(recorded_text(value));
    }
    if let Some(value) = line.strip_prefix("asked-subject ") {
        return Fact::AskedSubject(recorded_text(value));
    }
    for (index, name) in SCRIPTS.iter().enumerate() {
        if let Some(value) = line.strip_prefix(&format!("{name} log ")) {
            return Fact::Log(index, value.to_owned());
        }
        if let Some(value) = line.strip_prefix(&format!("{name} queue ")) {
            return Fact::Queue(index, number(value, line));
        }
    }
    if let Some(value) = line.strip_prefix("states ") {
        return Fact::States(value.split(' ').map(str::to_owned).collect());
    }
    if let Some(value) = line.strip_prefix("posted ") {
        return Fact::Posted(number(value, line));
    }
    Fact::Other
}

/// A recorded count, which is a number or the recording is malformed.
fn number(value: &str, line: &str) -> usize {
    value
        .parse()
        .unwrap_or_else(|_| panic!("a recorded count is not a number: {line}"))
}

/// A recorded text as the bytes it stands for: `(empty)` is the tool's spelling
/// of the empty string (`TextOf`, ServiceEmail.cs 449-450) and anything else is
/// its hex, so an empty argument is visibly empty and a non-empty one is never
/// mistaken for its own spelling.
fn recorded_text(text: &str) -> Vec<u8> {
    if text == "(empty)" {
        return Vec::new();
    }
    assert!(
        text.len().is_multiple_of(2),
        "a recorded text has an odd length: {text}"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|_| panic!("a recorded text is not hex: {text}"))
        })
        .collect()
}

/// What one script's replay read: what it said, whether the start's drive
/// parked in the lane, the events its drives ran to completion, the outcome of
/// the posted event its last drive was handed, and the two engine read-backs
/// the recording holds.
struct Script {
    says: Vec<String>,
    parked: bool,
    ran: Vec<RanEvent>,
    head: HeadOutcome,
    queue: usize,
    state: String,
}

/// One section's replay: the three scripts of the prim, every argument the door
/// was asked for, and the module the region held.
struct Run {
    scripts: [Script; 3],
    asked: Vec<Ask>,
    module: Option<Arc<Mutex<EmailModule>>>,
}

/// The module's configuration: the Q332 fixtures' own, with an inter-object
/// host that makes a queued mail object mail and not SMTP.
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
        start: NOW,
    }
}

/// The pin suite's stand-in mail (`CrossEngineEventsTests.cs` 50-53): the five
/// values the recording's `arg` lines and both `said` email lines carry.
fn mail() -> Email {
    Email {
        time: "1700000000".to_owned(),
        sender: "sender@example.com".to_owned(),
        subject: "subj".to_owned(),
        message: "body".to_owned(),
        num_left: 2,
    }
}

/// A region holding `count` of the stand-in mails queued for the prim.
///
/// Three and not two: the ported module recomputes `numLeft` from what is left
/// in the queue (`EmailModule.cs` 663-680), so the mail that answers is the one
/// whose queue holds two others, and two is what the pin's stand-in answers.
fn seeded(count: usize) -> Arc<Mutex<EmailModule>> {
    let module = Arc::new(Mutex::new(
        EmailModule::new(config()).expect("the config builds"),
    ));
    {
        let mut module = module.lock().expect("the module is not poisoned");
        module
            .add_mailbox(part_id())
            .expect("a fresh mailbox is inside the cap");
        for _ in 0..count {
            assert!(
                module
                    .insert_email(part_id(), mail(), NOW)
                    .expect("the queue is inside the cap"),
                "the mailbox took the mail"
            );
        }
    }
    module
}

/// One argument tuple the recording holds: the part the module was asked for and
/// the two filters it was given.
type Ask = (Uuid, Vec<u8>, Vec<u8>);

/// Every ask a run's doors recorded, in call order.
type Asks = Arc<Mutex<Vec<Ask>>>;

/// A door that records what it was asked for and answers through the region's
/// own door.
///
/// The recording holds the arguments `GetNextEmail` was asked for, and the only
/// seam at which this side can read them is the one the region hands the thread.
/// The wrapper delegates every call, so the production door, the region's
/// services and the ported module all still run.
struct CountingDoor {
    inner: Arc<dyn ServiceDoor>,
    asked: Asks,
}

impl ServiceDoor for CountingDoor {
    fn host(&self) -> ServiceHost {
        self.inner.host()
    }

    fn email_next(&self, sender: &[u8], subject: &[u8]) -> Option<ServiceMail> {
        let prim = self.inner.host().prim;
        self.asked
            .lock()
            .expect("the ask list is not poisoned")
            .push((prim, sender.to_vec(), subject.to_vec()));
        self.inner.email_next(sender, subject)
    }

    fn account_email(&self, id: Uuid) -> Option<Vec<u8>> {
        self.inner.account_email(id)
    }

    fn email_send(&self, request: &ferroan_scripting::EmailSend) -> Option<&'static str> {
        self.inner.email_send(request)
    }
}

/// The region's door source behind one recording door per session.
struct CountingSource {
    inner: Arc<ScriptServiceDoorSource>,
    asked: Asks,
}

impl ServiceDoorSource for CountingSource {
    fn door(&self, host: ServiceHost) -> Arc<dyn ServiceDoor> {
        Arc::new(CountingDoor {
            inner: self.inner.door(host),
            asked: Arc::clone(&self.asked),
        })
    }
}

/// A sink that hands every note to the test.
fn channel_sink() -> (RegionSink, mpsc::Receiver<RegionNote>) {
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    (sink, rx)
}

/// One session's notes, split into its says and the events its drives ran. The
/// says arrive before the pin's settle window closes and nothing else may; a
/// `Ran` note inside that window is this side's own trace and not something
/// arriving (P4.6). Q245's `Ran` note carries `(event, ran)` pairs and this
/// test collects the events: its drop model is the drive's own `HeadOutcome`
/// (the handlerless script's mail), and a dropped head is never a negative ran
/// code, so every completion these drives hand over ran.
fn collect(notes: &mpsc::Receiver<RegionNote>, count: usize) -> (Vec<HostSay>, Vec<RanEvent>) {
    let mut says = Vec::new();
    let mut ran = Vec::new();
    while says.len() < count {
        match notes.recv_timeout(WAIT) {
            Ok(RegionNote::Says(more)) => says.extend(more),
            Ok(RegionNote::Ran(more)) => ran.extend(more.into_iter().map(|(event, _ran)| event)),
            Ok(RegionNote::Fault(fault)) => panic!("the session faulted: {fault}"),
            Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
            Err(error) => panic!("only {} says arrived: {error}", says.len()),
        }
    }
    loop {
        match notes.recv_timeout(SETTLE) {
            Ok(RegionNote::Ran(more)) => ran.extend(more.into_iter().map(|(event, _ran)| event)),
            Ok(note) => panic!("a note arrived inside the settle window: {note:?}"),
            Err(_) => break,
        }
    }
    (says, ran)
}

/// The recording's `said` lines of one section, per script, in the recording's
/// order: the harness's say list carries no item id, so the tool records and
/// asserts each script's lines separately (ServiceEmail.cs 42-45). The text
/// after `said ` is the script's own line, the script's name included.
fn recorded_says(lines: &[String]) -> [Vec<String>; 3] {
    let mut out: [Vec<String>; 3] = Default::default();
    for line in lines {
        let Some(rest) = line.strip_prefix("said ") else {
            continue;
        };
        out[script_of(rest, line)].push(rest.to_owned());
    }
    out
}

/// How many events the prim was posted, as the recording counts them: every
/// script whose log ran one, beside the script whose last drive was handed one
/// and dropped it. The pin counts what `DrainPrimLane` posted to every item of
/// the part (`PhloxEngine.cs` 2022-2058) and no single place on this side holds
/// that number, so the count is the three sessions' own readouts added up. A
/// dropped head is the mail dropped and not some other event: the script with no
/// handler has the mail as its only posted event.
fn posted_count(run: &Run) -> usize {
    run.scripts
        .iter()
        .filter(|script| script.ran.contains(&RanEvent::Email))
        .count()
        + run
            .scripts
            .iter()
            .filter(|script| script.head == HeadOutcome::Dropped)
            .count()
}

/// How many `said` lines the recording holds per script.
fn said_counts(lines: &[String]) -> [usize; 3] {
    let mut counts = [0usize; 3];
    for line in lines {
        if let Some(rest) = line.strip_prefix("said ") {
            counts[script_of(rest, line)] += 1;
        }
    }
    counts
}

/// One script's event log as the tap spells it: every event that ran to
/// completion, then the mail dropped when a drive's last posted event found no
/// handler. The pin's scheduler completes an event with no handler as a drop
/// (`PhloxExecutionScheduler.cs` 1811); on this side the drop is the drive's own
/// [`HeadOutcome`], and the script with no handler has the mail as its only
/// posted event, so a dropped head is that mail dropped.
fn log_of(script: &Script) -> String {
    let mut parts: Vec<String> = script
        .ran
        .iter()
        .map(|event| format!("{event} ran"))
        .collect();
    if script.head == HeadOutcome::Dropped {
        parts.push(format!("{} dropped", RanEvent::Email));
    }
    parts.join(",")
}

/// One section's replay: the three scripts of one prim started through the
/// worker entry the production frame uses, over the region's services.
///
/// `with_module` is the recording's own module line: the `mail` section
/// registered the pin suite's stand-in and the `no-module` section did not. The
/// two scripts that make no call start and run to their end before the driver,
/// as the recording's own run rezzes them (`RezThree`), so the post the driver's
/// call raises reaches all three.
fn replay(with_module: bool, said: [usize; 3]) -> Run {
    let module = if with_module { Some(seeded(3)) } else { None };
    let services = match &module {
        Some(module) => Arc::new(RegionServices::new().with_email(Arc::clone(module), clock())),
        None => Arc::new(RegionServices::new()),
    };
    let asked = Arc::new(Mutex::new(Vec::new()));
    let source = Arc::new(CountingSource {
        inner: ScriptServiceDoorSource::new(&services),
        asked: Arc::clone(&asked),
    });

    let mut thread = ScriptThread::start().expect("the script thread starts");
    thread
        .set_service_source(source)
        .expect("the region's services are installed");

    // The routing the region's `decide` hands the thread for a fresh start. All
    // three items belong to the one part, which is what makes the pin's
    // prim-wide post reach all three and what `post_prim_email` resolves the
    // prim from.
    let routing = || StartRouting {
        object: part_id(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    };

    // The two scripts that make no call are started and run to their end first
    // and the driver last, the recording's own ordering (`RezThree` in
    // ServiceEmail.cs). The driver's call is answered by a lane worker and the
    // prim-wide post reaches the sessions the script thread holds when the answer
    // lands, so a session started after it is never posted; the pin's post cannot
    // reach a script that has not started either, which is why its own suite
    // starts the two and waits for them before it fires the command
    // (`CrossEngineEventsTests.cs` `WaitStarted`, 62-64).
    const ORDER: [usize; 3] = [1, 2, 0];

    let mut order = Vec::new();
    let mut items = Vec::new();
    let mut channels = Vec::new();
    let mut parked = Vec::new();
    for index in ORDER {
        let item = item_id(index as u128);
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item,
                asset_id(),
                SOURCES[index].as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                routing(),
                None,
            )
            .unwrap_or_else(|error| panic!("the {} start was refused: {error}", SCRIPTS[index]));
        if index != 0 {
            settled(&thread, item, index);
        }
        order.push(index);
        items.push(item);
        channels.push(notes);
        parked.push(start.lane_parked);
    }

    let mut slots: [Option<Script>; 3] = [None, None, None];
    for position in 0..order.len() {
        let index = order[position];
        let (says, ran) = collect(&channels[position], said[index]);
        settled(&thread, items[position], index);
        let start = thread
            .region_state(items[position])
            .expect("the held state reads")
            .expect("the session is held");
        let read = thread
            .session_state(items[position])
            .expect("the session state reads")
            .expect("the session is held");
        slots[index] = Some(Script {
            says: says
                .iter()
                .map(|say| {
                    assert_eq!(say.channel, 0, "the script said off channel 0");
                    String::from_utf8(say.message.clone()).expect("the say is text")
                })
                .collect(),
            parked: parked[position],
            ran,
            head: start.head_outcome,
            queue: read.queue.len(),
            state: read.runstate.name().to_owned(),
        });
    }
    thread.stop().expect("the thread stops");

    Run {
        scripts: [
            slots[0].take().expect("the driver was replayed"),
            slots[1].take().expect("the hearer was replayed"),
            slots[2].take().expect("the silent was replayed"),
        ],
        asked: asked.lock().expect("the ask list is not poisoned").clone(),
        module,
    }
}

/// Wait for one session's start sequence to run to its end, as the pin's pump
/// does before it rezzes the next script.
fn settled(thread: &ScriptThread, item: Uuid, index: usize) {
    let until = Instant::now() + WAIT;
    loop {
        let state = thread
            .region_state(item)
            .expect("the held state reads")
            .expect("the session is held");
        if state.finished {
            return;
        }
        assert!(
            Instant::now() < until,
            "the {} session never finished",
            SCRIPTS[index]
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The module's clock: fixed, so nothing in a run is time-dependent.
fn clock() -> Now {
    Arc::new(move || NOW)
}

/// One section's replay against its recording: every line the replay handles
/// must match, and a line it does not handle fails here.
fn compare(section: &str, run: &Run) {
    let lines = section_lines(section);
    let says = recorded_says(&lines);
    for line in &lines {
        match fact(line) {
            Fact::Accounted => {}
            Fact::Section(name) => assert_eq!(
                name, section,
                "a line of another section is inside this one"
            ),
            Fact::Says(index) => assert_eq!(
                run.scripts[index].says, says[index],
                "the {} script said different lines than the pin",
                SCRIPTS[index]
            ),
            Fact::AskedCount(want) => assert_eq!(
                run.asked.len(),
                want,
                "the door was asked {} times, not {}",
                run.asked.len(),
                want
            ),
            Fact::AskedObject => {
                assert!(
                    !run.asked.is_empty(),
                    "the recording holds an ask the replay never made"
                );
                for (prim, _, _) in &run.asked {
                    assert_eq!(
                        *prim,
                        part_id(),
                        "the module was asked for a part that is not the prim"
                    );
                }
            }
            Fact::AskedSender(want) => {
                for (_, sender, _) in &run.asked {
                    assert_eq!(sender, &want, "the door was asked for a different sender");
                }
            }
            Fact::AskedSubject(want) => {
                for (_, _, subject) in &run.asked {
                    assert_eq!(subject, &want, "the door was asked for a different subject");
                }
            }
            Fact::Log(index, want) => assert_eq!(
                log_of(&run.scripts[index]),
                want,
                "the {} script's event log differs",
                SCRIPTS[index]
            ),
            Fact::Queue(index, want) => assert_eq!(
                run.scripts[index].queue, want,
                "the {} script's posted queue holds a different count",
                SCRIPTS[index]
            ),
            Fact::States(want) => {
                let got: Vec<String> = run
                    .scripts
                    .iter()
                    .map(|script| script.state.clone())
                    .collect();
                assert_eq!(got, want, "the scripts ended in different states");
            }
            Fact::Posted(want) => assert_eq!(
                posted_count(run),
                want,
                "the prim was posted a different number of events"
            ),
            Fact::Other => panic!(
                "the {} recording holds a line this replay does not handle: {}",
                section, line
            ),
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The recording is the pin's, it is of the Phlox engine, it is of these three
/// scripts, and the set's own digest covers it.
#[test]
fn the_recording_is_the_pins_and_of_these_scripts() {
    assert_eq!(
        sha256_hex(RECORDING.as_bytes()),
        DIGEST.trim(),
        "service-email.txt does not match its service-email.sha256"
    );
    let header: Vec<String> = lines()
        .into_iter()
        .filter(|line| line.section.is_empty())
        .map(|line| line.text)
        .collect();
    assert_eq!(
        header.len(),
        5,
        "the header holds the pin, the engine and the three script hashes"
    );
    assert_eq!(
        header[0],
        format!("pin {PIN}"),
        "the recording is not of this pin"
    );
    assert_eq!(
        header[1], "engine InWorldz.Phlox",
        "the recording is not of the Phlox engine"
    );
    for index in 0..SCRIPTS.len() {
        assert_eq!(
            header[2 + index],
            format!(
                "script {} {}",
                SCRIPTS[index],
                sha256_hex(SOURCES[index].as_bytes())
            ),
            "the {} script hash is not the recording's",
            SCRIPTS[index]
        );
    }
}

/// The `mail` section: the worked yielding call, the prim-wide post, the five
/// parameters, the script with no handler and the state each ended in.
#[test]
fn the_mail_section_matches_the_pin() {
    let lines = section_lines("mail");
    let run = replay(true, said_counts(&lines));
    compare("mail", &run);

    // The call is the yielding one the row's proof is of: the pin's
    // `Shim_llGetNextEmail` wraps the body in `RunAsync`
    // (`SyscallShim.cs` 2345-2357) and Ferroan registers the same call as a lane
    // call (D240), so the driver's start parks in the lane and the two that make
    // no call do not.
    assert!(
        run.scripts[0].parked,
        "the driver's start did not park in the lane"
    );
    assert!(
        !run.scripts[1].parked && !run.scripts[2].parked,
        "a script that makes no call parked"
    );

    // The production module really answered: three queued, the one that matched
    // taken, two left in the queue. A door that made up the mail would leave
    // three.
    let module = run.module.expect("the mail section held a module");
    assert_eq!(
        module
            .lock()
            .expect("the module is not poisoned")
            .queue(part_id()),
        QueueState::Count(2),
        "the ported module's queue is not the one the call took a mail from"
    );
    // The script with no handler had its event dropped rather than run, which is
    // the pin's `FindEventHandler` null (PhloxExecutionScheduler.cs 1811).
    assert_eq!(
        run.scripts[2].head,
        HeadOutcome::Dropped,
        "the script with no email handler did not drop the posted mail"
    );
    assert!(
        run.scripts[0].ran.contains(&RanEvent::Email)
            && run.scripts[1].ran.contains(&RanEvent::Email),
        "a script that declares email did not run it"
    );
}

/// The `no-module` section: the pin's
/// `World.RequestModuleInterface<IEmailModule>()` null
/// (`LSLSystemAPI.cs` 15456-15457), which the call answers by returning without
/// posting. The driver still gets past the call and says its line.
#[test]
fn the_no_module_section_matches_the_pin() {
    let lines = section_lines("no-module");
    let run = replay(false, said_counts(&lines));
    compare("no-module", &run);

    assert!(
        run.module.is_none(),
        "the section's region held an email module"
    );
    // The call still parks with no module on the scene: the lane owns the
    // session whether or not the region holds the module the body reads, which
    // is the pin's `RunAsync` parking the script before its body runs
    // (`SyscallShim.cs` 2345-2357, `RunAsync` 1086-1104).
    assert!(
        run.scripts[0].parked,
        "the driver's start did not park with no module on the scene"
    );
    // The door was still asked — the lane body runs whether or not the region
    // holds a module — and the region's own services answered the missing
    // module, which is the pin's return without a post.
    assert_eq!(run.asked.len(), 1, "the door was not asked once");
    for (index, script) in run.scripts.iter().enumerate() {
        assert_eq!(
            script.head,
            HeadOutcome::Stays,
            "the module-less prim posted an event to {}",
            SCRIPTS[index]
        );
        assert!(
            !script.ran.contains(&RanEvent::Email),
            "the module-less prim ran an email event on {}",
            SCRIPTS[index]
        );
    }
}

/// Every recorded line is either replayed by [`compare`] or accounted for by
/// [`NOT_REPLAYED`], and every reason names a prefix the recording really holds,
/// so a recording that drops one of them fails rather than keeping a stale
/// reason.
#[test]
fn every_recorded_line_is_replayed_or_accounted_for() {
    let all = lines();
    for (prefix, reason) in NOT_REPLAYED {
        assert!(
            !reason.is_empty(),
            "the {prefix} lines are accounted for with no reason"
        );
        assert!(
            all.iter().any(|line| line.text.starts_with(prefix)),
            "the recording holds no {prefix} line, so that reason is stale"
        );
    }
    for line in all.iter().filter(|line| !line.section.is_empty()) {
        assert!(
            !matches!(fact(&line.text), Fact::Other),
            "the {} recording holds a line this replay does not handle: {}",
            line.section,
            line.text
        );
    }
}
