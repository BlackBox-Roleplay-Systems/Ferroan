// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The P4.19f minimum-event-delay recording and the match against it.
//!
//! `fixtures/script-oracle/mindelay.txt` is written by `tools/script-oracle`
//! (P4.19): a real Phlox engine at the pin ran `fixtures/script-oracle/mindelay.lsl`
//! on a frozen engine clock moved by hand. The script sets `llMinEventDelay(0.5)`;
//! the load also posts the changed bits the script's start brings - the harness
//! rezzes with the region start's state source, which brings CHANGED_REGION_START -
//! and the arrival changed's handler start is the first handler start after the
//! floor was set, so it arms the 500 ms floor. A touch, a scale change and a
//! position change inside the window then stay queued on the script's own queue -
//! the stimuli arrive the way the region sends them (the scene's grab path, the
//! part's Scale setter, the group's AbsolutePosition setter) - and the floor's
//! heap wake delivers them in post order. The floor, the armed wake, the held
//! queue and the changed masks in the file are read from the engine's own state,
//! not written from the recorder's constants.
//!
//! P4.10 (Q244) implements the minimum event delay against this file, and its
//! expected values are the recording. The test below matches the file now: the
//! digest covers it, the script hash ties it to `mindelay.lsl`, the floor is
//! the engine's 500 ms and armed by the arrival changed's handler start, the
//! three stimuli queue in post order with the masks the scene posts
//! (Changed.SCALE 8, Changed.POSITION 32768), none runs inside the window, the
//! wake releases them on the pin's two-step schedule - 500 releasing the held
//! touch and the scale changed together, with the position changed held, and
//! 1000 releasing it - and the queue ends empty. That shape is the evidence for
//! TB258, the pin's bug that the wake's delivery does not arm the floor, so the
//! test compares the steps as records and not as one list of names: a delivery
//! spaced one floor apart, or released in a single step, fails here. The three
//! queued events also replay into [`EventQueue`] - the one class of observation
//! the Rust path makes from this file today - and the replay is compared with
//! the recording and the reference, not with itself: every recorded queue line
//! must be admitted as the recording says the engine queued it, the variant
//! each line maps to is taken from the pin extract's overflow list
//! (`fixtures/script-events/queue.txt`, written by `tools/event-queue-oracle`
//! from the pin's `QueueEvent` and `OverflowsQueueLimit`), and the queue the
//! Rust path is left with must be the depth the recording holds them at. That
//! match is the recording side of the acceptance.
//!
//! The acceptance check itself - the same source run on Ferroan's bound
//! engine, with the run compared to this file - is the pass rule of P4.10
//! (Q244), the row that implements the minimum event delay. The manager took
//! that decision in #513: the P4.19f row records the C# side, and "the Rust
//! match against that file is the pass rule of P4.10, which implements the
//! behavior" (TASKS.md P4.19f and P4.10). The run test below is that match:
//! `llMinEventDelay` is registered in the region start's engine environment
//! (`crates/ferroan-scripting/src/executor.cpp` `register_start_say`), the
//! recording's script opens as a region start carrying the recorded arrival
//! changed, the three stimuli post the way the scene raises them, and the
//! frozen region clock the test moves by hand - the pin's harness freezes
//! the engine clock the same way - walks the run through the recording's
//! window edge and its two delivery steps. The expected values are this
//! recording, not the C# lines the plan cites.

#![cfg(test)]

mod tests {
    use std::sync::{Arc, Mutex};

    use uuid::Uuid;

    use crate::events::{EVENT_QUEUE_DEPTH, EventQueue, Posted, PostedEvent};
    use crate::executor::{CHANGED_REGION_START, HostSay};
    use crate::routing::{EngineLayout, StartRouting};
    use crate::thread::{MIN_DELAY_EVENTS, RegionEvent, RegionNote, RegionSink, ScriptThread};

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn hex_bytes(hex: &str) -> Vec<u8> {
        hex.as_bytes()
            .chunks(2)
            .map(|pair| {
                let digit = |c: u8| match c {
                    b'0'..=b'9' => c - b'0',
                    b'a'..=b'f' => c - b'a' + 10,
                    _ => panic!("not hex: {}", String::from_utf8_lossy(pair)),
                };
                (digit(pair[0]) << 4) | digit(pair[1])
            })
            .collect()
    }

    /// One delivery step of the recording: the ms elapsed since the arrival
    /// changed's handler start armed the floor, the events the engine released
    /// in the step in completion order, and the queue the step left.
    struct Step {
        elapsed: u64,
        released: Vec<String>,
        queue: usize,
    }

    /// The parsed P4.19f recording. Both tests read the same file through the
    /// same parser, so the run-side acceptance and the recording side cannot
    /// disagree about what the file says.
    struct Recording {
        pin: String,
        engine: String,
        script_hash: String,
        floor: String,
        armed: Vec<String>,
        arrival: String,
        stimuli: Vec<(String, String, String)>,
        held_queue: Vec<(String, String, Option<String>)>,
        wakes: String,
        held: Vec<(u64, String, String)>,
        steps: Vec<Step>,
        events: Vec<String>,
        said: Vec<(i64, String)>,
        queue_left: String,
        runstate: String,
    }

    fn parse_recording(text: &str) -> Recording {
        let mut rec = Recording {
            pin: String::new(),
            engine: String::new(),
            script_hash: String::new(),
            floor: String::new(),
            armed: Vec::new(),
            arrival: String::new(),
            stimuli: Vec::new(),
            held_queue: Vec::new(),
            wakes: String::new(),
            held: Vec::new(),
            steps: Vec::new(),
            events: Vec::new(),
            said: Vec::new(),
            queue_left: String::new(),
            runstate: String::new(),
        };
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", revision] => rec.pin = (*revision).to_owned(),
                ["engine", name] => rec.engine = (*name).to_owned(),
                ["script", hash] => rec.script_hash = (*hash).to_owned(),
                ["floor", ms] => rec.floor = (*ms).to_owned(),
                ["floor", "armed", wait] => rec.armed.push((*wait).to_owned()),
                ["arrival", "changed", mask] => rec.arrival = (*mask).to_owned(),
                ["stimulus", n, name, "queued"] => {
                    rec.stimuli
                        .push(((*n).to_owned(), (*name).to_owned(), "queued".to_owned()))
                }
                ["queue", n, kind] => {
                    rec.held_queue
                        .push(((*n).to_owned(), (*kind).to_owned(), None))
                }
                ["queue", n, "CHANGED", mask] => rec.held_queue.push((
                    (*n).to_owned(),
                    "CHANGED".to_owned(),
                    Some((*mask).to_owned()),
                )),
                ["queue", left] => rec.queue_left = (*left).to_owned(),
                ["wake", "armed", n] => rec.wakes = (*n).to_owned(),
                ["held", ms, "queued", n] => rec.held.push((
                    ms.parse().expect("a ms"),
                    "queued".to_owned(),
                    (*n).to_owned(),
                )),
                ["held", ms, "ran", n] => {
                    rec.held
                        .push((ms.parse().expect("a ms"), "ran".to_owned(), (*n).to_owned()))
                }
                ["step", elapsed, "released", rest @ ..] => {
                    let split = rest
                        .iter()
                        .position(|w| *w == "queue")
                        .expect("a step ends with its queue count");
                    let released: Vec<String> = rest[..split]
                        .iter()
                        .map(|w| w.to_string())
                        .filter(|w| w != "none")
                        .collect();
                    rec.steps.push(Step {
                        elapsed: elapsed.parse().expect("an elapsed"),
                        released,
                        queue: rest[split + 1].parse().expect("a queue count"),
                    });
                }
                ["event", name, outcome] => rec.events.push(format!("{name} {outcome}")),
                ["said", channel, hex] => rec.said.push((
                    channel.parse().expect("a channel"),
                    String::from_utf8(hex_bytes(hex)).expect("the message bytes"),
                )),
                ["runstate", state] => rec.runstate = (*state).to_owned(),
                _ => panic!("unknown line in mindelay.txt: {line}"),
            }
        }
        rec
    }

    /// The digest is this set's own (`mindelay.sha256`, written by the
    /// oracle beside the recording, Q432), so the file either test reads
    /// is the pinned one and not an edited copy.
    fn digest_covers_recording(text: &str) {
        let digest = include_str!("../../../fixtures/script-oracle/mindelay.sha256");
        assert_eq!(sha256(text.as_bytes()), digest.trim());
    }
    /// P4.19f's minimum-event-delay recording against the row: a `touch` inside
    /// the window staying queued, and a scale or position `changed` staying
    /// queued too, until the floor's wake delivers them in order. The expected
    /// values are the recording; the row names the queued touch and the queued
    /// scale or position changed.
    #[test]
    fn the_min_delay_recording_matches_the_p4_19f_row() {
        let text = include_str!("../../../fixtures/script-oracle/mindelay.txt");
        let script = include_str!("../../../fixtures/script-oracle/mindelay.lsl");

        // The digest is this set's own (`mindelay.sha256`, written by the
        // oracle beside the recording, Q432), and the run is of this script.
        digest_covers_recording(text);

        let rec = parse_recording(text);

        // The run is the pin's Phlox on this script: the recorded revision is
        // the project's Pin10 (docs/REFERENCES.md), the checkout the oracle
        // runs, so the recording is tied to the reference record and not only
        // to its own shape.
        assert!(!rec.pin.is_empty(), "the recording names no pin");
        assert_eq!(rec.pin, "7dbaf74dd6d4c520d31875b7e37a31fade29323a");
        assert_eq!(rec.engine, "InWorldz.Phlox");
        assert_eq!(rec.script_hash, sha256(script.as_bytes()).as_str());

        // The script sets the floor and carries the two handlers the row names.
        assert!(script.contains("llMinEventDelay(0.5)"));
        assert!(script.contains("touch_start(integer number)"));
        assert!(script.contains("changed(integer mask)"));

        // The floor: the engine holds 500 ms after state_entry, and the floor
        // applies from the next handler start on - the arrival changed's handler
        // start, the script's own start's changed bits (the harness rezzes with
        // the region start's state source, which brings CHANGED_REGION_START,
        // 1024), armed it 500 ms out. The recorded arming is the offset from
        // the frozen clock, not the machine's raw time.
        assert_eq!(
            rec.floor, "500",
            "the engine's floor is not the 500 ms of llMinEventDelay(0.5)"
        );
        assert_eq!(
            rec.armed,
            ["500".to_owned()],
            "the floor is not armed 500 ms out by the arrival changed's handler start"
        );
        assert_eq!(
            rec.arrival, "1024",
            "the script's start did not bring the region start's changed bit (CHANGED_REGION_START)"
        );

        // The three stimuli, in post order, each staying queued inside the
        // window: a touch, a scale change and a position change.
        assert_eq!(
            rec.stimuli,
            [
                ("1".to_owned(), "touch".to_owned(), "queued".to_owned()),
                ("2".to_owned(), "scale".to_owned(), "queued".to_owned()),
                ("3".to_owned(), "position".to_owned(), "queued".to_owned())
            ],
            "the stimuli are not the row's touch and scale or position changed, all queued"
        );

        // The held queue, front first, as the engine holds it: the touch, then
        // the changed events carrying the masks the scene posts - Changed.SCALE
        // 8 for the scale change and Changed.POSITION 32768 for the position
        // change. YEngine drops a scale-only or position-only changed inside
        // the window; Phlox queues them, and this is the recording of that.
        assert_eq!(
            rec.held_queue,
            [
                ("1".to_owned(), "TOUCH_START".to_owned(), None),
                ("2".to_owned(), "CHANGED".to_owned(), Some("8".to_owned())),
                (
                    "3".to_owned(),
                    "CHANGED".to_owned(),
                    Some("32768".to_owned())
                ),
            ],
            "the held queue is not the three stimuli in post order with their masks"
        );

        // What the Rust path produces from this file: the events the recording
        // shows the engine holding, replayed into EventQueue, and the replay is
        // compared with the recording and the reference, not with itself. Every
        // recorded queue line is a post the engine queued - the stimuli lines
        // say so and the window holds them - so the Rust queue must admit each
        // one, and the queue it is left with must be the depth the recording
        // holds them at. The variant each line maps to is not chosen here: the
        // pin extract below decides, so a recording that queues one of the four
        // kinds Phlox keeps past the depth maps to that kind's variant, and a
        // kind outside the list - a touch, a changed - is an ordinary post. A
        // Rust queue that refuses a held event, the way YEngine drops a changed
        // inside the window, or that keeps fewer than the recording does, fails
        // here.
        let extract = include_str!("../../../fixtures/script-events/queue.txt");
        let extract_digest = include_str!("../../../fixtures/script-events/queue.sha256");
        assert_eq!(sha256(extract.as_bytes()), extract_digest.trim());
        let mut extract_pin = None;
        let mut overflow: Vec<&str> = Vec::new();
        for line in extract.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", revision] => extract_pin = Some(*revision),
                ["overflow", kinds @ ..] => overflow = kinds.to_vec(),
                _ => {}
            }
        }
        assert_eq!(
            extract_pin,
            Some(rec.pin.as_str()),
            "the queue extract is not at the recording's pin"
        );
        assert!(!overflow.is_empty(), "the extract names no overflow kinds");
        let held_count = rec
            .held
            .iter()
            .find(|(_, what, _)| *what == "queued")
            .map(|(_, _, count)| count.parse::<usize>().expect("a held count"))
            .expect("the recording names no window edge");
        assert_eq!(
            rec.held_queue.len(),
            held_count,
            "the queue lines are not the events the recording holds at the window's edge"
        );
        let mut queue = EventQueue::new();
        for (n, kind, _) in &rec.held_queue {
            let posted = posted_for(kind, &overflow);
            assert!(
                queue.push(PostedEvent::new(posted)),
                "Phlox queued {n} {kind}, the Rust queue refused it"
            );
        }
        assert_eq!(
            queue.len(),
            held_count,
            "the Rust queue is not left at the depth the recording holds them at"
        );

        // One heap wake, armed for the held events (TrackMinDelayWake), and one
        // ms before the floor expires nothing has run and nothing left.
        assert_eq!(
            rec.wakes, "1",
            "the held window armed no wake or more than one"
        );
        assert_eq!(
            rec.held,
            [
                (499, "queued".to_owned(), "3".to_owned()),
                (499, "ran".to_owned(), "0".to_owned())
            ],
            "the window did not hold all three until its expiry"
        );

        // The delivery, step by step as the engine recorded it, and not as one
        // flattened list of names: the pin's schedule is two steps. At the
        // floor's expiry (500) the wake releases the held touch and the scale
        // changed together - they start at the same instant because the wake's
        // delivery does not arm the floor, which is TB258 - and leaves the
        // position changed queued; one floor later (1000) the second wake
        // releases it. Comparing the records is what makes that shape the
        // recording, so a delivery that released all three at 500, or spaced
        // the three one floor apart, fails here the way a dropped or reordered
        // event does.
        let schedule: Vec<String> = rec
            .steps
            .iter()
            .map(|s| format!("{} [{}] queue {}", s.elapsed, s.released.join(" "), s.queue))
            .collect();
        assert_eq!(
            schedule,
            [
                "500 [TOUCH_START CHANGED] queue 1",
                "1000 [CHANGED] queue 0"
            ],
            "the delivery is not the pin's two steps: 500 releasing the touch and the scale changed with the position changed held, then 1000 releasing it"
        );

        // The event trace: the script's start (state_entry and its arrival
        // changed) and the three held events all ran, in order, and nothing
        // was dropped.
        assert_eq!(
            rec.events,
            [
                "STATE_ENTRY ran",
                "CHANGED ran",
                "TOUCH_START ran",
                "CHANGED ran",
                "CHANGED ran",
            ],
            "the event trace is not the script's start and the three held events, all run"
        );

        // The script's own says: the entry, the arrival changed reading the
        // region start's bit, the held touch's, and the two held changed
        // handlers reading the masks the scene posted - 8 for the scale change,
        // 32768 for the position change.
        assert_eq!(
            rec.said.len(),
            5,
            "the script said more than the five handler lines"
        );
        assert!(
            rec.said.iter().all(|(channel, _)| *channel == 0),
            "a line is not the script's own on channel 0"
        );
        let messages: Vec<String> = rec
            .said
            .iter()
            .map(|(_, message)| message.clone())
            .collect();
        let expected: Vec<String> = vec![
            "entry".to_string(),
            format!("changed {}", rec.arrival),
            "touch 1".to_string(),
            "changed 8".to_string(),
            "changed 32768".to_string(),
        ];
        assert_eq!(
            messages, expected,
            "the handlers did not read the events in order with the scene's masks"
        );

        assert_eq!(rec.queue_left, "0", "the script's queue is not empty");
        assert_eq!(rec.runstate, "Waiting", "the script did not end waiting");
    }

    /// The variant the reference gives a recorded queue kind. The pin extract
    /// (`fixtures/script-events/queue.txt`, digest-checked above, written by
    /// `tools/event-queue-oracle` from the pin's `QueueEvent` and its
    /// `OVERFLOWABLE_EVENTS`, and the scheduler's `OverflowsQueueLimit`) names
    /// the four kinds Phlox keeps past the depth, and `Posted` names a variant
    /// for each of them. A kind outside that list is an ordinary post - a
    /// touch or a changed, which the pin queues inside the window like any
    /// other event. The list decides; nothing here chooses a variant.
    fn posted_for(kind: &str, overflow: &[&str]) -> Posted {
        if !overflow.contains(&kind) {
            return Posted::Ordinary;
        }
        match kind {
            "ON_REZ" => Posted::OnRez,
            "STATE_ENTRY" => Posted::StateEntry,
            "STATE_EXIT" => Posted::StateExit,
            "TIMER" => Posted::Timer,
            other => panic!("the extract keeps {other} past the depth, no variant names it"),
        }
    }

    fn item(id: u128) -> Uuid {
        Uuid::from_u128(id)
    }

    /// One run-side test asset id, apart from the thread tests' item ids.
    /// The engine does not read it; a kill would name it (Q336).
    fn asset(id: u128) -> Uuid {
        Uuid::from_u128(0xA000_0000_0000_0000_0000_0000_0000_0000 + id)
    }

    /// The routing the region-start tests hand the script thread, in the
    /// shape `thread.rs`'s `test_routing` gives: no stored choice, on a
    /// region with the shipped ini's layout (Phlox the default, both engines
    /// loaded, no saved state). The sources here carry no `//YEngine:`
    /// header, so a compile failure stays an ordinary error.
    fn test_routing() -> StartRouting {
        StartRouting {
            object: Uuid::nil(),
            flags: 0,
            layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
        }
    }

    /// One running region start on the frozen region clock at zero, with a
    /// sink collecting every say: what the hold-behavior tests below run
    /// on.
    fn fresh_run(source: &[u8]) -> (ScriptThread, Uuid, Arc<Mutex<Vec<HostSay>>>) {
        let notes = Arc::new(Mutex::new(Vec::<HostSay>::new()));
        let collector = Arc::clone(&notes);
        let sink: RegionSink = Box::new(move |note| match note {
            RegionNote::Says(says) => collector.lock().expect("the notes lock").extend(says),
            // The ran list rides the notes the way P4.6's handover gives
            // it; the trace readout carries the run's events, so the note
            // is taken and dropped here.
            RegionNote::Ran(_) => {}
            other => panic!("the run produced a note that is not says or ran: {other:?}"),
        });
        let thread = ScriptThread::start().expect("the script thread starts");
        thread.set_region_clock(Some(0)).expect("the clock is set");
        thread
            .region_start(
                item(901),
                asset(901),
                source,
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .expect("the region start runs");
        (thread, item(901), notes)
    }

    fn texts(says: &[HostSay]) -> Vec<String> {
        says.iter()
            .map(|say| String::from_utf8(say.message.clone()).expect("the message bytes"))
            .collect()
    }

    /// P4.10's acceptance: the recording's script, run on Ferroan's bound
    /// engine on a clock the test moves by hand, matched line by line against
    /// `fixtures/script-oracle/mindelay.txt`. The run is not a round trip
    /// through Ferroan's own expectations: every value compared here is read
    /// from the file the pin's engine wrote, and the digest check ties the
    /// file to the pinned recording set. What the run must reproduce is the
    /// pin's whole schedule - the floor `llMinEventDelay(0.5)` leaves and the
    /// arrival changed's start arms it at the frozen clock, the three stimuli
    /// queued inside the window with the scene's masks, the one heap wake,
    /// nothing running a millisecond before expiry, and the two-step
    /// delivery: the wake releasing the held touch and the scale changed at
    /// the same instant (TB258 — the wake's delivery does not arm the floor)
    /// with the position changed held to the next floor, then released one
    /// floor later, the queue ending empty with the session waiting and the
    /// five handler lines said in order.
    #[test]
    fn the_min_delay_run_matches_the_p4_19f_recording() {
        let text = include_str!("../../../fixtures/script-oracle/mindelay.txt");
        let script = include_str!("../../../fixtures/script-oracle/mindelay.lsl");
        digest_covers_recording(text);
        let rec = parse_recording(text);
        assert_eq!(rec.pin, "7dbaf74dd6d4c520d31875b7e37a31fade29323a");
        assert_eq!(rec.engine, "InWorldz.Phlox");
        assert_eq!(rec.script_hash, sha256(script.as_bytes()));

        // The stimuli the run posts, in the recording's post order, each the
        // event the scene raises: the grab path's touch, and the part's Scale
        // and the group's AbsolutePosition setters' changed carrying the
        // recording's masks.
        let stimuli: Vec<RegionEvent> = rec
            .held_queue
            .iter()
            .map(|(_, kind, mask)| match (kind.as_str(), mask.as_deref()) {
                ("TOUCH_START", None) => RegionEvent::TouchStart,
                ("CHANGED", Some(mask)) => RegionEvent::Changed(mask.parse().expect("a mask")),
                (other, _) => panic!("the recording holds a kind the run cannot post: {other}"),
            })
            .collect();
        assert_eq!(
            stimuli.len(),
            rec.stimuli.len(),
            "the recording's stimulus lines and queue lines disagree"
        );

        // The load: the recording's script as a region start carrying the
        // recorded arrival changed, the way the harness rezzed it, on the
        // clock the test moves by hand (the pin's harness freezes the engine
        // clock the same way): zero through the start and the posts.
        let (mut thread, item, notes) = fresh_run(script.as_bytes());
        assert_eq!(
            rec.arrival.parse::<i32>().expect("a mask"),
            CHANGED_REGION_START,
            "the run did not open with the recording's arrival changed"
        );

        // The settle: the floor `llMinEventDelay(0.5)` left and the deadline
        // the arrival changed's handler start armed it to - the recording's
        // `floor` and `floor armed` (the harness reads the arming as the
        // deadline's offset from the frozen clock, which is zero here).
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.floor_ms,
            rec.floor.parse::<u64>().expect("a floor"),
            "the run's floor is not the engine's"
        );
        assert_eq!(
            delay.next_allowed_on,
            rec.armed[0].parse::<u64>().expect("an arming"),
            "the floor is not armed the way the recording reads it"
        );
        let settled = delay.events.len();

        // The three stimuli, in the recording's post order.
        for event in &stimuli {
            thread
                .region_post(item, *event)
                .expect("the post is accepted");
        }
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.wakes,
            rec.wakes.parse::<usize>().expect("a wake count"),
            "the held window did not arm the wakes the recording armed"
        );
        assert_eq!(
            delay.held, stimuli,
            "the held queue is not the stimuli in post order with the scene's masks"
        );

        // The window's edge: one millisecond before expiry, everything is
        // still held and nothing ran (`held 499 queued 3`, `held 499 ran 0`).
        let edge = rec
            .held
            .iter()
            .find(|(_, what, _)| *what == "queued")
            .expect("the recording names no window edge");
        let ran_at_edge = rec
            .held
            .iter()
            .find(|(_, what, _)| *what == "ran")
            .expect("the recording names no window ran count");
        thread
            .set_region_clock(Some(edge.0))
            .expect("the pump runs");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.held.len(),
            edge.2.parse::<usize>().expect("a held count"),
            "the window did not hold every stimulus"
        );
        assert_eq!(
            delay.events.len(),
            settled + ran_at_edge.2.parse::<usize>().expect("a ran count"),
            "the window ran events"
        );

        // The delivery, step by step as the engine recorded it: each step's
        // released events are the trace lines the step added, in completion
        // order, and the queue the step left is the held depth after it.
        assert_eq!(
            rec.steps.len(),
            2,
            "the recording's schedule is not two steps"
        );
        let mut ran = settled;
        for step in &rec.steps {
            thread
                .set_region_clock(Some(step.elapsed))
                .expect("the pump runs");
            let delay = thread
                .region_delay(item)
                .expect("the readout")
                .expect("the session is held");
            let released: Vec<String> = delay.events[ran..]
                .iter()
                .map(|(name, ran)| {
                    assert!(*ran, "the step released an event that did not run");
                    name.clone()
                })
                .collect();
            assert_eq!(
                released, step.released,
                "the step at {} did not release the events the engine released",
                step.elapsed
            );
            assert_eq!(
                delay.held.len(),
                step.queue,
                "the step at {} did not leave the queue the engine left",
                step.elapsed
            );
            ran += released.len();
        }

        // The end state: the queue empty as the recording's `queue` line
        // reads, the session waiting, the whole trace the recording's event
        // lines, and the five handler says on channel 0 with the recording's
        // bytes - the entry, the arrival changed reading the region start's
        // bit, the held touch's, and the two held changed reading the masks.
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(
            delay.held.is_empty(),
            "the run's queue is not empty at the end"
        );
        assert_eq!(
            delay.held.len(),
            rec.queue_left.parse::<usize>().expect("a queue count"),
            "the queue the run ends with is not the recording's"
        );
        assert_eq!(
            delay.waiting,
            rec.runstate == "Waiting",
            "the session is not in the runstate the recording reads"
        );
        let trace: Vec<String> = delay
            .events
            .iter()
            .map(|(name, ran)| format!("{name} {}", if *ran { "ran" } else { "dropped" }))
            .collect();
        assert_eq!(
            trace, rec.events,
            "the run's event trace is not the recording's"
        );
        assert_eq!(
            delay.floor_ms,
            rec.floor.parse::<u64>().expect("a floor"),
            "the run's floor is not the engine's at the end"
        );
        let says = notes.lock().expect("the notes lock");
        assert_eq!(
            says.len(),
            rec.said.len(),
            "the run said a different number of lines than the engine recorded"
        );
        for (got, want) in says.iter().zip(&rec.said) {
            assert_eq!(
                i64::from(got.channel),
                want.0,
                "a say is not on the recorded channel"
            );
            assert_eq!(
                String::from_utf8(got.message.clone()).expect("the message bytes"),
                want.1,
                "a say's message is not the recorded bytes"
            );
        }
        drop(says);
        thread.stop().expect("the thread stops");
    }

    /// A post the current state handles nothing for is dropped, not queued:
    /// the pin's delivery loop looks the handler up before every branch
    /// (`FindEventHandler` null, `PhloxExecutionScheduler.cs` 1810-1812 at
    /// Pin10 `7dbaf74dd6`), and a drop there leaves no queue entry, no wake
    /// and no trace line. The recording's script handles both stimuli, so
    /// this is the row's delivery rule where the recording does not reach.
    #[test]
    fn a_post_the_state_does_not_handle_is_dropped() {
        let source = b"default { touch_start(integer n) { llSay(0, \"touch \" + (string)n); } }";
        let (mut thread, item, notes) = fresh_run(source);
        thread
            .region_post(item, RegionEvent::Changed(8))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(delay.held.is_empty(), "a handlerless changed was queued");
        assert_eq!(delay.wakes, 0, "a handlerless post armed a wake");
        assert!(
            delay.events.is_empty(),
            "a handlerless post left a trace line"
        );
        assert!(notes.lock().expect("the notes lock").is_empty());
        // The touch the state does handle delivers at once: no floor, no
        // window, the pin's `StartEvent` (3138-3152).
        thread
            .region_post(item, RegionEvent::TouchStart)
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(
            delay.held.is_empty(),
            "a handled touch was held with no floor"
        );
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["touch 1"],
            "the delivered touch did not say the pin's detected count"
        );
        assert_eq!(
            delay.events,
            [("TOUCH_START".to_owned(), true)],
            "the delivered touch did not trace"
        );
        thread.stop().expect("the thread stops");
    }

    /// A floor of zero is no floor: `llMinEventDelay(0)` sets none and clears
    /// the armed deadline (`SetMinEventDelay`'s `ms == 0` branch,
    /// `PhloxExecutionScheduler.cs` 3183-3185 at Pin10 `7dbaf74dd6`), so a
    /// post delivers at once with nothing held and no wake.
    #[test]
    fn a_zero_floor_holds_nothing() {
        let source = b"default {\
             state_entry() { llMinEventDelay(0.0); }\
             changed(integer mask) { llSay(0, \"changed \" + (string)mask); }\
         }";
        let (mut thread, item, notes) = fresh_run(source);
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(delay.floor_ms, 0, "a zero floor left a floor");
        assert_eq!(delay.next_allowed_on, 0, "a zero floor armed a deadline");
        thread
            .region_post(item, RegionEvent::Changed(8))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(delay.held.is_empty(), "a zero floor held the post");
        assert_eq!(delay.wakes, 0, "a zero floor armed a wake");
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["changed 1024", "changed 8"],
            "the post did not deliver at once"
        );
        thread.stop().expect("the thread stops");
    }

    /// A floor cleared after being armed: the arrival changed's start sees the
    /// 500 ms floor and arms it, then the handler clears it — the pin's
    /// `ms == 0` branch takes the armed deadline with it (3183-3185), and a
    /// post delivers at once. Without the clear the deadline stays armed and
    /// the post is held behind a wake that never comes.
    #[test]
    fn a_cleared_floor_clears_its_deadline() {
        let source = b"default {\
             state_entry() { llMinEventDelay(0.5); }\
             changed(integer mask) { llMinEventDelay(0.0); llSay(0, \"changed \" + (string)mask); }\
         }";
        let (mut thread, item, notes) = fresh_run(source);
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(delay.floor_ms, 0, "the cleared floor left a floor");
        assert_eq!(
            delay.next_allowed_on, 0,
            "the cleared floor left its deadline armed"
        );
        thread
            .region_post(item, RegionEvent::Changed(8))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(delay.held.is_empty(), "the cleared floor held the post");
        assert_eq!(delay.wakes, 0, "the cleared floor armed a wake");
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["changed 1024", "changed 8"],
            "the post did not deliver at once"
        );
        thread.stop().expect("the thread stops");
    }

    /// The trace log's cap: a session whose events all deliver past the cap
    /// keeps [`MIN_DELAY_EVENTS`] lines and counts the rest as dropped
    /// (`events_dropped`), the readout shape `script.perms-events` gives a
    /// permission session's log. The cap is Ferroan's own — Pin10 has no such
    /// log — so the bound reports through `script.min-delay-events`
    /// (docs/LIMITS.md) and nothing is lost but the lines past it.
    #[test]
    fn the_trace_log_stops_at_its_cap() {
        let source = b"default { changed(integer mask) { } }";
        let (mut thread, item, _notes) = fresh_run(source);
        // The arrival changed's handler already traced one line at settle;
        // the posts below fill the cap and run past it.
        let settled = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held")
            .events
            .len();
        assert_eq!(settled, 1, "the settle did not trace the arrival changed");
        for i in 0..(MIN_DELAY_EVENTS as u32 + 6) {
            thread
                .region_post(item, RegionEvent::Changed(i as i32))
                .expect("the post is accepted");
        }
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.events.len(),
            MIN_DELAY_EVENTS,
            "the trace log ran past its cap"
        );
        assert_eq!(
            delay.events_dropped,
            (settled as u64) + 70 - MIN_DELAY_EVENTS as u64,
            "the trace log did not count the lines past its cap"
        );
        assert!(delay.held.is_empty(), "the capped deliveries were held");
        thread.stop().expect("the thread stops");
    }

    /// A paused parcel's stimuli are dropped: the pin's delivery loop drops
    /// everything a disabled script hears (`!Enabled`,
    /// `PhloxExecutionScheduler.cs` 1801-1805 at Pin10 `7dbaf74dd6`) — a
    /// paused session keeps the events its own start brings and answers
    /// nothing the scene posts.
    #[test]
    fn a_paused_session_drops_its_stimuli() {
        let source =
            b"default { changed(integer mask) { llSay(0, \"changed \" + (string)mask); } }";
        let notes = Arc::new(Mutex::new(Vec::<HostSay>::new()));
        let collector = Arc::clone(&notes);
        let sink: RegionSink = Box::new(move |note| match note {
            RegionNote::Says(says) => collector.lock().expect("the notes lock").extend(says),
            other => panic!("the run produced a note that is not says: {other:?}"),
        });
        let mut thread = ScriptThread::start().expect("the script thread starts");
        thread.set_region_clock(Some(0)).expect("the clock is set");
        thread
            .region_start(
                item(902),
                asset(902),
                source,
                CHANGED_REGION_START,
                false,
                sink,
                test_routing(),
                None,
            )
            .expect("the paused start is compiled and queued");
        thread
            .region_post(item(902), RegionEvent::TouchStart)
            .expect("the post is accepted");
        thread
            .region_post(item(902), RegionEvent::Changed(8))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item(902))
            .expect("the readout")
            .expect("the session is held");
        assert!(delay.held.is_empty(), "a paused session queued a stimulus");
        assert_eq!(delay.wakes, 0, "a paused session armed a wake");
        assert!(
            delay.events.is_empty(),
            "a paused session traced a stimulus"
        );
        assert!(!delay.waiting, "a paused session reads waiting");
        assert!(
            notes.lock().expect("the notes lock").is_empty(),
            "a paused session ran a stimulus"
        );
        assert!(
            thread
                .region_state(item(902))
                .expect("the state")
                .expect("the session is held")
                .paused,
            "the session does not read paused"
        );
        thread.stop().expect("the thread stops");
    }

    /// A state change takes the held events with it: the pin's
    /// `StateChangePrep` clears the event queue (`RuntimeState.cs` 520-537 at
    /// Pin10 `7dbaf74dd6`), so the events a window held are gone when a
    /// delivered handler changes state. The floor and its deadline stay —
    /// the prep touches neither — and the new state's own entry start arms
    /// the floor as any handler start does (`ArmMinDelay` 3162-3167), so the
    /// next post waits behind the new deadline's wake.
    #[test]
    fn a_state_change_clears_the_held_events() {
        let source = b"\
default {
    state_entry() { llMinEventDelay(0.5); llSay(0, \"entry\"); }
    changed(integer mask) {
        llSay(0, \"one \" + (string)mask);
        if (mask == 8) { state two; }
    }
}
state two {
    state_entry() { llSay(0, \"two\"); }
    changed(integer mask) { llSay(0, \"two changed \" + (string)mask); }
}";
        let (mut thread, item, notes) = fresh_run(source);
        thread
            .region_post(item, RegionEvent::Changed(8))
            .expect("the post is accepted");
        thread
            .region_post(item, RegionEvent::Changed(32768))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.held,
            [RegionEvent::Changed(8), RegionEvent::Changed(32768)],
            "the window did not hold both stimuli"
        );
        // The wake delivers the scale changed, whose handler changes state:
        // the position changed it was holding is gone with the queue the
        // prep clears, and the new state's entry ran at the same instant,
        // arming the floor the entry start saw.
        thread.set_region_clock(Some(500)).expect("the pump runs");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(
            delay.held.is_empty(),
            "the state change left the held events"
        );
        assert_eq!(
            delay.next_allowed_on, 1000,
            "the new state's entry start did not arm the floor"
        );
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["entry", "one 1024", "one 8", "two"],
            "the state change did not run in the delivery's drive"
        );
        // The next post meets the new state's handler, held behind the
        // deadline the entry start armed.
        thread
            .region_post(item, RegionEvent::Changed(32768))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.held,
            [RegionEvent::Changed(32768)],
            "the new state's handler did not hold the post"
        );
        assert_eq!(delay.wakes, 1, "the hold did not arm the wake");
        thread.set_region_clock(Some(1000)).expect("the pump runs");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(delay.held.is_empty(), "the second wake did not deliver");
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["entry", "one 1024", "one 8", "two", "two changed 32768"],
            "the new state's handler did not read the held event"
        );
        assert_eq!(
            delay.events.len(),
            5,
            "the trace is not the five handlers that ran"
        );
        thread.stop().expect("the thread stops");
    }

    /// A post that arrives while the session sleeps queues for its next idle
    /// drive: the pin's pending-event pump queues the event of a script that
    /// is neither waiting nor suspended (the `else` branch, 1862-1864 at Pin10
    /// `7dbaf74dd6`) and arms no wake; the idle drive then delivers it through
    /// the drain, whose floor check finds the window expired and runs it at
    /// once — a handler that sleeps inside the delivery parks the drain and
    /// resumes it from the session's own wake.
    #[test]
    fn a_post_during_a_sleep_queues_for_the_idle_drain() {
        let source = b"default {\
             state_entry() { llMinEventDelay(0.5); llSay(0, \"entry\"); }\
             changed(integer mask) { llSleep(1.0); llSay(0, \"changed \" + (string)mask); }\
         }";
        let (mut thread, item, notes) = fresh_run(source);
        // The open drive ran state_entry, then the arrival changed's handler
        // parked on its sleep: the session is neither idle nor done.
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(!delay.waiting, "the sleeping session reads waiting");
        assert!(delay.held.is_empty());
        assert_eq!(delay.floor_ms, 500);
        // The post during the sleep queues, with no wake: the pin's else
        // branch, not the minimum-delay hold.
        thread
            .region_post(item, RegionEvent::Changed(8))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.held,
            [RegionEvent::Changed(8)],
            "the post during the sleep was not queued"
        );
        assert_eq!(delay.wakes, 0, "the queued post armed a wake");
        // The sleep's wake resumes the arrival changed; when it finishes, the
        // drain delivers the queued post — outside the window by then — and
        // the delivered handler's own sleep parks the drain until its wake.
        thread.set_region_clock(Some(1000)).expect("the pump runs");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(
            delay.held.is_empty(),
            "the drain did not deliver the queued post"
        );
        assert!(
            !delay.waiting,
            "the delivered handler's sleep leaves the session waiting"
        );
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["entry", "changed 1024"],
            "the arrival changed did not finish at its sleep's wake"
        );
        thread.set_region_clock(Some(2000)).expect("the pump runs");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(delay.held.is_empty());
        assert!(delay.waiting, "the session did not end waiting");
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["entry", "changed 1024", "changed 8"],
            "the queued post did not run to its end"
        );
        assert_eq!(
            delay.events.len(),
            3,
            "the trace is not the three handlers that ran"
        );
        thread.stop().expect("the thread stops");
    }

    /// A listen the scene posts inside the window waits behind the window's
    /// wake like the pin's single queue holds it, and the expiry delivers it
    /// with the held changed: the region's posted queue is the session's own
    /// (P4.6), apart from the held window, and a post that arrived inside
    /// the window had its pending mark ride the MinDelay entry the heap
    /// consumes — the wake's delivery re-schedules the session for its
    /// posted head, and the nudge behind it covers an expiry that finds the
    /// window empty. The test pins the timing: nothing of the listen runs
    /// inside the window, and at the expiry the held changed and the listen
    /// both run, the listen tracing its honest name.
    #[test]
    fn a_listen_posted_inside_the_window_waits_for_the_wake() {
        let source = b"default {\
             state_entry() { llMinEventDelay(0.5); }\
             listen(integer channel, string name, key id, string message) { llSay(0, \"listen \" + message); }\
             changed(integer mask) { llSay(0, \"changed \" + (string)mask); }\
         }";
        let (mut thread, item, notes) = fresh_run(source);
        // The window holds the changed post behind its wake, and the
        // listen's pending mark rides that same wake: nothing new runs
        // before the expiry.
        thread
            .region_post(item, RegionEvent::Changed(8))
            .expect("the post is accepted");
        thread
            .post_listen(item, 0, b"speaker", [7u8; 16], b"hi")
            .expect("the listen posts");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.held,
            [RegionEvent::Changed(8)],
            "the window does not hold the changed post"
        );
        assert_eq!(delay.wakes, 1, "the window did not arm its wake");
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["changed 1024"],
            "something ran inside the window"
        );
        // The wake delivers the held changed (TB258's exempt start), and
        // the nudge makes the session runnable for the posted listen: both
        // run at the expiry, and the listen traces its honest name.
        thread.set_region_clock(Some(500)).expect("the pump runs");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(delay.held.is_empty(), "the window did not end empty");
        assert_eq!(delay.wakes, 0, "the expired wake stayed on the heap");
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["changed 1024", "changed 8", "listen hi"],
            "the wake did not deliver the listen behind the held changed"
        );
        assert_eq!(
            delay.events,
            [
                ("STATE_ENTRY".to_owned(), true),
                ("CHANGED".to_owned(), true),
                ("CHANGED".to_owned(), true),
                ("LISTEN".to_owned(), true),
            ],
            "the trace is not the four handlers that ran"
        );
        thread.stop().expect("the thread stops");
    }

    /// The held queue's depth gate: the region post's flood pre-check, the
    /// pin's `queueDepth >= MAX_EVENT_QUEUE_DEPTH && !OverflowsQueueLimit`
    /// (`ProcessEventQueue` 1820-1833 at Pin10 `7dbaf74dd6`), gates a post
    /// before any branch runs it, and the held queue reports the refusal on
    /// `script.event-queue` — the bound that id names, the same queue depth
    /// and report the ordinary event queue uses (`HeldQueue` wraps an
    /// `EventQueue`). A session parked on a sleep never goes idle, so every
    /// post queues: the queue fills to `EVENT_QUEUE_DEPTH` and the post past
    /// it is refused, leaving the queue unchanged and running nothing.
    #[test]
    fn the_held_queue_refuses_a_post_past_its_depth() {
        let source = b"default {\
             changed(integer mask) { llSleep(100.0); llSay(0, \"changed \" + (string)mask); }\
         }";
        let (mut thread, item, notes) = fresh_run(source);
        // The arrival changed parked on its sleep, so the session is not idle
        // and nothing delivers while the clock stands still.
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(
            delay.held.is_empty(),
            "the parked session started with a held event"
        );
        for _ in 0..EVENT_QUEUE_DEPTH {
            thread
                .region_post(item, RegionEvent::Changed(8))
                .expect("the post is accepted");
        }
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.held.len(),
            EVENT_QUEUE_DEPTH,
            "the held queue did not fill to its depth"
        );
        // The post past the depth: the gate refuses it. The refusal is the
        // queue's (reported on `script.event-queue`, whose count this process
        // shares with every other queue, so the queue's own length is the
        // observable here), and the post runs nothing.
        thread
            .region_post(item, RegionEvent::Changed(16))
            .expect("a refused post is still accepted by the scheduler");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.held.len(),
            EVENT_QUEUE_DEPTH,
            "a post past the depth entered the queue"
        );
        assert!(
            texts(&notes.lock().expect("the notes lock")).is_empty(),
            "a queued or refused post ran"
        );
        thread.stop().expect("the thread stops");
    }

    /// The argument clamp's saturation bound, as the independent review
    /// measured it: the pin runs on net10.0 (`Directory.Build.props` 3,
    /// `global.json` SDK 10.0.113), and from .NET 9 on x64 its
    /// `(int)(seconds * 1000f)` cast (`PhloxExecutionScheduler.cs` 3183)
    /// saturates — the pin's own note of the conversion is `LslConvert.cs`
    /// 17-18, and the probe recorded in
    /// [docs/found/Q244.md](../../../docs/found/Q244.md) measured 2147483647
    /// for 1.0e9 and for +infinity and 0 for NaN on .NET 10.0.15. A billion
    /// seconds is 1e12 ms, past the int range, so the floor saturates to
    /// 2147483647 — about 24.8 days — the arrival changed's start arms the
    /// deadline at the frozen clock, and the next post is held behind the
    /// one heap wake instead of delivering at once. The shim clamps a
    /// double past the float range before narrowing it, and the readout
    /// clamps the shim's int to the non-negative range (`executor.rs`
    /// `read_drive`), so 2147483647 reaches the scheduler intact. A
    /// regression that answers the replaced no-floor rule — the floor stays
    /// zero and the post delivers at once — or one that drops the seconds-
    /// to-milliseconds conversion, turns the test red. The at-or-below-zero
    /// bound `a_zero_floor_holds_nothing` covers beside it.
    #[test]
    fn an_out_of_range_floor_argument_saturates_the_floor() {
        let source = b"default {\
             state_entry() { llMinEventDelay(1.0e9); }\
             changed(integer mask) { llSay(0, \"changed \" + (string)mask); }\
         }";
        let (mut thread, item, notes) = fresh_run(source);
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.floor_ms, 2147483647,
            "a past-int-range floor argument did not saturate"
        );
        assert_eq!(
            delay.next_allowed_on, 2147483647,
            "the saturated floor did not arm the deadline at the arrival start"
        );
        thread
            .region_post(item, RegionEvent::Changed(8))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.held.len(),
            1,
            "the saturated floor did not hold the post"
        );
        assert_eq!(delay.wakes, 1, "the held post did not arm one wake");
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["changed 1024"],
            "the saturated floor delivered the post inside the window"
        );
        thread.stop().expect("the thread stops");
    }

    /// The two non-finite arguments, each made at run time because the
    /// Phlox compiler cannot compile a float literal that saturates to an
    /// infinity (`int.txt`'s rule, and its cases build them the same way):
    /// +infinity saturates like any past-range product and holds its post
    /// behind the one wake, and NaN sets no floor — the pin's saturating
    /// cast answers 0 for NaN (measured, the found doc's bullet) — so its
    /// post delivers at once. With the saturated case above, the three pin
    /// the clamp's answers: an implementation that kept the replaced
    /// no-floor rule fails the first two's floor, one that special-cased
    /// finite products fails the second, and one that saturated NaN fails
    /// the third.
    #[test]
    fn infinite_and_nan_floor_arguments_answer_as_the_pin_does() {
        let source = b"default {\
             state_entry() { llMinEventDelay(llPow(0.0, -1.0)); }\
             changed(integer mask) { llSay(0, \"changed \" + (string)mask); }\
         }";
        let (mut thread, item, notes) = fresh_run(source);
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.floor_ms, 2147483647,
            "an infinite floor argument did not saturate"
        );
        thread
            .region_post(item, RegionEvent::Changed(8))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(
            delay.held.len(),
            1,
            "the infinite floor did not hold the post"
        );
        assert_eq!(delay.wakes, 1, "the held post did not arm one wake");
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["changed 1024"],
            "the infinite floor delivered the post inside the window"
        );
        thread.stop().expect("the thread stops");

        let source = b"default {\
             state_entry() { llMinEventDelay(llSqrt(-1.0)); }\
             changed(integer mask) { llSay(0, \"changed \" + (string)mask); }\
         }";
        let (mut thread, item, notes) = fresh_run(source);
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert_eq!(delay.floor_ms, 0, "a NaN floor argument set a floor");
        assert_eq!(
            delay.next_allowed_on, 0,
            "a NaN floor argument armed a deadline"
        );
        thread
            .region_post(item, RegionEvent::Changed(8))
            .expect("the post is accepted");
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        assert!(delay.held.is_empty(), "a NaN floor argument held the post");
        assert_eq!(delay.wakes, 0, "a NaN floor argument armed a wake");
        assert_eq!(
            texts(&notes.lock().expect("the notes lock")),
            ["changed 1024", "changed 8"],
            "the NaN floor argument did not deliver the post at once"
        );
        thread.stop().expect("the thread stops");
    }
}
