// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q375 (P4.F3.11) the notecard reads on the frame: the six scene-call
//! handlers, the fetch queue and the answer fan-out, driven through the real
//! path — a real region start on the frame's script thread, the script's own
//! call riding `Request::ScriptScene` into the frame's handler (D39), the
//! fetch job out to [`TerrainFrame::notecard_inbox`], and the answer back
//! through [`TerrainFrame::notecard_fetched`] to the dataserver the pin's
//! `PostDataserverToPrim` would post (`PhloxEngine.cs` 2137-2163 at Pin10).
//!
//! The recording's own comparison is the oracle set beside
//! `fixtures/script-oracle/notecard.txt`; this replay proves the wiring a
//! one-sided recording cannot reach: the job's contents (the asset, the
//! asker, the read and the name the call resolved), the key's round trip
//! (the call answers the query as its canonical text and the event carries
//! it compact — the script's own `query_id == gQuery` compare is the proof),
//! the fan-out to every script of the asker's prim, the miss and fetch-
//! failure shouts, the fetch queue's closed-queue and full-queue shapes, and
//! the pauses the pin's sleep helpers leave (the SL hundred, the halcyon
//! twenty-five and the cached one). And the recording's own values are not
//! only guarded structurally: the fixture-match replays at the foot of this
//! file run the recording's scripts against the frame and compare the
//! recorded wakes, cache flags and verdict says for the sections the third
//! review round named — the cap's cut, the embedded card, the halcyon count
//! pauses and the negative-line and past-end answers. The fetch itself — the HTTP the region's notecard worker
//! runs — is `crates/ferroan-region/src/notecard_drive.rs`'s, tested there
//! against a stub asset service; this side hands the worker's answer in.
//!
//! Every assertion is against the pin's lines: `AnswerNotecardRead`
//! (`LSLSystemAPI.cs` 406-442), the six bodies (5792-5843, 6324-6380),
//! `PostDataserverEvent` (19538-19546) and `PostDataserverToPrim`
//! (`PhloxEngine.cs` 2137-2163).

use super::*;
use crate::notecard::{ASSET_TYPE_NOTECARD, Card};
use ferroan_scripting::{DEBUG_CHANNEL, POST_DATASERVER_BYTES, RegionNote, RunState, SessionState};
use std::time::{Duration, Instant};

/// The frozen clock's base, nonzero as the timer replay's is, so every wake
/// is an offset from it and proves itself.
const T0: u64 = 5_000;

/// How long a replay waits for a say the frame owes it: the fetch answer
/// travels the frame's request loop and the script thread's command queue,
/// and a loaded host stretches both. `pub(super)` because Q376's frame-level
/// replays share the wait.
pub(super) const NC_WAIT: Duration = Duration::from_secs(30);

/// The pacing of the wait loops: a pump every two milliseconds.
pub(super) const NC_TICK: Duration = Duration::from_millis(2);

/// The row's uuids: the root and child prims, the script items, and the two
/// notecard assets, in the Q375 numbering.
const NC_ROOT_UUID: u128 = 0x375_0001;
const NC_CHILD_UUID: u128 = 0x375_0002;
const NC_ITEM_MAIN: u128 = 0x375_0011;
const NC_ITEM_SECOND: u128 = 0x375_0012;
const NC_ITEM_EMOJI: u128 = 0x375_0013;
const NC_ITEM_PUA: u128 = 0x375_0014;
const NC_ITEM_LINK: u128 = 0x375_0021;
const NC_ITEM_CARD: u128 = 0x375_0041;
const NC_ASSET_CARD: u128 = 0x375_0031;
const NC_ASSET_CHILD_CARD: u128 = 0x375_0032;

/// The card every read of this row answers from: two lines, the first the
/// segment and line cases cut.
const CARD_TEXT: &str = "line one\nline two";

/// The reader: one line of `card`, the key reported as the call answers it
/// and the event's query compared against it — the compare is the key's
/// round trip (the call's canonical text and the event's compact key intern
/// to the one key, as Q443's send answer and the dataserver push agree).
const SCRIPT_LINE: &[u8] = br#"key gQuery;
default {
    state_entry() {
        gQuery = llGetNotecardLine("card", 0);
        if (gQuery != NULL_KEY) { llSay(0, "asked " + (string)gQuery); }
        else { llSay(0, "asked-false"); }
    }
    dataserver(key query_id, string data) {
        if (query_id == gQuery) { llSay(0, "line: " + data); }
        else { llSay(0, "wrong-key"); }
    }
}"#;

/// The count reader: the line count of `card`, the key unreported.
const SCRIPT_COUNT: &[u8] = br#"default {
    state_entry() {
        key q = llGetNumberOfNotecardLines("card");
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
    dataserver(key query_id, string data) { llSay(0, "count: " + data); }
}"#;

/// The miss reader: a name the prim holds no notecard under.
const SCRIPT_MISS: &[u8] = br#"default {
    state_entry() {
        key q = llGetNotecardLine("nope", 0);
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
}"#;

/// The count miss reader: the same name through the count call.
const SCRIPT_COUNT_MISS: &[u8] = br#"default {
    state_entry() {
        key q = llGetNumberOfNotecardLines("nope");
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
}"#;

/// The second script of the fan-out prim: hears every answer of its prim and
/// says what it heard, its own entry line proving it was held.
const SCRIPT_SECOND: &[u8] = br#"default {
    state_entry() { llSay(0, "second-entered"); }
    dataserver(key query_id, string data) { llSay(0, "second-heard: " + data); }
}"#;

/// The astral-named script of the fan-out order test: the same shape as the
/// second script's, its own entry line and its own heard line.
const SCRIPT_EMOJI: &[u8] = br#"default {
    state_entry() { llSay(0, "emoji-entered"); }
    dataserver(key query_id, string data) { llSay(0, "emoji-heard: " + data); }
}"#;

/// The private-use-named script of the fan-out order test: the same shape.
const SCRIPT_PUA: &[u8] = br#"default {
    state_entry() { llSay(0, "private-entered"); }
    dataserver(key query_id, string data) { llSay(0, "private-heard: " + data); }
}"#;

/// The link reader on the root: the child's card through `LINK_SET`, the
/// answer expected on the asker's own prim.
const SCRIPT_LINK: &[u8] = br#"default {
    state_entry() {
        key q = iwGetLinkNotecardLine(-1, "card", 0);
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
    dataserver(key query_id, string data) { llSay(0, "line: " + data); }
}"#;

/// The link segment reader on the root: the child's card through `LINK_SET`,
/// line 0 from offset 2, three units — `ne ` of `line one` — the answer
/// expected on the asker's own prim.
const SCRIPT_LINK_SEGMENT: &[u8] = br#"default {
    state_entry() {
        key q = iwGetLinkNotecardSegment(-1, "card", 0, 2, 3);
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
    dataserver(key query_id, string data) { llSay(0, "seg: [" + data + "]"); }
}"#;

/// The link segment miss reader: link 99 names no prim of the linkset and
/// the name names no notecard — the no-pause gate's miss (6378).
const SCRIPT_LINK_SEGMENT_MISS: &[u8] = br#"default {
    state_entry() {
        key q = iwGetLinkNotecardSegment(99, "nope", 0, 2, 3);
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
}"#;

/// The link count reader on the root: the child's card through `LINK_SET`.
const SCRIPT_LINK_COUNT: &[u8] = br#"default {
    state_entry() {
        key q = iwGetLinkNumberOfNotecardLines(-1, "card");
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
    dataserver(key query_id, string data) { llSay(0, "count: " + data); }
}"#;

/// The link count miss reader: a name the one-prim linkset holds no notecard
/// under — the `Take(2).Count() == 1` gate's hundred (6339).
const SCRIPT_LINK_COUNT_MISS: &[u8] = br#"default {
    state_entry() {
        key q = iwGetLinkNumberOfNotecardLines(-1, "nope");
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
}"#;

/// The segment reader: `card`'s line 0 from offset 2, three units long —
/// `ne ` of `line one`.
const SCRIPT_SEGMENT: &[u8] = br#"default {
    state_entry() {
        key q = iwGetNotecardSegment("card", 0, 2, 3);
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
    dataserver(key query_id, string data) { llSay(0, "seg: [" + data + "]"); }
}"#;

/// The over-cap segment reader: a segment of `card`'s line 0 naming more
/// units than the line carries, so the answer is the whole line — the test
/// hands in a card whose line runs past the dataserver post cap.
const SCRIPT_SEGMENT_BIG: &[u8] = br#"default {
    state_entry() {
        key q = iwGetNotecardSegment("card", 0, 0, 2000000);
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
    dataserver(key query_id, string data) { llSay(0, "seg-heard: " + data); }
}"#;

/// The empty-name reader: the segment call's silent gate (5833) — NULL_KEY
/// inside the call, with no shout and no pause.
const SCRIPT_EMPTY: &[u8] = br#"default {
    state_entry() {
        key q = iwGetNotecardSegment("", 0, 0, 10);
        if (q != NULL_KEY) { llSay(0, "asked"); }
        else { llSay(0, "asked-false"); }
    }
}"#;

/// The cache reader: the first read in the start, the second from a timer
/// half a second later — after the test has answered the first fetch, so
/// the second reads the cache the pin's `TryGet` would.
const SCRIPT_TIMER: &[u8] = br#"key gQuery;
default {
    state_entry() {
        llSetTimerEvent(0.5);
        gQuery = llGetNotecardLine("card", 0);
        llSay(0, "first-asked " + (string)(gQuery != NULL_KEY));
    }
    timer() {
        key q = llGetNotecardLine("card", 0);
        llSay(0, "second-asked " + (string)(q != NULL_KEY));
    }
    dataserver(key query_id, string data) {
        if (query_id == gQuery) { llSay(0, "line: " + data); }
        else { llSay(0, "second-line: " + data); }
    }
}"#;

/// The region ini every replay opens on: Jolt as the shipped default, the
/// viewer cache off as the other frame replays carry it, and whatever the
/// section adds. `pub(super)` because Q376's frame-level replays open on it.
///
/// The base carries `[InWorldz.Phlox] ChatThrottle = false`, the workspace's
/// shared test reading (`crate::frame::default_jolt_config`), and the reason is
/// Q275's pause: a `llSay` under the switch parks the script that said it, and
/// these replays drive a `state_entry` that speaks and then waits on a notecard
/// fetch, so a park costs them the answer they are about. The recordings' own
/// harness ran the switch off too — `notecard.txt` and `notecard-sync.txt`
/// carry `config ChatThrottle false` on every section, which [`fixture_config`]
/// writes back into the ini — so off is what the recording was taken under, and
/// a section that carries the key reads it off the recording: a repeated
/// `[Section]` removes the earlier one
/// (`crates/ferroan-config/src/parse.rs` 83-95), so `extra` replaces this
/// section whole rather than merging into it.
///
/// One run measures the pause and one must not have it:
/// `a_missing_card_shouts_the_fifteen_and_answers_null_key` passes
/// `ChatThrottle = true` through `extra` for the miss's `ChatSleep`, and
/// `a_cached_card_answers_with_the_cached_line_pause` restates `false` beside
/// the `NotecardPause` it is about, so its extra replaces this section without
/// turning the switch back on. No recorded expectation changed for either.
pub(super) fn notecard_config(extra: &str) -> Config {
    let mut text = String::from(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    );
    if !extra.is_empty() {
        text.push_str(extra);
    }
    Config::parse(&text).unwrap()
}

/// `pub(super)` because Q376's frame-level replays build the same rows.
pub(super) fn script_row(item_id: u128, name: &str) -> InventoryItem {
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item_id);
    row.inv_type = crate::region_start::INV_TYPE_LSL;
    row.asset_type = ASSET_TYPE_LSL_TEXT;
    row.name = name.to_owned();
    row.running = true;
    row
}

/// `pub(super)` because Q376's value replay builds the same inventory rows.
pub(super) fn card_row(item_id: u128, asset_id: u128, name: &str) -> InventoryItem {
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item_id);
    row.asset_type = ASSET_TYPE_NOTECARD;
    row.asset_id = Uuid::from_u128(asset_id);
    row.name = name.to_owned();
    row.running = true;
    row
}

/// The row's prim: the asker's script item and the notecard the reads name.
fn notecard_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(NC_ROOT_UUID);
    part.items.push(script_row(NC_ITEM_MAIN, "main"));
    part.items
        .push(card_row(NC_ITEM_CARD, NC_ASSET_CARD, "card"));
    part
}

/// One prim per session start, as `start_region_script` re-reads it.
/// `pub(super)` because Q376's frame-level replays start the same items.
pub(super) fn script_item(item_id: u128, part_id: Uuid) -> RegionScriptItem {
    RegionScriptItem {
        item_id: Uuid::from_u128(item_id),
        part_id,
        asset_id: Uuid::nil(),
    }
}

/// `pub(super)` because Q376's frame-level replays open on the same frame.
pub(super) fn notecard_frame(config: Config, parts: Vec<ObjectPart>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        config,
    )
    .unwrap()
}

/// One session's drive, as the timer and wallclock replays keep it: the
/// thread's frozen clock, the sink's notes, and what the session has said
/// and run so far. `pub(super)` because Q376's frame-level replay of the
/// recording's own script drives a session through it.
pub(super) struct Run {
    thread: Arc<ScriptThread>,
    notes: Receiver<RegionNote>,
    item: Uuid,
    now: u64,
    says: Vec<(i32, String)>,
    ran: Vec<String>,
}

impl Run {
    /// The thread and the sink's ends, the clock frozen at [`T0`].
    pub(super) fn open(
        frame: &TerrainFrame,
    ) -> (Arc<ScriptThread>, Receiver<RegionNote>, Sender<RegionNote>) {
        let thread = frame
            .script_thread_handle()
            .unwrap()
            .blocking_wait()
            .unwrap()
            .expect("the frame started a script thread");
        let (tx, rx) = mpsc::channel();
        thread
            .set_region_clock(Some(T0))
            .expect("the clock freezes");
        (thread, rx, tx)
    }

    pub(super) fn at(thread: Arc<ScriptThread>, notes: Receiver<RegionNote>, item: u128) -> Run {
        Run {
            thread,
            notes,
            item: Uuid::from_u128(item),
            now: T0,
            says: Vec::new(),
            ran: Vec::new(),
        }
    }

    /// The start of one session without waiting for its outcome: the sink's
    /// other end goes in, and the hold is the frame's answer to the start.
    ///
    /// The hold only lands when the first drive completes, and a first drive
    /// that blocks — a synchronous notecard read waiting on the fetch its own
    /// call queued — completes only after whatever unblocks it. A replay of
    /// such a script drives the fetch from another thread while this thread
    /// holds the start, and reads the hold back after it.
    pub(super) fn start_hold(
        &self,
        frame: &TerrainFrame,
        item: RegionScriptItem,
        source: &[u8],
        tx: Sender<RegionNote>,
    ) -> Pending<RegionScriptOutcome> {
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        frame
            .start_region_script(item, source, true, sink, shipped_layout())
            .expect("the frame is running")
    }

    /// The start of one session: the sink's other end goes in, and the
    /// outcome comes back as the frame answers it.
    fn start(
        &self,
        frame: &TerrainFrame,
        item: RegionScriptItem,
        source: &[u8],
        tx: Sender<RegionNote>,
    ) -> RegionScriptOutcome {
        self.start_hold(frame, item, source, tx)
            .blocking_wait()
            .expect("the start answers")
    }

    /// The drain at the current reading. It must converge.
    fn pump(&mut self) {
        let report = self
            .thread
            .set_region_clock(Some(self.now))
            .expect("the pump runs");
        assert!(!report.capped, "the drain hit a cap");
    }

    /// The frozen clock to `now`, and the pump at it.
    fn step_to(&mut self, now: u64) {
        self.now = now;
        self.pump();
    }

    /// The session's state, as the thread reads it.
    fn state(&self) -> SessionState {
        self.thread
            .session_state(self.item)
            .expect("the state reads")
            .expect("the session is held")
    }

    /// The notes the sink was handed so far, collected in arrival order.
    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(s) => {
                    for say in s {
                        self.says.push((
                            say.channel,
                            String::from_utf8_lossy(&say.message).into_owned(),
                        ));
                    }
                }
                RegionNote::Ran(ran) => {
                    // Q245 gave the trace its second field, whether the event
                    // ran or the pin dropped it. This file's assertions compare
                    // the names the pin's trace spells, so it reads the first
                    // field and leaves the second to the rows that assert it.
                    for (event, _ran_or_dropped) in ran {
                        self.ran.push(format!("{event}"));
                    }
                }
                other => panic!("the session handed {other:?}"),
            }
        }
    }

    /// The says on one channel so far, in order.
    pub(super) fn says_on(&self, channel: i32) -> Vec<&str> {
        self.says
            .iter()
            .filter(|(c, _)| *c == channel)
            .map(|(_, text)| text.as_str())
            .collect()
    }

    /// Every say the sink has handed over, in arrival order, each with its
    /// channel: the ordering witness one channel's filter cannot give.
    pub(super) fn says_all(&self) -> &[(i32, String)] {
        &self.says
    }

    /// Pump and drain until a say equals `text`, or [`NC_WAIT`] passes: the
    /// fetch answer travels the frame's request loop and the thread's
    /// command queue, so the say it owes arrives without the test's next
    /// step.
    fn wait_say(&mut self, text: &str) {
        self.wait_say_where(text, |s| s == text);
    }

    /// The same wait for a say merely starting with `prefix` — the keys the
    /// reads draw are random, and their exact text is the job's, not the
    /// test's.
    pub(super) fn wait_say_prefix(&mut self, prefix: &str) {
        self.wait_say_where(prefix, |s| s.starts_with(prefix));
    }

    fn wait_say_where(&mut self, what: &str, reached: impl Fn(&str) -> bool) {
        let deadline = Instant::now() + NC_WAIT;
        loop {
            self.drain();
            if self.says.iter().any(|(_, s)| reached(s)) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the say {what:?} never arrived: {:?}",
                self.says
            );
            self.pump();
            std::thread::sleep(NC_TICK);
        }
    }

    /// Nothing more reaches the sink: every say was handed over once, and
    /// the session rests waiting with an empty queue and no wake.
    pub(super) fn assert_quiet(&mut self) {
        let deadline = Instant::now() + Duration::from_millis(300);
        loop {
            self.drain();
            match self.notes.recv_timeout(Duration::from_millis(50)) {
                Ok(note) => panic!("a late note reached the sink: {note:?}"),
                Err(_) if Instant::now() > deadline => break,
                Err(_) => {}
            }
        }
        let state = self.state();
        assert_eq!(
            state.runstate,
            RunState::Waiting,
            "the session did not rest"
        );
        assert_eq!(state.wake, None, "the resting session left a wake");
        assert!(
            state.queue.is_empty(),
            "the resting session left events queued: {:?}",
            state.queue
        );
    }
}

/// The miss shout's text, cut and prefixed as the pin's `ShoutError` cuts
/// and prefixes it (`script_error_shout` of `notecard_not_found_body`).
fn shout_of(name: &str) -> String {
    format!("Script error: Notecard '{name}' could not be found.")
}

/// The line read's full path — Q375's shape in one test: the call answers
/// the query key with the fetch's pause and queues the job; the answer
/// caches the card and fans the event out to the asker's prim; the script's
/// own key compare passes, which is the key's round trip. The SL default's
/// pause is the pin's hundred (`NotecardLineSleep` 377-386 through
/// `NOTECARD_SL_DELAY`), the start parks the handler in it, and the wake
/// runs the handler's rest and then the event.
#[test]
fn a_fetch_miss_answers_the_key_and_the_event_carries_the_line() {
    let frame = notecard_frame(notecard_config(""), vec![notecard_part()]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    let outcome = run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINE,
        tx,
    );
    let RegionScriptOutcome::Started {
        ran_state_entry,
        sleep,
        finished,
        ..
    } = &outcome
    else {
        panic!("the reader did not start: {outcome:?}");
    };
    assert!(
        !*ran_state_entry,
        "the paused start's state_entry completed: the pin suspends the handler in the pause"
    );
    assert!(
        !*finished,
        "the paused handler ran to its end: the pin suspends it in the pause"
    );
    assert!(
        (*sleep - 0.1).abs() < 1e-6,
        "the call did not leave the SL fetch pause: {sleep}"
    );

    // The job the call queued: the asset, the asker, the read and the name
    // the lookup resolved — the fetch's whole payload.
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    assert_eq!(job.asset, Uuid::from_u128(NC_ASSET_CARD));
    assert_eq!(job.asker, Uuid::from_u128(NC_ITEM_MAIN));
    assert_eq!(job.read, NotecardRead::Line(0));
    assert_eq!(job.name, "card");
    assert_eq!(
        job.asker_part,
        frame.stored_groups()[0].parts[0].local_id,
        "the fan-out prim is not the asker's"
    );
    let key_text = Uuid::from_bytes(job.query).to_string();

    // The worker's answer: the card, and the fan-out it owes.
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(CARD_TEXT))))
        .expect("the answer posts");

    // The call's pause: asleep one millisecond before the wake, waiting at
    // it with the handler's rest run — the say carries the key the answer
    // returned, and the event's own query compare passes.
    run.step_to(T0 + 99);
    assert_eq!(
        run.state().runstate,
        RunState::Sleeping,
        "the pause ended early"
    );
    run.drain();
    assert!(
        run.says.is_empty(),
        "the suspended handler said before its wake: {:?}",
        run.says
    );

    run.step_to(T0 + 100);
    run.wait_say(&format!("asked {key_text}"));
    run.wait_say("line: line one");
    assert!(
        !run.says.iter().any(|(_, s)| s == "wrong-key"),
        "the event's query did not intern to the call's key: {:?}",
        run.says
    );
    assert_eq!(
        run.ran,
        vec!["STATE_ENTRY".to_string(), "DATASERVER".to_string()],
        "the handler's completion and the event's run are not both recorded"
    );
    run.assert_quiet();
}

/// The halcyon timing's cache leg: the fetch's pause is the twenty-five
/// (`NotecardLineSleep` 377-386 with `NotecardPause = halcyon`), and the
/// second read — answered from the cache the first fetch filled — takes the
/// cached-line rule instead (`NotecardLineCachedSleep` 389-393: one
/// millisecond on line 0 from offset 0) and posts its event inline, as
/// `AnswerNotecardRead` 410-413 does: no job queues for it.
#[test]
fn a_cached_card_answers_with_the_cached_line_pause() {
    let frame = notecard_frame(
        // One section carrying both keys, and the restatement of
        // `ChatThrottle` is load-bearing: a repeated `[Section]` removes the
        // earlier one (`crates/ferroan-config/src/parse.rs` 83-95), so an extra
        // naming only `NotecardPause` would drop `notecard_config`'s
        // `ChatThrottle = false` with it and leave the script's `llSay` parked
        // for `ChatSleep`'s 15 ms on top of the fetch's twenty-five.
        notecard_config("\n[InWorldz.Phlox]\nNotecardPause = halcyon\nChatThrottle = false\n"),
        vec![notecard_part()],
    );
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    let outcome = run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_TIMER,
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the reader did not start: {outcome:?}");
    };
    assert!(
        (*sleep - 0.025).abs() < 1e-6,
        "the halcyon fetch pause is not the twenty-five: {sleep}"
    );
    run.drain();
    assert!(
        run.says.is_empty(),
        "the suspended handler said before its wake: {:?}",
        run.says
    );

    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(CARD_TEXT))))
        .expect("the answer posts");

    run.step_to(T0 + 25);
    run.wait_say("first-asked 1");
    run.wait_say("line: line one");

    // The timer's read: the cache holds the card, so no job queues and the
    // pause is the cached-line rule's one millisecond.
    run.step_to(T0 + 500);
    let state = run.state();
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the cached read left no pause: the halcyon rule parks line 0 for one millisecond"
    );
    assert_eq!(
        state.wake,
        Some(T0 + 501),
        "the cached read's wake is not the one millisecond past the timer"
    );
    match inbox.try_recv() {
        Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {}
        other => panic!("the cached read queued a fetch: {other:?}"),
    }
    run.step_to(T0 + 501);
    run.wait_say("second-asked 1");
    run.wait_say("second-line: line one");
    // No `assert_quiet` here: the half-second timer is still armed, and its
    // re-arm wake is the proof the two pauses did not disturb it. The clock
    // stays at 501, so the timer never fires a third time.
    run.drain();
    let state = run.state();
    assert_eq!(
        state.runstate,
        RunState::Waiting,
        "the session did not rest"
    );
    assert!(
        state.queue.is_empty(),
        "the resting session left events queued: {:?}",
        state.queue
    );
    assert_eq!(
        state.wake,
        Some(T0 + 1000),
        "the half-second timer did not re-arm past the two pauses"
    );
}

/// The call-time miss: the name the prim holds no notecard under and that
/// is not a key. The line read's miss shouts with the 15 ms `ChatSleep`
/// (`llGetNotecardLine` 5821-5822: `ScriptShoutError` and nothing else),
/// answers NULL_KEY, and queues no fetch — there is nothing to fetch.
///
/// This is the one run in this family that witnesses the chat pause, so it
/// names `ChatThrottle` at `true` in its own section and not at the base's
/// `false`: the shared set-up runs the switch off, and a section appended here
/// replaces that one whole (`crates/ferroan-config/src/parse.rs` 83-95). With
/// the switch off the miss shouts the same line and answers the same key and
/// leaves no sleep at all — `sleeps::chat_sleep`'s control, and not what this
/// run measures.
///
/// It measures the pause twice, because the script's own answer carries a second
/// one: the miss's shout sleeps fifteen, the handler resumes and says
/// `"asked-false"`, and that say sleeps fifteen of its own under the same
/// switch. The handler is parked at each, its completion note follows the second
/// wake, and the clock has to be stepped past both.
#[test]
fn a_missing_card_shouts_the_fifteen_and_answers_null_key() {
    let frame = notecard_frame(
        notecard_config("\n[InWorldz.Phlox]\nChatThrottle = true\n"),
        vec![notecard_part()],
    );
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    let outcome = run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_MISS,
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the reader did not start: {outcome:?}");
    };
    assert!(
        (*sleep - 0.015).abs() < 1e-6,
        "the line miss did not leave the shout's fifteen: {sleep}"
    );
    run.drain();
    assert_eq!(
        run.says_on(DEBUG_CHANNEL),
        vec![shout_of("nope").as_str()],
        "the miss's shout is not the pin's text on the debug channel"
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    assert!(
        inbox.try_recv().is_err(),
        "the miss queued a fetch for a name that names no asset"
    );
    run.step_to(T0 + 14);
    assert_eq!(
        run.state().runstate,
        RunState::Sleeping,
        "the miss woke before its fifteen"
    );
    run.step_to(T0 + 15);
    run.wait_say("asked-false");
    // The say is the handler's own and it carries the same pause, so the handler
    // parks a second time and the completion note waits for the second wake.
    // Under the switch `llSay` writes the chat sleep at the call, after the line
    // is packed into the drive's outbox (`executor.cpp`'s `ll_start_say`, beside
    // `ChatSleep` at `LSLSystemAPI.cs` 257-261 at Pin10), and the resume zeroes
    // the sleep before its window (`ferroan_executor_region_continue`,
    // `executor.cpp` 16921), so the second deadline is the say's own fifteen
    // past the first: `T0 + 30`. Two pauses out of one `ChatSleep` — the miss's
    // shout and the line that answers it — which is the pin's shape and not a
    // Ferroan one, and the reason this run measures the pause twice rather than
    // once. Without the second step the session is still `Sleeping` here and
    // `assert_quiet` says so.
    run.step_to(T0 + 30);
    // The completion note is read after the rest rather than before it: the two
    // notes leave the session in the order the run made them and `wait_say`
    // returns on the first of them. `assert_quiet` drains for 300 ms and panics
    // on any note that arrives inside it, so a `Ran` note here is still
    // witnessed — and an empty `ran` after it is a session that never posted
    // one.
    run.assert_quiet();
    assert_eq!(
        run.ran,
        vec!["STATE_ENTRY".to_string()],
        "the miss's handler completion is not recorded"
    );
}

/// The count miss's hundred: `llGetNumberOfNotecardLines` 5799-5800 — the
/// shout's 15 ms replaced by the count miss's 100 under `NotecardThrottle`
/// (`NotecardSleep(100)`), NULL_KEY, and no fetch.
#[test]
fn a_count_miss_pauses_the_full_hundred() {
    let frame = notecard_frame(notecard_config(""), vec![notecard_part()]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    let outcome = run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_COUNT_MISS,
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the reader did not start: {outcome:?}");
    };
    assert!(
        (*sleep - 0.1).abs() < 1e-6,
        "the count miss did not leave the hundred: {sleep}"
    );
    run.drain();
    assert_eq!(
        run.says_on(DEBUG_CHANNEL),
        vec![shout_of("nope").as_str()],
        "the count miss's shout is not the pin's text"
    );
    run.step_to(T0 + 100);
    run.wait_say("asked-false");
    run.assert_quiet();
}

/// The fetch that found no notecard: the pin's failure path
/// (`AnswerNotecardRead` 420-428, 433-438) — the region log's line, the
/// miss shout with no pause and no event. The call had already answered the
/// query key with the fetch's pause, so the script holds the key and hears
/// only the shout; the event never comes.
#[test]
fn a_fetch_failure_shouts_and_never_answers() {
    let frame = notecard_frame(notecard_config(""), vec![notecard_part()]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINE,
        tx,
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    frame
        .notecard_fetched(job, NotecardFetch::Failed)
        .expect("the failure posts");

    run.step_to(T0 + 100);
    // The call answered the key, so the resumed handler says it — the exact
    // text is the job's random key's, and the wait is for the shape.
    run.wait_say_prefix("asked ");
    // The failure's shout arrives out of band — the frame's answer posts it
    // through the session's sink, the pin running it on the thread pool's
    // own thread (426, 437).
    let deadline = Instant::now() + NC_WAIT;
    loop {
        run.drain();
        if run
            .says_on(DEBUG_CHANNEL)
            .iter()
            .any(|s| *s == shout_of("card"))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the fetch-failure shout never arrived: {:?}",
            run.says
        );
        std::thread::sleep(NC_TICK);
    }
    assert!(
        !run.says.iter().any(|(_, s)| s.starts_with("line:")),
        "the failed fetch answered an event: {:?}",
        run.says
    );
    assert_eq!(
        run.ran,
        vec!["STATE_ENTRY".to_string()],
        "the failed fetch ran a dataserver handler"
    );
    run.assert_quiet();
}

/// The fan-out (`PostDataserverToPrim` 2137-2163): the answer goes to every
/// script item of the asker's prim — here a second script beside the asker,
/// held and hearing it — each with the same text, the asker's copy the
/// unmarked one. The order the pin's sort leaves is the recording's
/// business; this proves both scripts hear the answer.
#[test]
fn the_answer_fans_out_to_every_script_of_the_prim() {
    let mut part = notecard_part();
    part.items.push(script_row(NC_ITEM_SECOND, "aaa"));
    let frame = notecard_frame(notecard_config(""), vec![part]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    // The second script first: its entry line says nothing of the read, and
    // both sessions are held before the answer posts.
    run.start(
        &frame,
        script_item(NC_ITEM_SECOND, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_SECOND,
        tx.clone(),
    );
    run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINE,
        tx,
    );
    run.drain();
    assert!(
        run.says.contains(&(0, "second-entered".to_string())),
        "the second script did not enter: {:?}",
        run.says
    );

    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(CARD_TEXT))))
        .expect("the answer posts");

    run.step_to(T0 + 100);
    run.wait_say("line: line one");
    run.wait_say("second-heard: line one");
    run.assert_quiet();
}

/// The fan-out's name order is the pin's `string.CompareOrdinal` — the
/// UTF-16 code-unit order of `PostDataserverToPrim`'s comparator
/// (`PhloxEngine.cs` 2148-2152 at Pin10) — not Rust's byte-wise `str` order,
/// which is code-point order. The two disagree exactly where an astral name
/// meets a BMP name above U+E000: the captured reference (the review round's
/// dotnet probe, quoted in docs/found/Q375.md) gives
/// `CompareOrdinal(U+1F600, U+F000) = -6083`, so the astral name (UTF-16
/// `D83D DE00`) sorts before the private-use name (UTF-16 `F000`), while
/// their UTF-8 bytes (`F0 9F 98 80` against `EF 80 80`) reverse them. The
/// test drives the real fan-out on the disagreeing trio — "main" (`006D`),
/// the astral, the private-use — and holds the pin's order in the says'
/// arrival: the asker first by name, then the astral, then the private-use.
#[test]
fn the_fanout_answers_in_the_pins_utf16_ordinal_name_order() {
    // The names built from their code points, so the test carries no escape
    // ambiguity: U+1F600 and U+F000, the pair the two comparators disagree on.
    let emoji = char::from_u32(0x1F600).expect("a code point");
    let pua = char::from_u32(0xF000).expect("a code point");
    let mut part = notecard_part();
    part.items
        .push(script_row(NC_ITEM_EMOJI, &emoji.to_string()));
    part.items.push(script_row(NC_ITEM_PUA, &pua.to_string()));
    let frame = notecard_frame(notecard_config(""), vec![part]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    // Both listeners first, so every session is held before the answer
    // posts, as the fan-out test above holds its two.
    run.start(
        &frame,
        script_item(NC_ITEM_EMOJI, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_EMOJI,
        tx.clone(),
    );
    run.start(
        &frame,
        script_item(NC_ITEM_PUA, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_PUA,
        tx.clone(),
    );
    run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINE,
        tx,
    );
    run.drain();
    assert!(
        run.says.contains(&(0, "emoji-entered".to_string())),
        "the astral-named script did not enter: {:?}",
        run.says
    );
    assert!(
        run.says.contains(&(0, "private-entered".to_string())),
        "the private-use-named script did not enter: {:?}",
        run.says
    );

    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(CARD_TEXT))))
        .expect("the answer posts");

    run.step_to(T0 + 100);
    run.wait_say("line: line one");
    run.wait_say("emoji-heard: line one");
    run.wait_say("private-heard: line one");
    run.assert_quiet();

    let says = run.says_on(0);
    let at = |needle: &str| {
        says.iter()
            .position(|s| *s == needle)
            .unwrap_or_else(|| panic!("{needle:?} is not among the says: {says:?}"))
    };
    let (asker, emoji_at, pua_at) = (
        at("line: line one"),
        at("emoji-heard: line one"),
        at("private-heard: line one"),
    );
    assert!(
        asker < emoji_at && emoji_at < pua_at,
        "the fan-out did not answer in the pin's name order ({}): positions: asker {}, astral {}, private-use {}",
        says.join(" / "),
        asker,
        emoji_at,
        pua_at
    );
}

/// The link read: the notecard lives in the child's inventory, the asker in
/// the root's. `LinkNotecardAssets` (6387-6399) walks the link's prims and
/// finds the child's asset; the job carries it; and the answer fans out on
/// the asker's prim — `m_host`, the root (19545) — not on the prim that
/// held the card.
#[test]
fn a_link_read_fetches_the_child_card_and_answers_on_the_asker_s_prim() {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(NC_ROOT_UUID);
    root.link_num = 1;
    root.items.push(script_row(NC_ITEM_LINK, "main"));
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(NC_CHILD_UUID);
    child.link_num = 2;
    child
        .items
        .push(card_row(NC_ITEM_CARD + 100, NC_ASSET_CHILD_CARD, "card"));
    let frame = notecard_frame(notecard_config(""), vec![root, child]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_LINK);
    run.start(
        &frame,
        script_item(NC_ITEM_LINK, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINK,
        tx,
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    assert_eq!(
        job.asset,
        Uuid::from_u128(NC_ASSET_CHILD_CARD),
        "the link read did not resolve the child's notecard"
    );
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(CARD_TEXT))))
        .expect("the answer posts");
    run.step_to(T0 + 100);
    run.wait_say("line: line one");
    run.assert_quiet();
}

/// The link segment read: the same walk as the link line read —
/// `LinkNotecardAssets` (6387-6399) finds the child's card, the job carries
/// it, and the answer fans out on the asker's prim — carrying the segment's
/// substring. The review round's second finding: this is the handler's only
/// end-to-end drive, and the one the recording's trimmed path named.
#[test]
fn a_link_segment_read_fetches_the_child_card_and_answers_on_the_asker_s_prim() {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(NC_ROOT_UUID);
    root.link_num = 1;
    root.items.push(script_row(NC_ITEM_LINK, "main"));
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(NC_CHILD_UUID);
    child.link_num = 2;
    child
        .items
        .push(card_row(NC_ITEM_CARD + 100, NC_ASSET_CHILD_CARD, "card"));
    let frame = notecard_frame(notecard_config(""), vec![root, child]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_LINK);
    run.start(
        &frame,
        script_item(NC_ITEM_LINK, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINK_SEGMENT,
        tx,
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    assert_eq!(
        job.asset,
        Uuid::from_u128(NC_ASSET_CHILD_CARD),
        "the link segment read did not resolve the child's notecard"
    );
    assert_eq!(
        job.read,
        NotecardRead::Segment {
            line: 0,
            start_offset: 2,
            max_length: 3,
        },
        "the segment read's numbers are not the call's"
    );
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(CARD_TEXT))))
        .expect("the answer posts");
    run.step_to(T0 + 100);
    run.wait_say("seg: [ne ]");
    run.assert_quiet();
}

/// The segment handler's no-pause gate (6378): the miss shout's 15 ms follows
/// only when the selector names at least one prim, and link 99 names none —
/// the shout still carries the link's text and the call still answers
/// NULL_KEY, with no pause behind either.
#[test]
fn a_link_segment_miss_on_a_link_of_no_prims_shouts_without_the_pause() {
    let frame = notecard_frame(notecard_config(""), vec![notecard_part()]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    let outcome = run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINK_SEGMENT_MISS,
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the reader did not start: {outcome:?}");
    };
    assert_eq!(*sleep, 0.0, "the no-prim link miss left a pause");
    run.drain();
    assert_eq!(
        run.says_on(DEBUG_CHANNEL),
        vec!["Script error: iwGetLinkNotecardSegment: Notecard 'nope' not found in link 99."],
        "the miss's shout is not the pin's link text on the debug channel"
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    assert!(
        inbox.try_recv().is_err(),
        "the miss queued a fetch for a name that names no asset"
    );
    run.wait_say("asked-false");
    run.assert_quiet();
}

/// The link count read: the child's card resolved through
/// `LinkNotecardAssets` and the count's answer on the asker's prim — the
/// review round's second finding's other unexercised handler, driven end to
/// end against the recording's own link-count sections.
#[test]
fn a_link_count_read_answers_the_line_count() {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(NC_ROOT_UUID);
    root.link_num = 1;
    root.items.push(script_row(NC_ITEM_LINK, "main"));
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(NC_CHILD_UUID);
    child.link_num = 2;
    child
        .items
        .push(card_row(NC_ITEM_CARD + 100, NC_ASSET_CHILD_CARD, "card"));
    let frame = notecard_frame(notecard_config(""), vec![root, child]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_LINK);
    run.start(
        &frame,
        script_item(NC_ITEM_LINK, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINK_COUNT,
        tx,
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    assert_eq!(
        job.asset,
        Uuid::from_u128(NC_ASSET_CHILD_CARD),
        "the link count read did not resolve the child's notecard"
    );
    assert_eq!(
        job.read,
        NotecardRead::Count,
        "the count read is not a count"
    );
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(CARD_TEXT))))
        .expect("the answer posts");
    run.step_to(T0 + 100);
    run.wait_say("count: 2");
    run.assert_quiet();
}

/// The count handler's `Take(2).Count() == 1` gate (6339): the miss shout's
/// hundred ms follows only when the selector names exactly one prim — the
/// link variant of the prim-wide hundred, on the one-prim root.
#[test]
fn a_link_count_miss_on_one_prim_pauses_the_full_hundred() {
    let frame = notecard_frame(notecard_config(""), vec![notecard_part()]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    let outcome = run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINK_COUNT_MISS,
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the reader did not start: {outcome:?}");
    };
    assert!(
        (*sleep - 0.1).abs() < 1e-6,
        "the one-prim link count miss did not leave the hundred: {sleep}"
    );
    run.drain();
    assert_eq!(
        run.says_on(DEBUG_CHANNEL),
        vec![
            "Script error: iwGetLinkNumberOfNotecardLines: Link number -1 does not contain notecard 'nope'."
        ],
        "the count miss's shout is not the pin's link text"
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    assert!(
        inbox.try_recv().is_err(),
        "the miss queued a fetch for a name that names no asset"
    );
    run.step_to(T0 + 100);
    run.wait_say("asked-false");
    run.assert_quiet();
}

/// The segment read: the job carries the segment's three numbers
/// (`iwGetNotecardSegment` 5830-5843), and the event carries the substring
/// they name — `ne ` of `line one` from offset 2, three units long
/// (`NotecardSegmentAnswer` 509-525, uncapped).
#[test]
fn a_segment_read_answers_the_substring_it_named() {
    let frame = notecard_frame(notecard_config(""), vec![notecard_part()]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_SEGMENT,
        tx,
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    assert_eq!(
        job.read,
        NotecardRead::Segment {
            line: 0,
            start_offset: 2,
            max_length: 3,
        },
        "the segment read's numbers are not the call's"
    );
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(CARD_TEXT))))
        .expect("the answer posts");
    run.step_to(T0 + 100);
    run.wait_say("seg: [ne ]");
    run.assert_quiet();
}

/// The post cap's place: before the copies, not after them. An over-bound
/// segment answer refuses once — one readout under `script.dataserver-post-bytes`
/// instead of one per script — while the call still answers its query and no
/// script of the prim hears an event: the script's observables are what the
/// per-script refusals left them, and the prim's allocation and the readout
/// count are what the move buys. The counter delta is sound in this binary:
/// the id is raised only by `post_dataserver`'s refusal, reachable here only
/// through the fan-out, and no other test of this file posts an over-bound
/// answer (the thread's own cap tests live in another binary).
#[test]
fn an_over_cap_segment_answer_is_refused_once_before_the_fanout_copies() {
    let readouts = |metrics: &str| -> u64 {
        metrics
            .lines()
            .find(|l| {
                l.starts_with(
                    "ferroan_limit_hits_total{limit=\"script.dataserver-post-bytes\",action=\"refuse\"}",
                )
            })
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    let before = readouts(&ferroan_diag::metrics());
    // The line runs 4 KiB past the cap; the segment names twice that, and
    // `notecard_segment_answer` clamps it to the whole line.
    let big = "x".repeat(POST_DATASERVER_BYTES + 4096);
    let mut part = notecard_part();
    part.items.push(script_row(NC_ITEM_SECOND, "aaa"));
    let frame = notecard_frame(notecard_config(""), vec![part]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    // The second script first, as the fan-out test holds it: both sessions
    // are held before the answer posts, so the prim holds two scripts' worth
    // of refusal the pre-check replaces.
    run.start(
        &frame,
        script_item(NC_ITEM_SECOND, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_SECOND,
        tx.clone(),
    );
    run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_SEGMENT_BIG,
        tx,
    );
    run.drain();
    assert!(
        run.says.contains(&(0, "second-entered".to_string())),
        "the second script did not enter: {:?}",
        run.says
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    assert_eq!(
        job.read,
        NotecardRead::Segment {
            line: 0,
            start_offset: 0,
            max_length: 2_000_000,
        },
        "the segment read's numbers are not the call's"
    );
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(&big))))
        .expect("the answer posts");
    run.step_to(T0 + 100);
    run.wait_say("asked");
    // The refusal rides the frame's request loop, not this call — the post
    // only promises the frame took it — so wait for the readout the way the
    // replay waits for its says, let it settle, and count it. One readout
    // for the one answer: the per-script refusal the pre-check replaced would
    // have read two here, the prim holding two scripts, both landing in the
    // frame's one fan-out pass; the settle keeps a mid-pass observation from
    // standing in for the finished one.
    let deadline = Instant::now() + NC_WAIT;
    loop {
        if readouts(&ferroan_diag::metrics()).saturating_sub(before) >= 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the over-bound answer never reported"
        );
        std::thread::sleep(NC_TICK);
    }
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(
        readouts(&ferroan_diag::metrics()).saturating_sub(before),
        1,
        "the over-bound answer did not report exactly once"
    );
    assert!(
        !run.says
            .iter()
            .any(|(_, s)| s.starts_with("seg-heard") || s.starts_with("second-heard")),
        "an over-bound answer reached a script: {:?}",
        run.says
    );
    run.assert_quiet();
}

/// The count read's answer: the line count as text (`Card.LineCount`
/// through `c.LineCount.ToString()`), the card's two lines.
#[test]
fn a_count_read_answers_the_line_count() {
    let frame = notecard_frame(notecard_config(""), vec![notecard_part()]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_COUNT,
        tx,
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox.try_recv().expect("the read queued its fetch");
    assert_eq!(
        job.read,
        NotecardRead::Count,
        "the count read is not a count"
    );
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(CARD_TEXT))))
        .expect("the answer posts");
    run.step_to(T0 + 100);
    run.wait_say("count: 2");
    run.assert_quiet();
}

/// The segment call's silent gate (5833): the empty name answers NULL_KEY
/// inside the call — no shout, no pause, no fetch — and the handler runs to
/// its end within the start.
#[test]
fn an_empty_name_answers_null_key_silently_on_the_segment_call() {
    let frame = notecard_frame(notecard_config(""), vec![notecard_part()]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    let outcome = run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_EMPTY,
        tx,
    );
    let RegionScriptOutcome::Started {
        says,
        finished,
        sleep,
        ..
    } = &outcome
    else {
        panic!("the reader did not start: {outcome:?}");
    };
    assert!(
        says.iter()
            .any(|say| say.channel == 0 && String::from_utf8_lossy(&say.message) == "asked-false"),
        "the silent gate did not answer NULL_KEY inside the start: {says:?}"
    );
    assert!(
        *finished && *sleep == 0.0,
        "the silent gate left a pause or an unfinished handler: {outcome:?}"
    );
    run.drain();
    assert!(
        run.says_on(DEBUG_CHANNEL).is_empty(),
        "the silent gate shouted: {:?}",
        run.says
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    assert!(inbox.try_recv().is_err(), "the silent gate queued a fetch");
    run.assert_quiet();
}

/// The closed queue's shape: no notecard worker holds the receiver — the
/// inbox taken and dropped, the case a missing asset URI leaves — and the
/// read is dropped with its own log line, answered the fetch-failure shape:
/// the key, the fetch's pause and the miss shout in the call
/// (`region.notecard-fetch-jobs`'s closed arm). The event never comes.
#[test]
fn a_closed_queue_answers_the_fetch_failure_shape() {
    let frame = notecard_frame(notecard_config(""), vec![notecard_part()]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    // The inbox is taken and dropped before the read: the frame's send
    // finds the channel closed.
    let inbox = frame.notecard_inbox().expect("the inbox is there");
    drop(inbox);
    let outcome = run.start(
        &frame,
        script_item(NC_ITEM_MAIN, Uuid::from_u128(NC_ROOT_UUID)),
        SCRIPT_LINE,
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the reader did not start: {outcome:?}");
    };
    assert!(
        (*sleep - 0.1).abs() < 1e-6,
        "the refused read did not leave the fetch's pause: {sleep}"
    );
    run.drain();
    assert_eq!(
        run.says_on(DEBUG_CHANNEL),
        vec![shout_of("card").as_str()],
        "the refused read's shout is not the pin's fetch-failure text"
    );
    run.step_to(T0 + 100);
    run.wait_say_prefix("asked ");
    assert!(
        !run.says.iter().any(|(_, s)| s.starts_with("line:")),
        "the refused read answered an event: {:?}",
        run.says
    );
    run.assert_quiet();
}

/// The queue-filler script items' base: sixteen more script rows beside the
/// part's own `main`, the seventeen reads of the full-queue test below.
const NC_ITEM_QUEUE_BASE: u128 = 0x375_0060;

/// The queue bound's refusal path — the third review round's finding: the
/// slot take returning `None` reports `region.notecard-fetch-jobs` and
/// answers the read the fetch-failure shape, and no test exercised it.
/// Seventeen cache-missed reads on one prim with the inbox held: the first
/// sixteen take the frame's sixteen slots and queue their jobs, and the
/// seventeenth's take finds every slot held, reports the bound once — the
/// observed count the queue would hold had the refused read been admitted,
/// `docs/LIMITS.md`'s row — and answers it the fetch-failure shape the
/// closed queue's is: the query key the call drew, the fetch's pause and
/// the miss shout, the script live and the event never coming. The sixteen
/// admitted reads' own observables do not move: their keys, their pauses
/// and no shouts.
#[test]
fn a_full_queue_refuses_the_seventeenth_read_and_reports_the_bound() {
    // The bound's readout, counted the way the over-cap test counts the
    // post cap's. The slot take is the one raiser reachable here: the
    // queue-full arm behind it is the reservation's fallback (the frame is
    // the channel's one sender and the counter never trails the queue), the
    // closed arm reports nothing, and no other test of this binary fills
    // the queue — so the delta is this test's alone.
    let readouts = |metrics: &str| -> u64 {
        metrics
            .lines()
            .find(|l| {
                l.starts_with(
                    "ferroan_limit_hits_total{limit=\"region.notecard-fetch-jobs\",action=\"refuse\"}",
                )
            })
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    let before = readouts(&ferroan_diag::metrics());
    let mut part = notecard_part();
    for i in 1..=16u32 {
        part.items.push(script_row(
            NC_ITEM_QUEUE_BASE + u128::from(i),
            &format!("q{i:02}"),
        ));
    }
    let frame = notecard_frame(notecard_config(""), vec![part]);
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, NC_ITEM_MAIN);
    // The inbox is taken and held for the whole test: no notecard worker
    // drains it, so the sixteen jobs stay queued and their slots stay
    // taken — the seventeenth read's take finds the queue full.
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    // The seventeen reads, in order, each one cache-missed line read
    // through the real region-start path. Every one answers the fetch's
    // pause: the admitted reads' delayed value and the refused read's
    // fetch-failure shape carry the same hundred.
    for n in 0..17u32 {
        let item = if n == 0 {
            NC_ITEM_MAIN
        } else {
            NC_ITEM_QUEUE_BASE + u128::from(n)
        };
        let outcome = run.start(
            &frame,
            script_item(item, Uuid::from_u128(NC_ROOT_UUID)),
            SCRIPT_LINE,
            tx.clone(),
        );
        let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
            panic!("read {} did not start: {outcome:?}", n + 1);
        };
        assert!(
            (*sleep - 0.1).abs() < 1e-6,
            "read {} did not leave the fetch's pause: {sleep}",
            n + 1
        );
    }
    run.drain();
    // One shout, the refused read's: the fetch-failure text, and no
    // admitted read shouted — theirs answers its key quietly.
    assert_eq!(
        run.says_on(DEBUG_CHANNEL),
        vec![shout_of("card").as_str()],
        "the refused read's shout is not the fetch-failure text, or an admitted read shouted too"
    );
    // The readout: the refusal rides the frame's request loop like the
    // over-cap one, so wait for it, let it settle and count it — exactly
    // one, the seventeenth read's.
    let deadline = Instant::now() + NC_WAIT;
    loop {
        if readouts(&ferroan_diag::metrics()).saturating_sub(before) >= 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the full queue never reported the bound"
        );
        std::thread::sleep(NC_TICK);
    }
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(
        readouts(&ferroan_diag::metrics()).saturating_sub(before),
        1,
        "the full queue did not report exactly once"
    );
    // The queue holds the sixteen admitted reads' jobs and nothing more:
    // the seventeenth queued nothing, its slot never coming.
    let card_asset = Uuid::from_u128(NC_ASSET_CARD);
    let mut queued = 0u32;
    while let Ok(job) = inbox.try_recv() {
        assert_eq!(
            job.read,
            NotecardRead::Line(0),
            "queued job {queued} is not the line read"
        );
        assert_eq!(
            job.asset, card_asset,
            "queued job {queued} is not the card's fetch"
        );
        assert_eq!(
            job.name, "card",
            "queued job {queued} is not the card's name"
        );
        queued += 1;
    }
    assert_eq!(
        queued, 16,
        "the full queue holds neither every admitted read's job nor only those"
    );
    // All seventeen handlers wake together and say their keys — the
    // refused read's among them, the call answered its query — and no
    // event comes: the inbox is held and the refused read queued nothing.
    run.step_to(T0 + 100);
    let wake_deadline = Instant::now() + NC_WAIT;
    loop {
        run.drain();
        let asked = run
            .says_on(0)
            .iter()
            .filter(|s| s.starts_with("asked "))
            .count();
        if asked >= 17 {
            break;
        }
        assert!(
            Instant::now() < wake_deadline,
            "the wakes never brought every handler's key say: {asked} of 17"
        );
        run.pump();
        std::thread::sleep(NC_TICK);
    }
    run.drain();
    let asked = run
        .says_on(0)
        .iter()
        .filter(|s| s.starts_with("asked "))
        .count();
    assert_eq!(
        asked, 17,
        "the seventeen reads did not each answer their query key"
    );
    assert!(
        !run.says
            .iter()
            .any(|(_, s)| s == "asked-false" || s.starts_with("line:") || s == "wrong-key"),
        "a read answered NULL_KEY or an event reached a script: {:?}",
        run.says
    );
    run.assert_quiet();
}

// ---------------------------------------------------------------------------
// The fixture's own values, run side — the third review round's second
// finding: `fixtures/script-oracle/notecard.txt` was guarded structurally
// (its digest, the pin line, the section order, the declared tags and every
// script's hash) while none of its observables was ever compared against a
// Ferroan run, unlike every other recording row's run-side match. The
// replays below run the recording's own scripts — `notecard.lsl` behind the
// oracle guard's hash check, not copies of them — against the frame with
// each section's recorded config and cards, and compare the recorded
// values: the wake the call leaves, the cache flag the queue shows, and the
// script's own verdict say, hex-decoded from the fixture's `said` line. A
// recorded script answers "match want" only when the event carried exactly
// its recorded expectation, so the verdict is the byte comparison and a
// Ferroan answer of any other byte reddens here. The sections are the ones
// the review named as carrying no Ferroan-side value comparison: the
// configured cap's cut, the embedded card, the halcyon count pauses, and
// the negative-line and past-end answers.
// ---------------------------------------------------------------------------

use super::notecard_oracle_replay::{NOTECARD_TXT, notecard_lsl_sources};

/// The set's card keys and texts (`tools/script-oracle/Sets/Notecard.cs`):
/// the plain three-line card the answers and halcyon sections read under
/// "card" — and under "card2" for the halcyon section's fresh count — the
/// long card the cap section stores under "card" and its 8 cuts, and the
/// embedded asset's bytes: the marker with a non-zero count that
/// `HasEmbeddedItems` reads and the card answers with no text at all.
const FIX_CARD_ASSET: u128 = 0x375_0001;
const FIX_CARD_ITEM: u128 = 0x375_0301;
const FIX_CARD2_ASSET: u128 = 0x375_0002;
const FIX_CARD2_ITEM: u128 = 0x375_0302;
const FIX_LONG_CARD_ASSET: u128 = 0x375_0003;
const FIX_EMBEDDED_ASSET: u128 = 0x375_0004;
const FIX_CARD_TEXT: &str = "alpha\nbeta\ngamma\n";
const FIX_LONG_CARD_TEXT: &str = "alpha-beta-gamma-delta\nsecond line here\n";
const FIX_EMBEDDED_ASSET_BYTES: &[u8] =
    b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 1\n}\n";

/// The fixture-match replays' prim uuids, clear of the row's own key space.
const FIX_PART_CAP: u128 = 0x375_00E1;
const FIX_PART_EMB_COUNT: u128 = 0x375_00E2;
const FIX_PART_EMB_LINE: u128 = 0x375_00E3;
const FIX_PART_HALCYON: u128 = 0x375_00E4;
const FIX_PART_NEG: u128 = 0x375_00E5;
const FIX_PART_PAST: u128 = 0x375_00E6;

/// One read's recorded lines, as the fixture carries them: the cache flag
/// before the read, the wake the call leaves, and the script's own verdict
/// say on its channel.
struct FixtureRead {
    tag: String,
    config: Vec<(String, String)>,
    cache: bool,
    wake_ms: Option<u64>,
    said: Option<(i32, String)>,
}

/// The recording's hex as text — every recorded value is the lower-case
/// hex of its bytes, and an empty hex is the empty answer's.
fn fixture_hex(text: &str) -> String {
    let bytes: Vec<u8> = text
        .as_bytes()
        .chunks(2)
        .filter_map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Every recorded read in order, each carrying its section's config lines
/// as the set's harness wrote them (`Configs["InWorldz.Phlox"]`).
fn fixture_reads() -> Vec<FixtureRead> {
    let mut out: Vec<FixtureRead> = Vec::new();
    let mut config: Vec<(String, String)> = Vec::new();
    let mut cur: Option<FixtureRead> = None;
    for line in NOTECARD_TXT.lines() {
        let mut fields = line.split_whitespace();
        match fields.next() {
            Some("section") => {
                if let Some(done) = cur.take() {
                    out.push(done);
                }
                config.clear();
            }
            Some("config") => {
                if let (Some(key), Some(value)) = (fields.next(), fields.next()) {
                    config.push((key.to_owned(), value.to_owned()));
                }
            }
            Some("read") => {
                if let Some(done) = cur.take() {
                    out.push(done);
                }
                if let Some(tag) = fields.next() {
                    cur = Some(FixtureRead {
                        tag: tag.to_owned(),
                        config: config.clone(),
                        cache: false,
                        wake_ms: None,
                        said: None,
                    });
                }
            }
            Some("cache") => {
                if let Some(read) = cur.as_mut() {
                    read.cache = fields.next() == Some("true");
                }
            }
            Some("wake") => {
                if let Some(read) = cur.as_mut() {
                    read.wake_ms = match fields.next() {
                        Some("none") => None,
                        Some(number) => number.parse().ok(),
                        None => None,
                    };
                }
            }
            Some("said") => {
                if let Some(read) = cur.as_mut() {
                    let channel = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                    read.said = Some((channel, fixture_hex(fields.next().unwrap_or_default())));
                }
            }
            _ => {}
        }
    }
    if let Some(done) = cur {
        out.push(done);
    }
    out
}

/// One recorded read by its tag.
fn fixture_read(tag: &str) -> FixtureRead {
    fixture_reads()
        .into_iter()
        .find(|read| read.tag == tag)
        .unwrap_or_else(|| panic!("the recording carries no read {tag}"))
}

/// The recorded script's own source from `notecard.lsl`, behind the oracle
/// guard's hash check — the run-side match runs the scripts the engine ran.
fn fixture_script(tag: &str) -> String {
    notecard_lsl_sources()
        .into_iter()
        .find(|(t, _)| *t == tag)
        .map(|(_, source)| source)
        .unwrap_or_else(|| panic!("notecard.lsl carries no script {tag}"))
}

/// The script item uuid the recording declares for `tag`.
fn fixture_script_item(tag: &str) -> Uuid {
    for line in NOTECARD_TXT.lines() {
        let mut fields = line.split_whitespace();
        if fields.next() == Some("script") && fields.next() == Some(tag) {
            let item = fields.next().unwrap_or_default();
            return Uuid::parse_str(item)
                .unwrap_or_else(|e| panic!("the recording's script item {item} for {tag}: {e}"));
        }
    }
    panic!("the recording declares no script {tag}")
}

/// The section's recorded config as the region ini the replay opens on:
/// each `config Key Value` line an `[InWorldz.Phlox]` entry, appended to
/// the replay's base config as the other replays append their extras.
fn fixture_config(config: &[(String, String)]) -> String {
    let mut text = String::from("\n[InWorldz.Phlox]\n");
    for (key, value) in config {
        text.push_str(key);
        text.push_str(" = ");
        text.push_str(value);
        text.push('\n');
    }
    text
}

/// One read's prim as the set rezzes it: the recorded script under its
/// recorded item key and the section's card under the set's name. Every
/// read its own prim, as `RezNotecardScript` does — a cached read's event
/// cannot fan out to another read's script and pollute its verdict (the
/// fan-out section's two-in-one prim is the exception the recording names,
/// and none of these sections is it).
fn fixture_prim(part_uuid: u128, tag: &str, card_asset: u128) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(part_uuid);
    part.items
        .push(script_row(fixture_script_item(tag).as_u128(), tag));
    part.items.push(card_row(FIX_CARD_ITEM, card_asset, "card"));
    part
}

/// The cap section's recorded values against a Ferroan run: the section's
/// `NotecardLineReadCharsMax 8` cuts the long card's first line to the
/// eight bytes the recording carries, on the recorded fetch's wake, from
/// the recorded uncached read — and the recorded verdict say is the byte
/// comparison: "cap match want" only when the event carried exactly the
/// cut. The ran trace carries the recorded `ds-count 1`: one event ran.
#[test]
fn the_capped_line_read_answers_the_eight_byte_cut_the_recording_carries() {
    let recorded = fixture_read("cap");
    let frame = notecard_frame(
        notecard_config(&fixture_config(&recorded.config)),
        vec![fixture_prim(FIX_PART_CAP, "cap", FIX_LONG_CARD_ASSET)],
    );
    let (thread, notes, tx) = Run::open(&frame);
    let item = fixture_script_item("cap");
    let mut run = Run::at(Arc::clone(&thread), notes, item.as_u128());
    let outcome = run.start(
        &frame,
        script_item(item.as_u128(), Uuid::from_u128(FIX_PART_CAP)),
        fixture_script("cap").as_bytes(),
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the capped read did not start: {outcome:?}");
    };
    let wake = recorded
        .wake_ms
        .expect("the recording names the capped read's wake");
    assert!(
        (*sleep - (wake as f32) / 1000.0).abs() < 1e-6,
        "the capped read's pause is not the recording's wake {wake}: {sleep}"
    );
    assert!(
        !recorded.cache,
        "the recording's cap read is no longer the uncached one"
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox
        .try_recv()
        .expect("the uncached read queued its fetch");
    assert_eq!(
        job.read,
        NotecardRead::Line(0),
        "the cap read is not a line read"
    );
    frame
        .notecard_fetched(
            job,
            NotecardFetch::Card(Arc::new(Card::new(FIX_LONG_CARD_TEXT))),
        )
        .expect("the answer posts");
    run.step_to(T0 + wake);
    let (channel, verdict) = recorded
        .said
        .clone()
        .expect("the recording carries the cap verdict");
    assert_eq!(
        channel, 0,
        "the recording's verdict is not on the chat channel"
    );
    run.wait_say(&verdict);
    run.drain();
    assert!(
        !run.says
            .iter()
            .any(|(_, s)| s.contains("mismatch") || s.contains("differs")),
        "the cap answer is not the recording's cut: {:?}",
        run.says
    );
    assert_eq!(
        run.ran,
        vec!["STATE_ENTRY".to_string(), "DATASERVER".to_string()],
        "the capped read's events are not the recording's one event after the start"
    );
    run.assert_quiet();
}

/// The embedded section's recorded values against a Ferroan run: the card
/// whose asset carries the embedded-items marker reads with no text at all,
/// so the count answers the recorded zero and the line the recorded EOF
/// marker, each on the recorded wake — the count's fetch caching the card
/// for the line's recorded cached read. Both verdicts are the recorded
/// scripts' own compares, hex-decoded from the fixture; the line's answer
/// rides the asset's own bytes through `Card::from_asset`.
#[test]
fn the_embedded_card_answers_the_zero_count_and_eof_the_recording_carries() {
    let count = fixture_read("embcount");
    let line = fixture_read("embline");
    let frame = notecard_frame(
        notecard_config(&fixture_config(&count.config)),
        vec![
            fixture_prim(FIX_PART_EMB_COUNT, "embcount", FIX_EMBEDDED_ASSET),
            fixture_prim(FIX_PART_EMB_LINE, "embline", FIX_EMBEDDED_ASSET),
        ],
    );
    let (thread, notes, tx) = Run::open(&frame);
    let count_item = fixture_script_item("embcount");
    let line_item = fixture_script_item("embline");
    let mut run = Run::at(Arc::clone(&thread), notes, line_item.as_u128());
    // The recorded uncached count fetch.
    let outcome = run.start(
        &frame,
        script_item(count_item.as_u128(), Uuid::from_u128(FIX_PART_EMB_COUNT)),
        fixture_script("embcount").as_bytes(),
        tx.clone(),
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the embedded count did not start: {outcome:?}");
    };
    let wake = count
        .wake_ms
        .expect("the recording names the embedded count's wake");
    assert!(
        (*sleep - (wake as f32) / 1000.0).abs() < 1e-6,
        "the embedded count's pause is not the recording's wake {wake}: {sleep}"
    );
    assert!(
        !count.cache,
        "the recording's embedded count is no longer the uncached one"
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox
        .try_recv()
        .expect("the uncached count queued its fetch");
    assert_eq!(
        job.read,
        NotecardRead::Count,
        "the embedded count is not a count"
    );
    frame
        .notecard_fetched(
            job,
            NotecardFetch::Card(Arc::new(Card::from_asset(FIX_EMBEDDED_ASSET_BYTES))),
        )
        .expect("the answer posts");
    run.step_to(T0 + wake);
    let (channel, verdict) = count
        .said
        .clone()
        .expect("the recording carries the count verdict");
    assert_eq!(
        channel, 0,
        "the recording's count verdict is not on the chat channel"
    );
    run.wait_say(&verdict);
    run.drain();
    assert!(
        !run.says
            .iter()
            .any(|(_, s)| s.contains("mismatch") || s.contains("differs")),
        "the embedded count is not the recording's zero: {:?}",
        run.says
    );
    // The recorded cached line read: the count's fetch cached the embedded
    // card, so the line answers inline — no job queues — and the
    // past-the-end-of-nothing line is the EOF marker on the recorded wake.
    assert!(
        line.cache,
        "the recording's embedded line is no longer the cached one"
    );
    let outcome = run.start(
        &frame,
        script_item(line_item.as_u128(), Uuid::from_u128(FIX_PART_EMB_LINE)),
        fixture_script("embline").as_bytes(),
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the embedded line did not start: {outcome:?}");
    };
    let wake2 = line
        .wake_ms
        .expect("the recording names the embedded line's wake");
    assert!(
        (*sleep - (wake2 as f32) / 1000.0).abs() < 1e-6,
        "the embedded line's pause is not the recording's wake {wake2}: {sleep}"
    );
    match inbox.try_recv() {
        Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {}
        other => panic!("the cached embedded read queued a fetch: {other:?}"),
    }
    run.step_to(T0 + wake + wake2);
    let (channel, verdict) = line
        .said
        .clone()
        .expect("the recording carries the line verdict");
    assert_eq!(
        channel, 0,
        "the recording's line verdict is not on the chat channel"
    );
    run.wait_say(&verdict);
    run.drain();
    assert!(
        !run.says
            .iter()
            .any(|(_, s)| s.contains("mismatch") || s.contains("differs")),
        "the embedded line is not the recording's EOF: {:?}",
        run.says
    );
    run.assert_quiet();
}

/// The halcyon section's count pauses against a Ferroan run — the review
/// named these: the cached count's twenty-five and the fresh count's fifty
/// (`NotecardCountSleep` 365-371 under `NotecardPause = halcyon`), each on
/// the wake the call leaves and each with the cache flag the queue shows.
/// The section's opening fetch primes the cache the recorded cached count
/// reads from; the recorded scripts' empty dataserver handlers say nothing,
/// so the pauses and the flags are the comparison.
#[test]
fn the_halcyon_count_pauses_match_the_recording() {
    let h1 = fixture_read("h1");
    let h4 = fixture_read("h4");
    let h5 = fixture_read("h5");
    // The section's prim as the set builds it: the three recorded scripts
    // and both of the section's cards under their names.
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(FIX_PART_HALCYON);
    for tag in ["h1", "h4", "h5"] {
        part.items
            .push(script_row(fixture_script_item(tag).as_u128(), tag));
    }
    part.items
        .push(card_row(FIX_CARD_ITEM, FIX_CARD_ASSET, "card"));
    part.items
        .push(card_row(FIX_CARD2_ITEM, FIX_CARD2_ASSET, "card2"));
    let frame = notecard_frame(notecard_config(&fixture_config(&h1.config)), vec![part]);
    let (thread, notes, tx) = Run::open(&frame);
    let h1_item = fixture_script_item("h1");
    let mut run = Run::at(Arc::clone(&thread), notes, h1_item.as_u128());
    // The section's opening fetch: the recorded uncached line read on the
    // recorded wake, its answer caching the card for the cached count.
    let outcome = run.start(
        &frame,
        script_item(h1_item.as_u128(), Uuid::from_u128(FIX_PART_HALCYON)),
        fixture_script("h1").as_bytes(),
        tx.clone(),
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the halcyon line did not start: {outcome:?}");
    };
    let wake1 = h1
        .wake_ms
        .expect("the recording names the halcyon line's wake");
    assert!(
        (*sleep - (wake1 as f32) / 1000.0).abs() < 1e-6,
        "the halcyon line's pause is not the recording's wake {wake1}: {sleep}"
    );
    assert!(
        !h1.cache,
        "the recording's halcyon line is no longer the uncached one"
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox
        .try_recv()
        .expect("the uncached line queued its fetch");
    assert_eq!(
        job.read,
        NotecardRead::Line(0),
        "the halcyon line is not a line read"
    );
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(FIX_CARD_TEXT))))
        .expect("the answer posts");
    run.step_to(T0 + wake1);
    // The recorded cached count: the halcyon twenty-five, answered inline —
    // no job queues, the recorded cache flag true.
    let h4_item = fixture_script_item("h4");
    let outcome = run.start(
        &frame,
        script_item(h4_item.as_u128(), Uuid::from_u128(FIX_PART_HALCYON)),
        fixture_script("h4").as_bytes(),
        tx.clone(),
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the halcyon cached count did not start: {outcome:?}");
    };
    let wake4 = h4
        .wake_ms
        .expect("the recording names the cached count's wake");
    assert!(
        (*sleep - (wake4 as f32) / 1000.0).abs() < 1e-6,
        "the cached count's pause is not the recording's halcyon wake {wake4}: {sleep}"
    );
    assert!(
        h4.cache,
        "the recording's cached count is no longer the cached one"
    );
    match inbox.try_recv() {
        Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {}
        other => panic!("the cached count queued a fetch: {other:?}"),
    }
    // The recorded fresh count: the halcyon fifty on the section's second
    // card, its job queued as the recorded cache flag false says.
    let h5_item = fixture_script_item("h5");
    let outcome = run.start(
        &frame,
        script_item(h5_item.as_u128(), Uuid::from_u128(FIX_PART_HALCYON)),
        fixture_script("h5").as_bytes(),
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the halcyon fresh count did not start: {outcome:?}");
    };
    let wake5 = h5
        .wake_ms
        .expect("the recording names the fresh count's wake");
    assert!(
        (*sleep - (wake5 as f32) / 1000.0).abs() < 1e-6,
        "the fresh count's pause is not the recording's halcyon wake {wake5}: {sleep}"
    );
    assert!(
        !h5.cache,
        "the recording's fresh count is no longer the uncached one"
    );
    let job = inbox.try_recv().expect("the fresh count queued its fetch");
    assert_eq!(
        job.read,
        NotecardRead::Count,
        "the fresh count is not a count"
    );
    assert_eq!(
        job.asset,
        Uuid::from_u128(FIX_CARD2_ASSET),
        "the fresh count is not reading the section's second card"
    );
    // The section's scripts say nothing — their handlers are empty — so
    // there is no say to wait on: the events the three reads posted must
    // run, and the trace is waited for the way the replay waits for its
    // says (the posts ride the frame's request loop). The counts are the
    // fan-out to the held scripts: h1's answer reaches the one script held
    // then, the cached count's the two, and the fresh count's all three.
    // The pauses and the flags are the comparison; this trace is what keeps
    // the sink quiet after.
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(FIX_CARD_TEXT))))
        .expect("the answer posts");
    run.step_to(T0 + wake1 + wake4 + wake5);
    let trace_deadline = Instant::now() + NC_WAIT;
    loop {
        run.drain();
        let dataservers = run.ran.iter().filter(|r| *r == "DATASERVER").count();
        if dataservers >= 6 {
            break;
        }
        assert!(
            Instant::now() < trace_deadline,
            "the halcyon events did not all run: {dataservers} of 6, trace {:?}",
            run.ran
        );
        run.pump();
        std::thread::sleep(NC_TICK);
    }
    run.drain();
    assert_eq!(
        run.ran.iter().filter(|r| *r == "DATASERVER").count(),
        6,
        "the fan-out deliveries are not what the held scripts heard: {:?}",
        run.ran
    );
    assert_eq!(
        run.ran.iter().filter(|r| *r == "STATE_ENTRY").count(),
        3,
        "the section's three starts are not all in the trace: {:?}",
        run.ran
    );
    assert!(
        run.says.is_empty(),
        "the halcyon scripts said something: {:?}",
        run.says
    );
    run.assert_quiet();
}

/// The answers section's negative-line and past-end reads against a Ferroan
/// run — the review named these too: a negative line answers the empty
/// string (`NotecardLineAnswer` 498-507's own branch) and the past-end line
/// the EOF marker, each on the recorded wake — the negative read's fetch
/// caching the card for the past-end read's recorded cached read. The
/// recorded scripts compare the event's data against `""` and the marker
/// itself; their verdicts, hex-decoded from the fixture, are the byte
/// comparisons.
#[test]
fn the_negative_and_past_end_line_answers_match_the_recording() {
    let neg = fixture_read("neg");
    let past = fixture_read("past");
    let frame = notecard_frame(
        notecard_config(&fixture_config(&neg.config)),
        vec![
            fixture_prim(FIX_PART_NEG, "neg", FIX_CARD_ASSET),
            fixture_prim(FIX_PART_PAST, "past", FIX_CARD_ASSET),
        ],
    );
    let (thread, notes, tx) = Run::open(&frame);
    let neg_item = fixture_script_item("neg");
    let past_item = fixture_script_item("past");
    let mut run = Run::at(Arc::clone(&thread), notes, past_item.as_u128());
    // The recorded uncached negative read: the job carries the call's own
    // number, and the answer is the empty string the recording's verdict
    // compares against — the script's `data == ""` is the byte comparison.
    let outcome = run.start(
        &frame,
        script_item(neg_item.as_u128(), Uuid::from_u128(FIX_PART_NEG)),
        fixture_script("neg").as_bytes(),
        tx.clone(),
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the negative read did not start: {outcome:?}");
    };
    let wake = neg
        .wake_ms
        .expect("the recording names the negative read's wake");
    assert!(
        (*sleep - (wake as f32) / 1000.0).abs() < 1e-6,
        "the negative read's pause is not the recording's wake {wake}: {sleep}"
    );
    assert!(
        !neg.cache,
        "the recording's negative read is no longer the uncached one"
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = inbox
        .try_recv()
        .expect("the uncached read queued its fetch");
    assert_eq!(
        job.read,
        NotecardRead::Line(-1),
        "the negative read is not the call's line"
    );
    frame
        .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(FIX_CARD_TEXT))))
        .expect("the answer posts");
    run.step_to(T0 + wake);
    let (channel, verdict) = neg
        .said
        .clone()
        .expect("the recording carries the negative verdict");
    assert_eq!(
        channel, 0,
        "the recording's negative verdict is not on the chat channel"
    );
    run.wait_say(&verdict);
    run.drain();
    assert!(
        !run.says
            .iter()
            .any(|(_, s)| s.contains("mismatch") || s.contains("differs")),
        "the negative line's answer is not the recording's empty string: {:?}",
        run.says
    );
    // The recorded cached past-end read: the negative read's fetch cached
    // the card, so the past-end line answers inline — no job queues — with
    // the EOF marker on the recorded wake.
    assert!(
        past.cache,
        "the recording's past-end read is no longer the cached one"
    );
    let outcome = run.start(
        &frame,
        script_item(past_item.as_u128(), Uuid::from_u128(FIX_PART_PAST)),
        fixture_script("past").as_bytes(),
        tx,
    );
    let RegionScriptOutcome::Started { sleep, .. } = &outcome else {
        panic!("the past-end read did not start: {outcome:?}");
    };
    let wake2 = past
        .wake_ms
        .expect("the recording names the past-end read's wake");
    assert!(
        (*sleep - (wake2 as f32) / 1000.0).abs() < 1e-6,
        "the past-end read's pause is not the recording's wake {wake2}: {sleep}"
    );
    match inbox.try_recv() {
        Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {}
        other => panic!("the cached past-end read queued a fetch: {other:?}"),
    }
    run.step_to(T0 + wake + wake2);
    let (channel, verdict) = past
        .said
        .clone()
        .expect("the recording carries the past-end verdict");
    assert_eq!(
        channel, 0,
        "the recording's past-end verdict is not on the chat channel"
    );
    run.wait_say(&verdict);
    run.drain();
    assert!(
        !run.says
            .iter()
            .any(|(_, s)| s.contains("mismatch") || s.contains("differs")),
        "the past-end line's answer is not the recording's EOF: {:?}",
        run.says
    );
    run.assert_quiet();
}
