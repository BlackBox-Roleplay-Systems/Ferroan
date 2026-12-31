// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The P4.19m touch-and-collision recording, and the match against it.
//!
//! `fixtures/script-oracle/touchcollision.txt` is written by `tools/script-oracle`
//! (P4.19): a real Phlox engine at the pin ran five sections on the frozen
//! engine clock moved by hand — one touch event from the region's grab path, a
//! grab update folded onto the touch repeat already waiting, a repeated touch
//! held for its 100 ms interval and stopped by `touch_end`, a `collision_start`
//! dropped by the script in the prim that has no handler, and a land collision
//! posted with the ground position and an empty detect array. Every event line
//! carries the detect records and the arguments the engine posted with it.
//!
//! PR #513 re-scoped the oracle rows: this row records and verifies the C#
//! side, and the full Rust match against the file — the same source run on
//! Ferroan's bound engine with the run compared to the recording — is the pass
//! rule of P4.20 (Q272), the row that implements the touch and collision
//! posts. Q272 shipped both halves of that match: the engine delivers the
//! nine object events through the posted head (`executor.cpp`'s
//! `FERROAN_HEAD_OBJECT_EVENT`), the script thread keeps the pin's touch
//! sequence — the activation gate, the grab update's fold, the 100 ms repeat
//! and `touch_end`'s stop — and the run compares below replays the five
//! sections on the frozen clock.
//! The recording-side test: the digest covers the file, the six
//! script hashes tie it to `touchcollision.lsl`, the recorded revision is the
//! project's Pin10 (docs/REFERENCES.md), the engine is the pin's Phlox, every
//! line is one the recorder writes, and the facts the row names are the facts
//! recorded — the one touch event with the toucher's detect record, the folded
//! grab update whose offset rides the next repeat, the repeats held at 99 and
//! 199 ms and run at 100 and 200 and stopped by `touch_end`, the handler-less
//! script's drop with the same detect record the handled script ran, and the
//! land collision's empty detect array and ground argument.
//!
//! The run compares (Q272) replay the same five sections: each section's
//! scripts start on the script thread, the harness's posts go through the
//! public post seam, the frozen clock steps the way the harness moved its
//! engine clock, and every recorded line is matched — the event trace with
//! the detect records and arguments each event carried, the says, the queue
//! counts, the fold count and the repeat's touch counts. The expected values
//! are the recording, not the C# lines the plan cites.

#![cfg(test)]

mod tests {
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

    /// One `record` line's fields: the index, the key, the name bytes, the
    /// type flag, the position, the grab offset and the link number.
    struct Record {
        index: String,
        key: String,
        name: Vec<u8>,
        kind: String,
        pos: Vec<String>,
        grab: Vec<String>,
        link: String,
    }

    /// One recorded event with the detect count and the arguments the engine
    /// posted with it: the `event` line's rest, then its `detect` line (when
    /// the post carried detect data), its `record` lines and its `arg` line.
    #[derive(Default)]
    struct EventFacts {
        line: String,
        detect: Option<(String, usize)>,
        records: Vec<Record>,
        args: Vec<String>,
    }

    /// One section's lines, classified. The header facts are the lines that
    /// are not events, says or queues; every other line is attached to its
    /// event, and a line the recorder does not write stops the run.
    #[derive(Default)]
    struct Facts {
        header: Vec<String>,
        events: Vec<EventFacts>,
        says: Vec<String>,
        queues: Vec<String>,
    }

    fn parse_record(line: &str) -> Record {
        // record <i> key <k> name <hex> type <t> pos <x> <y> <z> grab <x> <y> <z> link <n>
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(words.len(), 18, "a record line has 18 words: {line}");
        assert_eq!(words[0], "record");
        assert_eq!(words[2], "key");
        assert_eq!(words[4], "name");
        assert_eq!(words[6], "type");
        assert_eq!(words[8], "pos");
        assert_eq!(words[12], "grab");
        assert_eq!(words[16], "link");
        Record {
            index: words[1].to_owned(),
            key: words[3].to_owned(),
            name: hex_bytes(words[5]),
            kind: words[7].to_owned(),
            pos: words[9..12].iter().map(|word| (*word).to_owned()).collect(),
            grab: words[13..16]
                .iter()
                .map(|word| (*word).to_owned())
                .collect(),
            link: words[17].to_owned(),
        }
    }

    /// One section's lines as facts. `tagged` is for the section that drives
    /// two scripts in one prim: its event, detect, record and arg lines carry
    /// the script's name between the line's keyword and its fields. The tag is
    /// split off the detect and record lines before their fields are read; the
    /// event and arg lines keep it, naming the script the event belongs to.
    fn parse_section(lines: &[String], tagged: bool) -> Facts {
        // The first word of a detect or record line is the script's name when
        // the section is tagged; the count and the index that follow it never
        // start with a letter, so the tag is told apart by its first character.
        fn strip_tag(rest: &str, tagged: bool) -> &str {
            if tagged {
                match rest.split_once(' ') {
                    Some((first, tail)) if !first.starts_with(|c: char| c.is_ascii_digit()) => tail,
                    _ => rest,
                }
            } else {
                rest
            }
        }
        let mut facts = Facts::default();
        let mut current: Option<EventFacts> = None;
        let close = |current: &mut Option<EventFacts>, facts: &mut Facts| {
            if let Some(finished) = current.take() {
                facts.events.push(finished);
            }
        };
        for line in lines {
            if let Some(rest) = line.strip_prefix("event ") {
                close(&mut current, &mut facts);
                current = Some(EventFacts {
                    line: rest.to_owned(),
                    ..Default::default()
                });
            } else if let Some(rest) = line.strip_prefix("detect ") {
                let (kind, count) = strip_tag(rest, tagged)
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a detect line counts its records: {line}"));
                let finished = current
                    .as_mut()
                    .expect("a detect line follows an event line");
                finished.detect = Some((kind.to_owned(), count.parse().expect("a count")));
            } else if let Some(rest) = line.strip_prefix("record ") {
                let record = parse_record(&format!("record {}", strip_tag(rest, tagged)));
                let finished = current
                    .as_mut()
                    .expect("a record line follows an event line");
                finished.records.push(record);
            } else if let Some(rest) = line.strip_prefix("arg ") {
                let finished = current.as_mut().expect("an arg line follows an event line");
                finished.args.push(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix("said ") {
                close(&mut current, &mut facts);
                facts.says.push(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix("queue ") {
                close(&mut current, &mut facts);
                facts.queues.push(rest.to_owned());
            } else if line.starts_with("toucher ")
                || line.starts_with("grab-offset ")
                || line.starts_with("collider ")
                || line.starts_with("prim at ")
                || line.starts_with("touches ")
                || line.starts_with("folded ")
            {
                close(&mut current, &mut facts);
                facts.header.push(line.to_owned());
            } else {
                panic!("unknown line in the touchcollision recording: {line}");
            }
        }
        close(&mut current, &mut facts);
        facts
    }

    /// The scripts `touchcollision.lsl` holds, each behind a
    /// `// == <name> ==` marker line, in file order.
    fn lsl_scripts(lsl: &str) -> Vec<(String, String)> {
        let mut parts: Vec<(String, String)> = Vec::new();
        let mut name = String::new();
        let mut body = String::new();
        for line in lsl.lines() {
            if let Some(rest) = line.strip_prefix("// == ") {
                if !name.is_empty() {
                    parts.push((std::mem::take(&mut name), std::mem::take(&mut body)));
                }
                name = rest
                    .strip_suffix(" ==")
                    .expect("a marker ends with the name")
                    .to_owned();
                continue;
            }
            if !name.is_empty() {
                body.push_str(line);
                body.push('\n');
            }
        }
        parts.push((name, body));
        parts
    }

    fn split_sections(text: &str) -> Vec<(String, Vec<String>)> {
        let mut sections: Vec<(String, Vec<String>)> = Vec::new();
        let mut current: Option<(String, Vec<String>)> = None;
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("section ") {
                if let Some(finished) = current.take() {
                    sections.push(finished);
                }
                current = Some((name.to_owned(), Vec::new()));
            } else if let Some((_, lines)) = current.as_mut() {
                lines.push(line.to_owned());
            }
        }
        if let Some(finished) = current.take() {
            sections.push(finished);
        }
        sections
    }

    /// P4.19m's recording against the row: the one touch event, the folded grab
    /// update, the repeat held for its interval, the drop without a handler and
    /// the land collision's empty detect array. The expected values are the
    /// recording; the run-side compare is Q272's (P4.20), the row that
    /// implements the touch and collision posts.
    #[test]
    fn the_touchcollision_recording_matches_the_p4_19m_row() {
        let text = include_str!("../../../fixtures/script-oracle/touchcollision.txt");
        let digest = include_str!("../../../fixtures/script-oracle/touchcollision.sha256");
        let lsl = include_str!("../../../fixtures/script-oracle/touchcollision.lsl");

        // The digest is this set's own (`touchcollision.sha256`, written by
        // the oracle beside the recording, Q432), so the file this test reads
        // is the pinned one and not an edited copy.
        assert_eq!(sha256(text.as_bytes()), digest.trim());

        // The header: the pin, the engine, and the six script hashes.
        let mut pin = None;
        let mut engine = None;
        let mut scripts: Vec<(String, String)> = Vec::new();
        for line in text
            .lines()
            .take_while(|line| !line.starts_with("section "))
        {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", revision] => pin = Some(*revision),
                ["engine", name] => engine = Some(*name),
                ["script", name, hash] => scripts.push((name.to_string(), hash.to_string())),
                _ => panic!("unknown header line in touchcollision.txt: {line}"),
            }
        }
        // The recording is of the project's Pin10, the checkout the oracle
        // runs. The literal is bound to the reference record itself: the
        // fixture's pin equals the literal, and the literal is the revision of
        // the pin table's OpenSim-Tranquillity row in docs/REFERENCES.md. The
        // match is against that row alone, so a prose note about another pin
        // cannot gate the fixture green, and the match does not rest on the
        // test author's transcription either.
        let literal = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
        assert_eq!(pin, Some(literal));
        let references = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/REFERENCES.md"
        ))
        .expect("REFERENCES.md");
        let row = references
            .lines()
            .find(|line| line.starts_with("| `OpenSim-Tranquillity` "))
            .expect("REFERENCES.md has no OpenSim-Tranquillity row");
        assert!(
            row.contains(&format!("`{literal}`")),
            "the OpenSim-Tranquillity row of REFERENCES.md does not carry {literal}: {row}"
        );
        assert_eq!(engine, Some("InWorldz.Phlox"));

        // The six scripts behind the touchcollision.lsl markers are the six the
        // recording hashes.
        let parts = lsl_scripts(lsl);
        assert_eq!(parts.len(), scripts.len());
        for ((lsl_name, lsl_body), (script_name, sha)) in parts.iter().zip(&scripts) {
            assert_eq!(lsl_name, script_name);
            assert_eq!(sha256(lsl_body.as_bytes()), *sha, "script {script_name}");
        }

        // The five sections, in the order the row names the behaviors.
        let sections = split_sections(text);
        assert_eq!(
            sections
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["touch", "fold", "repeat", "no-handler", "land"]
        );

        let toucher = "00000000-0000-0000-0000-000000005555";
        let collider = "00000000-0000-0000-0000-000000006666";
        let toucher_name = b"testfirstname testlastname".to_vec();

        // ── One touch event from the region's grab path ──────────────────────
        let touch = parse_section(&sections[0].1, false);
        assert_eq!(
            touch.header,
            ["toucher 00000000-0000-0000-0000-000000005555 at 12.5 50 23"]
        );
        assert_eq!(
            touch
                .events
                .iter()
                .map(|event| event.line.as_str())
                .collect::<Vec<_>>(),
            ["STATE_ENTRY ran", "TOUCH_START ran"],
            "the touch section holds more or fewer events than the one touch"
        );
        assert!(
            touch.events[0].detect.is_none()
                && touch.events[0].records.is_empty()
                && touch.events[0].args.is_empty(),
            "the scheduler's own state_entry post carries detect data or arguments"
        );
        let start = &touch.events[1];
        assert_eq!(start.detect, Some(("TOUCH_START".to_owned(), 1)));
        assert_eq!(start.records.len(), 1);
        assert_eq!(
            start.args,
            ["TOUCH_START 1"],
            "touch_start was not posted with the count 1"
        );
        let record = &start.records[0];
        assert_eq!(record.index, "0");
        assert_eq!(record.key, toucher, "the touch did not detect the toucher");
        assert_eq!(record.name, toucher_name);
        assert_eq!(record.kind, "1", "the touch did not detect an agent");
        assert_eq!(
            record.pos,
            ["12.5", "50", "23"],
            "the touch did not detect the position"
        );
        assert_eq!(
            record.grab,
            ["0", "0", "0"],
            "touch_start carries a grab offset"
        );
        assert_eq!(record.link, "0");
        assert_eq!(touch.says, ["entry", "tstart 1"]);
        assert_eq!(touch.queues, ["after 0"]);

        // ── The grab update folded onto the repeat already waiting ───────────
        let fold = parse_section(&sections[1].1, false);
        assert_eq!(
            fold.header,
            [
                "toucher 00000000-0000-0000-0000-000000005555 at 12.5 50 23",
                "grab-offset 1.5 -2.5 3.5",
                "folded 1"
            ]
        );
        assert_eq!(
            fold.events
                .iter()
                .map(|event| event.line.as_str())
                .collect::<Vec<_>>(),
            [
                "STATE_ENTRY ran",
                "TOUCH_START ran",
                "TOUCH ran",
                "TOUCH dropped",
                "TOUCH ran"
            ],
            "the fold is not repeat, folded grab update, repeat"
        );
        // The touch and the first repeat carry the touch's own zero offset; the
        // folded grab update completes without running and carries the new
        // offset; the next repeat carries that same offset.
        assert_eq!(fold.events[1].detect, Some(("TOUCH_START".to_owned(), 1)));
        assert_eq!(fold.events[1].records[0].grab, ["0", "0", "0"]);
        assert_eq!(fold.events[1].args, ["TOUCH_START 1"]);
        assert_eq!(fold.events[2].detect, Some(("TOUCH".to_owned(), 1)));
        assert_eq!(fold.events[2].records[0].grab, ["0", "0", "0"]);
        assert_eq!(fold.events[2].args, ["TOUCH 1"]);
        assert_eq!(fold.events[3].detect, Some(("TOUCH".to_owned(), 1)));
        assert_eq!(
            fold.events[3].records[0].grab,
            ["1.5", "-2.5", "3.5"],
            "the folded grab update does not carry the new offset"
        );
        assert_eq!(fold.events[3].args, ["TOUCH 1"]);
        assert_eq!(fold.events[4].detect, Some(("TOUCH".to_owned(), 1)));
        assert_eq!(
            fold.events[4].records[0].grab,
            ["1.5", "-2.5", "3.5"],
            "the repeat after the fold does not carry the folded offset"
        );
        assert_eq!(fold.events[4].args, ["TOUCH 1"]);
        for event in &fold.events[1..] {
            assert_eq!(event.records[0].key, toucher);
        }
        assert_eq!(fold.says, ["entry", "tstart", "touch", "touch"]);
        assert_eq!(
            fold.queues,
            ["after 0"],
            "the folded grab update was queued"
        );

        // ── The repeated touch held for its interval ─────────────────────────
        let repeat = parse_section(&sections[2].1, false);
        assert_eq!(
            repeat.header,
            [
                "toucher 00000000-0000-0000-0000-000000005555 at 12.5 50 23",
                "touches at 99 0",
                "touches at 100 1",
                "touches at 199 1",
                "touches at 200 2",
                "touches after end 2",
                "touches at 400 2"
            ],
            "the repeats are not held for the 100 ms interval and stopped by touch_end"
        );
        assert_eq!(
            repeat
                .events
                .iter()
                .map(|event| event.line.as_str())
                .collect::<Vec<_>>(),
            [
                "STATE_ENTRY ran",
                "TOUCH_START ran",
                "TOUCH ran",
                "TOUCH ran",
                "TOUCH_END ran"
            ]
        );
        for event in &repeat.events[1..] {
            assert!(
                event.detect.is_some(),
                "an event the script ran carries no detect count"
            );
            assert_eq!(event.records.len(), 1);
            assert_eq!(event.records[0].key, toucher);
        }
        assert_eq!(repeat.events[1].detect, Some(("TOUCH_START".to_owned(), 1)));
        assert_eq!(repeat.events[1].args, ["TOUCH_START 1"]);
        assert_eq!(repeat.events[2].detect, Some(("TOUCH".to_owned(), 1)));
        assert_eq!(repeat.events[2].args, ["TOUCH 1"]);
        assert_eq!(repeat.events[3].detect, Some(("TOUCH".to_owned(), 1)));
        assert_eq!(repeat.events[3].args, ["TOUCH 1"]);
        assert_eq!(repeat.events[4].detect, Some(("TOUCH_END".to_owned(), 1)));
        assert_eq!(repeat.events[4].args, ["TOUCH_END 1"]);
        assert_eq!(repeat.says, ["entry", "tstart", "touch", "touch", "tend"]);
        assert_eq!(repeat.queues, ["after 0"]);

        // ── The event dropped when there is no handler ───────────────────────
        let no_handler = parse_section(&sections[3].1, true);
        assert_eq!(
            no_handler.header,
            ["collider 00000000-0000-0000-0000-000000006666 name box at 1 2 3"]
        );
        assert_eq!(
            no_handler
                .events
                .iter()
                .map(|event| event.line.as_str())
                .collect::<Vec<_>>(),
            [
                "collide STATE_ENTRY ran",
                "collide COLLISION_START ran",
                "idle STATE_ENTRY ran",
                "idle COLLISION_START dropped"
            ],
            "the collision did not reach both scripts, or the handler-less one did not drop it"
        );
        let handled = &no_handler.events[1];
        let idle = &no_handler.events[3];
        assert_eq!(handled.detect, Some(("COLLISION_START".to_owned(), 1)));
        assert_eq!(idle.detect, Some(("COLLISION_START".to_owned(), 1)));
        assert_eq!(handled.args, ["collide COLLISION_START 1"]);
        assert_eq!(idle.args, ["idle COLLISION_START 1"]);
        // Both were posted the same detect record: the one the handler ran and
        // the one the handler-less script dropped.
        for event in [handled, idle] {
            assert_eq!(event.records.len(), 1);
            let record = &event.records[0];
            assert_eq!(record.key, collider);
            assert_eq!(record.name, b"box".to_vec());
            assert_eq!(record.kind, "0");
            assert_eq!(record.pos, ["1", "2", "3"]);
            assert_eq!(record.grab, ["0", "0", "0"]);
            assert_eq!(record.link, "0");
        }
        assert_eq!(no_handler.says, ["entry", "collide 1"]);
        assert_eq!(no_handler.queues, ["collide after 0", "idle after 0"]);

        // ── The land collision with an empty detect array ────────────────────
        // The section moves the prim off the origin, to 12.5 40 23, before it
        // triggers, so the ground argument is a value only the prim's position
        // can produce and the literals below are that setup position, not a
        // read-back of the recording's own header line: an implementation that
        // posted a zero vector instead of the root's position fails here.
        let land = parse_section(&sections[4].1, false);
        assert_eq!(
            land.header.len(),
            1,
            "the land section names no prim position"
        );
        assert_eq!(
            land.header[0], "prim at 12.5 40 23",
            "the prim is not at the section's position"
        );
        assert_eq!(
            land.events
                .iter()
                .map(|event| event.line.as_str())
                .collect::<Vec<_>>(),
            ["STATE_ENTRY ran", "LAND_COLLISION ran"]
        );
        assert!(land.events[0].detect.is_none());
        let ground = &land.events[1];
        assert_eq!(
            ground.detect,
            Some(("LAND_COLLISION".to_owned(), 0)),
            "the land collision does not carry an empty detect array"
        );
        assert!(ground.records.is_empty());
        assert_eq!(
            ground.args,
            ["LAND_COLLISION 12.5 40 23"],
            "the land collision was not posted with the ground position"
        );
        assert_eq!(land.says, ["entry", "land"]);
        assert_eq!(land.queues, ["after 0"]);
    }

    // ── Q272's run compares: the recording replayed on the script thread ─────

    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;
    use uuid::Uuid;

    use crate::detect::{
        DETECT_TYPE_AGENT, DETECT_ZERO_ROTATION, DetectRecord, DetectVars, NIL_KEY,
        TOUCH_INVALID_FACE, TOUCH_INVALID_TEXCOORD,
    };
    use crate::events::ObjectEvent;
    use crate::routing::EngineLayout;
    use crate::{
        CHANGED_REGION_START, ObjectCollisionRoot, ObjectCollisionRoute, ObjectPost,
        ObjectTouchPart, ObjectTouchRoute, POST_DETECT_KEY_BYTES, POST_DETECT_NAME_BYTES,
        POST_DETECT_RECORDS, POSTED_EVENTS, PostedObjectEvent, PostedOutcome, RanEvent, RegionNote,
        RegionSink, ScheduleError, ScriptThread, StartRouting,
    };

    /// The recording's digest-checked file, its five sections and its six
    /// scripts, in the recording's order. The named type stands in for the
    /// tuple the nested returns would spell: the workspace's clippy refuses
    /// a very complex type on a function signature.
    struct Recording {
        sections: Vec<(String, Vec<String>)>,
        sources: Vec<(String, String)>,
    }

    fn recording() -> Recording {
        let text = include_str!("../../../fixtures/script-oracle/touchcollision.txt");
        let digest = include_str!("../../../fixtures/script-oracle/touchcollision.sha256");
        let lsl = include_str!("../../../fixtures/script-oracle/touchcollision.lsl");
        assert_eq!(sha256(text.as_bytes()), digest.trim());
        let sections = split_sections(text);
        assert_eq!(
            sections
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["touch", "fold", "repeat", "no-handler", "land"]
        );
        Recording {
            sections,
            sources: lsl_scripts(lsl),
        }
    }

    /// One of the recording's scripts by name.
    fn script(sources: &[(String, String)], name: &str) -> String {
        sources
            .iter()
            .find(|(script_name, _)| script_name == name)
            .map(|(_, source)| source.clone())
            .unwrap_or_else(|| panic!("the recording holds no {name} script"))
    }

    /// One run's session item ids: the row's own host-binding block
    /// (27200-27299), one per session the run holds.
    fn item(id: u128) -> Uuid {
        Uuid::from_u128(id)
    }

    fn asset(id: u128) -> Uuid {
        Uuid::from_u128(0x9000_0000_0000_0000_0000_0000_0000_0000 + id)
    }

    /// The routing the thread's own start tests hand the script thread: no
    /// stored choice, on a region with the shipped ini's layout (Phlox the
    /// default, both engines loaded, no saved state).
    fn test_routing() -> StartRouting {
        StartRouting {
            object: Uuid::nil(),
            flags: 0,
            layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
        }
    }

    fn channel_sink() -> (RegionSink, Receiver<RegionNote>) {
        let (tx, rx) = mpsc::channel();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        (sink, rx)
    }

    /// The longest a run waits for the scheduler to hand a note over.
    const NOTE_WAIT: Duration = Duration::from_secs(20);

    /// The ran notes' trace lines: the events that are not object events.
    /// Q245 gives the drive's completion list a flag per entry, `false` for
    /// one the pin dropped without running it; those are not "ran" lines, so
    /// they carry no trace entry here, as they carried none before the flag
    /// existed. The object events' lines stay out because the recording's
    /// trace is the tap's and the posted log carries what the tap saw.
    fn push_trace(ran: &[(RanEvent, bool)], trace: &mut Vec<String>) {
        for (event, ran_ok) in ran {
            if *ran_ok && event.object_event().is_none() {
                trace.push(format!("{event} ran"));
            }
        }
    }

    /// The phase's notes: the first `says` says (their texts, in order) and
    /// the ran-event lines that are not object events. The object events'
    /// own Ran notes are filtered out: the recording's trace is the tap's,
    /// and the posted log carries what the tap saw — including the detect
    /// data a note does not carry.
    fn collect(notes: &Receiver<RegionNote>, says: usize) -> (Vec<String>, Vec<String>) {
        let mut got = Vec::new();
        let mut trace = Vec::new();
        while got.len() < says {
            match notes.recv_timeout(NOTE_WAIT) {
                Ok(RegionNote::Says(more)) => {
                    for say in more {
                        assert_eq!(say.channel, 0, "a say left channel 0");
                        got.push(String::from_utf8(say.message).expect("a say's text"));
                    }
                }
                Ok(RegionNote::Ran(ran)) => push_trace(&ran, &mut trace),
                Ok(RegionNote::Fault(fault)) => panic!("the session faulted: {fault}"),
                Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
                Err(error) => panic!("only {} says arrived: {error}", got.len()),
            }
        }
        // Nothing more arrives: the command the caller ran last returns after
        // the final drive, and the sink is handed every note inside a drive.
        while let Ok(note) = notes.try_recv() {
            match note {
                RegionNote::Ran(ran) => push_trace(&ran, &mut trace),
                note => panic!("an extra note reached the sink: {note:?}"),
            }
        }
        (got, trace)
    }

    /// The session's posted-object-event log, drained: the entries since the
    /// last readout, with the assertion that the bound cut nothing and the
    /// readout carries the bound.
    fn read_log(thread: &ScriptThread, item: Uuid) -> Vec<PostedObjectEvent> {
        let log = thread
            .posted_events(item)
            .unwrap()
            .expect("the session is held");
        assert_eq!(log.dropped, 0, "the log's bound cut an entry");
        assert_eq!(log.bound, POSTED_EVENTS as u64);
        log.events
    }

    /// One reading of the repeat section's touch count, in the recording's
    /// line order: a clock step (`touches at <ms> <count>`) or the count
    /// read after the degrab (`touches after end <count>`). The order is the
    /// harness's sequence — the degrab happens between the last step before
    /// it and the step after — so the run replays the lines as written.
    enum TouchStep {
        At(u64, usize),
        AfterEnd(usize),
    }

    /// A section's header facts: the setup the recording names and the run
    /// reproduces — the toucher and its position, the grab offset, the
    /// collider, the land prim's position, the repeat's touch readings and
    /// the fold count.
    struct Setup {
        toucher: Option<(String, [f32; 3])>,
        grab_offset: Option<[f32; 3]>,
        collider: Option<(String, String, [f32; 3])>,
        prim_at: Option<[f32; 3]>,
        touches: Vec<TouchStep>,
        folded: Option<usize>,
    }

    fn parse_setup(header: &[String]) -> Setup {
        let mut setup = Setup {
            toucher: None,
            grab_offset: None,
            collider: None,
            prim_at: None,
            touches: Vec::new(),
            folded: None,
        };
        for line in header {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["toucher", key, "at", x, y, z] => {
                    setup.toucher = Some(((*key).to_owned(), floats(&[x, y, z])))
                }
                ["grab-offset", x, y, z] => setup.grab_offset = Some(floats(&[x, y, z])),
                ["collider", key, "name", name, "at", x, y, z] => {
                    setup.collider =
                        Some(((*key).to_owned(), (*name).to_owned(), floats(&[x, y, z])))
                }
                ["prim", "at", x, y, z] => setup.prim_at = Some(floats(&[x, y, z])),
                ["touches", "at", offset, count] => setup.touches.push(TouchStep::At(
                    offset.parse().expect("an offset"),
                    count.parse().expect("a count"),
                )),
                ["touches", "after", "end", count] => setup
                    .touches
                    .push(TouchStep::AfterEnd(count.parse().expect("a count"))),
                ["folded", count] => setup.folded = Some(count.parse().expect("a count")),
                _ => panic!("unknown header line in touchcollision.txt: {line}"),
            }
        }
        setup
    }

    /// Three floats from a recording line's tokens.
    fn floats(words: &[impl AsRef<str>]) -> [f32; 3] {
        assert_eq!(words.len(), 3, "a position is three floats");
        let mut parsed = [0f32; 3];
        for (slot, word) in parsed.iter_mut().zip(words) {
            *slot = word
                .as_ref()
                .parse()
                .unwrap_or_else(|_| panic!("not a float: {}", word.as_ref()));
        }
        parsed
    }

    /// The section 4 float rule as the detect compare applies it: a position
    /// float is compared as a named ulp count. The recording's floats are the
    /// harness's own dumped with "R", which round-trips an f32 exactly, and
    /// they are parsed back here from the same text, so the named count is
    /// zero and the compare is equality.
    fn position_matches(got: [f32; 3], want: [f32; 3]) -> bool {
        got.iter()
            .copied()
            .zip(want)
            .all(|(g, w)| ulps_between(g, w) == 0)
    }

    /// The distance in representable f32 steps between two floats, across the
    /// sign boundary (the detect compare's own helper, `detect.rs`).
    fn ulps_between(got: f32, want: f32) -> u32 {
        fn ordered(bits: u32) -> i64 {
            if bits & 0x8000_0000 != 0 {
                i64::from(!bits)
            } else {
                i64::from(bits) + (1_i64 << 31)
            }
        }
        let difference = ordered(got.to_bits()) - ordered(want.to_bits());
        difference.unsigned_abs() as u32
    }

    /// The toucher's name, as the harness's `SceneHelpers.GenerateAgentData`
    /// names its avatar and the recording's record lines pin it
    /// (`tools/script-oracle/Sets/TouchCollision.cs`'s `Toucher`).
    const TOUCHER_NAME: &str = "testfirstname testlastname";

    /// One detect record of the run's touch posts: the grabbing avatar as
    /// the harness's grab path built it (`BuildTouchDetectParams`,
    /// `PhloxEngine.cs` 1168-1186) — the agent's key and name, the agent
    /// type, the presence's position, the touched prim's link number and the
    /// grab offset the post named; no surface data, so the face and the ST
    /// and UV are the invalid defaults. The key, position, offset and link
    /// come from the recording's own header and the harness's constants; the
    /// record lines are the judge of what the engine delivered.
    fn toucher_record(key: &str, pos: [f32; 3], grab: [f32; 3]) -> DetectRecord {
        DetectRecord {
            key: key.to_owned(),
            owner: key.to_owned(),
            group: NIL_KEY.to_owned(),
            name: TOUCHER_NAME.to_owned(),
            kind: DETECT_TYPE_AGENT,
            pos,
            grab,
            link_number: 0,
            touch_face: TOUCH_INVALID_FACE,
            touch_st: TOUCH_INVALID_TEXCOORD,
            touch_uv: TOUCH_INVALID_TEXCOORD,
            touch_pos: [0.0; 3],
            // Q494's four fields: this recording's lines name none of them,
            // so they keep the record's defaults here and the row's own
            // recording is what measures them.
            ..DetectRecord::default()
        }
    }

    /// The collider's detect record: what physics saw of a detected object
    /// that is not in the scene (`FromDetectedObject`, `PhloxEngine.cs`
    /// 1278-1290) — the harness's `BoxCollider` fields, the zero offset and
    /// the zero link the recording's line pins.
    fn collider_record(key: &str, name: &str, pos: [f32; 3]) -> DetectRecord {
        DetectRecord {
            key: key.to_owned(),
            owner: NIL_KEY.to_owned(),
            group: NIL_KEY.to_owned(),
            name: name.to_owned(),
            kind: 0,
            pos,
            grab: [0.0; 3],
            link_number: 0,
            ..DetectRecord::default()
        }
    }

    /// The outcome the recording's trace line spells: a fold is the drop the
    /// tap reads (`FoldGrabUpdate` completes the post without an event of
    /// its own, `PhloxExecutionScheduler.cs` 1809).
    fn outcome_word(outcome: PostedOutcome) -> &'static str {
        match outcome {
            PostedOutcome::Ran => "ran",
            PostedOutcome::Dropped | PostedOutcome::Folded => "dropped",
        }
    }

    /// The touches that ran: the repeat section's count at each reading.
    fn touch_runs(entries: &[PostedObjectEvent]) -> usize {
        entries
            .iter()
            .filter(|entry| {
                entry.event == ObjectEvent::Touch && entry.outcome == PostedOutcome::Ran
            })
            .count()
    }

    /// One object event against its recorded lines: the trace line, the
    /// detect count, every record field the recorder writes, and the
    /// arguments the post carried. `tag` is the script's name for the
    /// section that drives two scripts in one prim.
    fn compare_event(event: &EventFacts, entry: &PostedObjectEvent, tag: Option<&str>) {
        let name = entry.event.name();
        let prefix = match tag {
            Some(tag) => format!("{tag} "),
            None => String::new(),
        };
        assert_eq!(
            event.line,
            format!("{prefix}{name} {}", outcome_word(entry.outcome)),
            "the trace line"
        );
        // Every object event carries a detect count: the recording writes the
        // detect line for every post that carried detect data, and all nine
        // kinds do — the land kinds with the empty array. The parse strips
        // the tag off the detect and record lines, so the kind is bare.
        assert_eq!(
            event.detect,
            Some((name.to_owned(), entry.detect.len())),
            "the detect count"
        );
        assert_eq!(event.records.len(), entry.detect.len(), "the record count");
        for (index, record) in event.records.iter().enumerate() {
            let got = entry
                .detect
                .get(index as i32)
                .expect("the recording's record is within the count");
            assert_eq!(record.index, index.to_string(), "record {index}'s index");
            assert_eq!(record.key, got.key, "record {index}'s key");
            assert_eq!(record.name, got.name.as_bytes(), "record {index}'s name");
            assert_eq!(
                record.kind.parse::<i32>().expect("a type flag"),
                got.kind,
                "record {index}'s type"
            );
            assert!(
                position_matches(got.pos, floats(&record.pos)),
                "record {index}'s position {:?} is not the recording's {:?}",
                got.pos,
                record.pos
            );
            assert!(
                position_matches(got.grab, floats(&record.grab)),
                "record {index}'s grab {:?} is not the recording's {:?}",
                got.grab,
                record.grab
            );
            assert_eq!(
                record.link.parse::<i32>().expect("a link number"),
                got.link_number,
                "record {index}'s link"
            );
        }
        // The argument line — which keeps the tag — is the record count for
        // the six kinds that post one, and the ground position for the three
        // land kinds.
        assert_eq!(event.args.len(), 1, "one argument line");
        let rest = event.args[0]
            .strip_prefix(prefix.as_str())
            .unwrap_or_else(|| {
                panic!(
                    "the argument line carries the script's tag: {}",
                    event.args[0]
                )
            });
        let (arg_name, values) = rest
            .split_once(' ')
            .unwrap_or_else(|| panic!("an argument line carries its argument: {}", event.args[0]));
        assert_eq!(arg_name, entry.event.name(), "the argument's event");
        if entry.event.is_land() {
            let words: Vec<String> = values.split(' ').map(|word| word.to_owned()).collect();
            assert_eq!(words.len(), 3, "a land argument is the ground position");
            assert!(
                position_matches(entry.pos, floats(&words)),
                "the ground position {:?} is not the recording's {:?}",
                entry.pos,
                words
            );
        } else {
            assert_eq!(
                values,
                entry.count.to_string(),
                "the argument is the detect count"
            );
        }
    }

    /// The run's trace: the non-object ran-event lines from the notes, then
    /// the log's object events in completion order — the tap's list, which
    /// the recording's event lines are. `tag` prefixes every line for the
    /// section that drives two scripts in one prim.
    fn run_trace(
        note_trace: &[String],
        entries: &[PostedObjectEvent],
        tag: Option<&str>,
    ) -> Vec<String> {
        let prefix = match tag {
            Some(tag) => format!("{tag} "),
            None => String::new(),
        };
        let mut lines = Vec::new();
        for line in note_trace {
            lines.push(format!("{prefix}{line}"));
        }
        for entry in entries {
            lines.push(format!(
                "{prefix}{} {}",
                entry.event.name(),
                outcome_word(entry.outcome)
            ));
        }
        lines
    }

    /// The queue counts against the recording's queue lines: each line's
    /// last word is the count the session's queue reads after the section.
    fn compare_queues(thread: &ScriptThread, facts: &Facts, items: &[Uuid]) {
        assert_eq!(
            facts.queues.len(),
            items.len(),
            "one queue line per session the section drives"
        );
        for (line, id) in facts.queues.iter().zip(items) {
            let count: usize = line
                .rsplit(' ')
                .next()
                .and_then(|word| word.parse().ok())
                .unwrap_or_else(|| panic!("a queue line counts: {line}"));
            let state = thread
                .session_state(*id)
                .unwrap()
                .expect("the session is held");
            assert_eq!(
                state.queue.len(),
                count,
                "the queue line {line} reads the queue at {:?}",
                state.queue
            );
        }
    }

    /// Q272's run of the touch section: one touch event from the region's
    /// grab path, the toucher's detect record delivered to the handler with
    /// its count and arguments, and the control the recording names — a
    /// script without a `touch()` handler arms no repeat, so nothing comes
    /// when the interval elapses and the window passes.
    #[test]
    fn the_touch_run_matches_the_p4_19m_recording() {
        let Recording { sections, sources } = recording();
        let source = script(&sources, "touch");
        let facts = parse_section(&sections[0].1, false);
        let setup = parse_setup(&facts.header);
        let (toucher_key, toucher_at) = setup.toucher.expect("the toucher line");
        assert!(setup.folded.is_none() && setup.touches.is_empty());

        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(27201),
                asset(27201),
                source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished && start.ran_state_entry);

        // The grab path's post: `touch_start` with the toucher's one record
        // and the zero offset the grab carries.
        thread
            .post_object(
                item(27201),
                ObjectPost {
                    event: ObjectEvent::TouchStart,
                    grab_update: false,
                    pos: [0.0; 3],
                    detect: DetectVars::one(toucher_record(&toucher_key, toucher_at, [0.0; 3])),
                },
            )
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        // The control: the repeat's interval elapses and a window passes.
        // A script without a `touch()` handler arms no repeat, so nothing
        // else may come — an implementation that arms for a handler-less
        // script posts the TOUCH this window would deliver.
        thread.set_region_clock(Some(t0 + 100)).unwrap();

        let entries = read_log(&thread, item(27201));
        let (says, trace) = collect(&notes, facts.says.len());
        assert_eq!(says, facts.says);
        let run = run_trace(&trace, &entries, None);
        assert_eq!(
            run.len(),
            facts.events.len(),
            "the trace is not the recording's: {run:?}"
        );
        for (event, line) in facts.events.iter().zip(&run) {
            assert_eq!(&event.line, line);
        }
        let object_facts: Vec<&EventFacts> = facts
            .events
            .iter()
            .filter(|event| event.detect.is_some())
            .collect();
        assert_eq!(object_facts.len(), entries.len());
        for (event, entry) in object_facts.iter().zip(&entries) {
            compare_event(event, entry, None);
        }
        compare_queues(&thread, &facts, &[item(27201)]);
        thread.stop().unwrap();
    }

    /// Q272's run of the fold section: the grab update folds onto the repeat
    /// already waiting — it completes without becoming an event of its own
    /// (`folded 1`), its offset rides the next repeat, and the repeats keep
    /// the 100 ms cadence the fold must not move.
    #[test]
    fn the_fold_run_matches_the_p4_19m_recording() {
        let Recording { sections, sources } = recording();
        let source = script(&sources, "fold");
        let facts = parse_section(&sections[1].1, false);
        let setup = parse_setup(&facts.header);
        let (toucher_key, toucher_at) = setup.toucher.expect("the toucher line");
        let offset = setup.grab_offset.expect("the grab-offset line");
        let folded = setup.folded.expect("the folded line");

        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(27202),
                asset(27202),
                source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished && start.ran_state_entry);

        // The grab: `touch_start` with the zero offset opens the sequence
        // and arms the first repeat.
        thread
            .post_object(
                item(27202),
                ObjectPost {
                    event: ObjectEvent::TouchStart,
                    grab_update: false,
                    pos: [0.0; 3],
                    detect: DetectVars::one(toucher_record(&toucher_key, toucher_at, [0.0; 3])),
                },
            )
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        // The first repeat, with the touch's own zero offset.
        thread.set_region_clock(Some(t0 + 100)).unwrap();

        // The grab update: folded onto the repeat waiting for +200. Nothing
        // runs and nothing says — the post completes without an event. The
        // three says so far (the start, `tstart`, the first repeat) are all
        // this fold phase may carry: a fourth would be the update's.
        thread
            .post_object(
                item(27202),
                ObjectPost {
                    event: ObjectEvent::Touch,
                    grab_update: true,
                    pos: [0.0; 3],
                    detect: DetectVars::one(toucher_record(&toucher_key, toucher_at, offset)),
                },
            )
            .unwrap();
        thread.set_region_clock(Some(t0 + 100)).unwrap();
        let (says, trace) = collect(&notes, 3);

        // The second repeat, carrying the folded offset.
        thread.set_region_clock(Some(t0 + 200)).unwrap();

        let entries = read_log(&thread, item(27202));
        let fold_count = entries
            .iter()
            .filter(|entry| entry.outcome == PostedOutcome::Folded)
            .count();
        assert_eq!(fold_count, folded, "the fold count");
        let (more_says, more_trace) = collect(&notes, 1);
        assert_eq!([says, more_says].concat(), facts.says);
        let run = run_trace(&[trace, more_trace].concat(), &entries, None);
        assert_eq!(
            run.len(),
            facts.events.len(),
            "the trace is not the recording's: {run:?}"
        );
        for (event, line) in facts.events.iter().zip(&run) {
            assert_eq!(&event.line, line);
        }
        let object_facts: Vec<&EventFacts> = facts
            .events
            .iter()
            .filter(|event| event.detect.is_some())
            .collect();
        assert_eq!(object_facts.len(), entries.len());
        for (event, entry) in object_facts.iter().zip(&entries) {
            compare_event(event, entry, None);
        }
        compare_queues(&thread, &facts, &[item(27202)]);
        thread.stop().unwrap();
    }

    /// Q272's run of the repeat section: with the frozen clock the held
    /// touch repeats once per 100 ms — nothing at 99, one at 100, one at
    /// 199, two at 200 — and `touch_end` stops it, so nothing repeats after
    /// the end and none at 400.
    #[test]
    fn the_repeat_run_matches_the_p4_19m_recording() {
        let Recording { sections, sources } = recording();
        let source = script(&sources, "repeat");
        let facts = parse_section(&sections[2].1, false);
        let setup = parse_setup(&facts.header);
        let (toucher_key, toucher_at) = setup.toucher.expect("the toucher line");
        assert!(!setup.touches.is_empty());

        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(27203),
                asset(27203),
                source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished && start.ran_state_entry);

        thread
            .post_object(
                item(27203),
                ObjectPost {
                    event: ObjectEvent::TouchStart,
                    grab_update: false,
                    pos: [0.0; 3],
                    detect: DetectVars::one(toucher_record(&toucher_key, toucher_at, [0.0; 3])),
                },
            )
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        // The recording's readings, in its line order: each clock step moves
        // the frozen clock and reads the touches that ran so far, and the
        // after-end reading is the degrab — the harness's `ProcessObjectDeGrab`
        // at the last step's reading — posted here, which closes the
        // sequence and takes the wake off the heap. The step past the end
        // then reads the same count: nothing repeats.
        let mut entries: Vec<PostedObjectEvent> = Vec::new();
        let mut now = t0;
        for step in &setup.touches {
            match step {
                TouchStep::At(offset, expected) => {
                    now = t0 + offset;
                    thread.set_region_clock(Some(now)).unwrap();
                    entries.extend(read_log(&thread, item(27203)));
                    assert_eq!(touch_runs(&entries), *expected, "the touches at {offset}");
                }
                TouchStep::AfterEnd(expected) => {
                    thread
                        .post_object(
                            item(27203),
                            ObjectPost {
                                event: ObjectEvent::TouchEnd,
                                grab_update: false,
                                pos: [0.0; 3],
                                detect: DetectVars::one(toucher_record(
                                    &toucher_key,
                                    toucher_at,
                                    [0.0; 3],
                                )),
                            },
                        )
                        .unwrap();
                    thread.set_region_clock(Some(now)).unwrap();
                    entries.extend(read_log(&thread, item(27203)));
                    assert_eq!(touch_runs(&entries), *expected, "the touches after end");
                }
            }
        }

        let (says, trace) = collect(&notes, facts.says.len());
        assert_eq!(says, facts.says);
        let run = run_trace(&trace, &entries, None);
        assert_eq!(
            run.len(),
            facts.events.len(),
            "the trace is not the recording's: {run:?}"
        );
        for (event, line) in facts.events.iter().zip(&run) {
            assert_eq!(&event.line, line);
        }
        let object_facts: Vec<&EventFacts> = facts
            .events
            .iter()
            .filter(|event| event.detect.is_some())
            .collect();
        assert_eq!(object_facts.len(), entries.len());
        for (event, entry) in object_facts.iter().zip(&entries) {
            compare_event(event, entry, None);
        }
        compare_queues(&thread, &facts, &[item(27203)]);
        thread.stop().unwrap();
    }

    /// Q272's run of the no-handler section: one collision post reaches
    /// both scripts of the prim — the one with the handler runs it with the
    /// detect record and the count, the handler-less one drops it with the
    /// same record, and neither queue keeps it.
    #[test]
    fn the_no_handler_run_matches_the_p4_19m_recording() {
        let Recording { sections, sources } = recording();
        let collide_source = script(&sources, "collide");
        let idle_source = script(&sources, "idle");
        let facts = parse_section(&sections[3].1, true);
        let setup = parse_setup(&facts.header);
        let (collider_key, collider_name, collider_at) = setup.collider.expect("the collider line");
        let collider_detect =
            DetectVars::one(collider_record(&collider_key, &collider_name, collider_at));

        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        // The harness rez's the two scripts of the prim in order, each
        // started before the trigger.
        let (sink_a, notes_a) = channel_sink();
        let handled = thread
            .region_start(
                item(27204),
                asset(27204),
                collide_source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink_a,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(handled.finished && handled.ran_state_entry);
        let (sink_b, notes_b) = channel_sink();
        let idle = thread
            .region_start(
                item(27205),
                asset(27205),
                idle_source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink_b,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(idle.finished && idle.ran_state_entry);

        // The trigger: the same collision post to both scripts of the prim.
        for id in [item(27204), item(27205)] {
            thread
                .post_object(
                    id,
                    ObjectPost {
                        event: ObjectEvent::CollisionStart,
                        grab_update: false,
                        pos: [0.0; 3],
                        detect: collider_detect.clone(),
                    },
                )
                .unwrap();
        }
        thread.set_region_clock(Some(t0)).unwrap();

        let entries_a = read_log(&thread, item(27204));
        let entries_b = read_log(&thread, item(27205));
        assert_eq!(entries_a.len(), 1, "the handled script logged once");
        assert_eq!(entries_b.len(), 1, "the handler-less script logged once");

        // The says are the prim's: the handled script's two, the idle one's
        // none.
        let (says_a, trace_a) = collect(&notes_a, 2);
        let (says_b, trace_b) = collect(&notes_b, 0);
        assert_eq!([says_a, says_b].concat(), facts.says);

        // Each session's trace against the recording's own lines, tagged with
        // its script's name as the recording's lines are: the section drives
        // two scripts in one prim, so a session's expected lines are the
        // recording's event lines carrying that script's name — read from the
        // digest-checked file at runtime, never transcribed into the test.
        let tagged_lines = |tag: &str| -> Vec<String> {
            let prefix = format!("{tag} ");
            facts
                .events
                .iter()
                .map(|event| event.line.as_str())
                .filter(|line| line.starts_with(prefix.as_str()))
                .map(str::to_owned)
                .collect()
        };
        let run_a = run_trace(&trace_a, &entries_a, Some("collide"));
        assert_eq!(
            run_a,
            tagged_lines("collide"),
            "the handled script's trace is not the recording's"
        );
        let run_b = run_trace(&trace_b, &entries_b, Some("idle"));
        assert_eq!(
            run_b,
            tagged_lines("idle"),
            "the handler-less script's trace is not the recording's"
        );

        // The two collision events against their lines: the run and the
        // drop, both with the same detect record and count.
        compare_event(&facts.events[1], &entries_a[0], Some("collide"));
        compare_event(&facts.events[3], &entries_b[0], Some("idle"));
        compare_queues(&thread, &facts, &[item(27204), item(27205)]);
        thread.stop().unwrap();
    }

    /// Q272's run of the land section: the ground collision posts the
    /// prim's position as its only argument with the empty detect array, and
    /// the handler reads the position the section moved the prim to.
    #[test]
    fn the_land_run_matches_the_p4_19m_recording() {
        let Recording { sections, sources } = recording();
        let source = script(&sources, "land");
        let facts = parse_section(&sections[4].1, false);
        let setup = parse_setup(&facts.header);
        let prim_at = setup.prim_at.expect("the prim line");

        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        let (sink, notes) = channel_sink();
        let start = thread
            .region_start(
                item(27206),
                asset(27206),
                source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished && start.ran_state_entry);

        // The ground trigger's post: the land collision with the prim's
        // position and the empty detect array.
        thread
            .post_object(
                item(27206),
                ObjectPost {
                    event: ObjectEvent::LandCollision,
                    grab_update: false,
                    pos: prim_at,
                    detect: DetectVars::empty(),
                },
            )
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        let entries = read_log(&thread, item(27206));
        let (says, trace) = collect(&notes, facts.says.len());
        assert_eq!(says, facts.says);
        let run = run_trace(&trace, &entries, None);
        assert_eq!(
            run.len(),
            facts.events.len(),
            "the trace is not the recording's: {run:?}"
        );
        for (event, line) in facts.events.iter().zip(&run) {
            assert_eq!(&event.line, line);
        }
        let object_facts: Vec<&EventFacts> = facts
            .events
            .iter()
            .filter(|event| event.detect.is_some())
            .collect();
        assert_eq!(object_facts.len(), entries.len());
        for (event, entry) in object_facts.iter().zip(&entries) {
            compare_event(event, entry, None);
        }
        compare_queues(&thread, &facts, &[item(27206)]);
        thread.stop().unwrap();
    }

    /// Q272's bounds on the post seam, each refused by the public seam
    /// before the command queues. The review's point: every bound the row
    /// adds gets a kill of its own here — a check deleted from
    /// `post_object` answers a different text or nothing at all. The record
    /// count and the record texts report under `script.object-post-detect`;
    /// the two caller faults — a post whose ground position is not finite
    /// and a `grab_update` on any event but `touch` — carry no
    /// readout, the shape the `remote_data` kind check takes. The caps' own
    /// edges prove the bounds are not off by one: a post at a cap passes
    /// the bounds and is refused only by the unheld item, so an off-by-one
    /// refusal answers the cap's text instead.
    #[test]
    fn an_object_post_past_its_bounds_is_refused_before_it_queues() {
        let mut thread = ScriptThread::start().unwrap();
        // The record count: one past the cap.
        let error = thread
            .post_object(
                item(27208),
                ObjectPost {
                    event: ObjectEvent::Collision,
                    grab_update: false,
                    pos: [0.0; 3],
                    detect: DetectVars::many(vec![
                        DetectRecord::default();
                        POST_DETECT_RECORDS + 1
                    ]),
                },
            )
            .unwrap_err();
        assert!(
            matches!(
                &error,
                ScheduleError::Engine(text)
                    if text.contains("the post's detect records exceed the cap")
            ),
            "the over-cap record count was not refused on its own bound: {error}"
        );
        assert!(
            ferroan_diag::metrics().contains("script.object-post-detect"),
            "the record count's refusal left no readout"
        );
        // The count at the cap itself: the bounds pass, and the unheld
        // item's refusal is what answers.
        let error = thread
            .post_object(
                item(27208),
                ObjectPost {
                    event: ObjectEvent::Collision,
                    grab_update: false,
                    pos: [0.0; 3],
                    detect: DetectVars::many(vec![DetectRecord::default(); POST_DETECT_RECORDS]),
                },
            )
            .unwrap_err();
        assert!(
            matches!(
                &error,
                ScheduleError::Engine(text) if text.contains("the item is not held")
            ),
            "a post at the record cap was refused on a bound instead of the held check: {error}"
        );
        // The text caps: a key, an owner, a group and a name one byte past
        // theirs, each refused on its own bound.
        for record in [
            DetectRecord {
                key: "k".repeat(POST_DETECT_KEY_BYTES + 1),
                ..DetectRecord::default()
            },
            DetectRecord {
                owner: "o".repeat(POST_DETECT_KEY_BYTES + 1),
                ..DetectRecord::default()
            },
            DetectRecord {
                group: "g".repeat(POST_DETECT_KEY_BYTES + 1),
                ..DetectRecord::default()
            },
            DetectRecord {
                name: "n".repeat(POST_DETECT_NAME_BYTES + 1),
                ..DetectRecord::default()
            },
        ] {
            let error = thread
                .post_object(
                    item(27208),
                    ObjectPost {
                        event: ObjectEvent::Collision,
                        grab_update: false,
                        pos: [0.0; 3],
                        detect: DetectVars::one(record),
                    },
                )
                .unwrap_err();
            assert!(
                matches!(
                    &error,
                    ScheduleError::Engine(text)
                        if text.contains("a detect record's text exceeds the cap")
                ),
                "the over-cap record text was not refused on its own bound: {error}"
            );
        }
        // A record at both text caps: the bounds pass.
        let error = thread
            .post_object(
                item(27208),
                ObjectPost {
                    event: ObjectEvent::Collision,
                    grab_update: false,
                    pos: [0.0; 3],
                    detect: DetectVars::one(DetectRecord {
                        key: "k".repeat(POST_DETECT_KEY_BYTES),
                        name: "n".repeat(POST_DETECT_NAME_BYTES),
                        ..DetectRecord::default()
                    }),
                },
            )
            .unwrap_err();
        assert!(
            matches!(
                &error,
                ScheduleError::Engine(text) if text.contains("the item is not held")
            ),
            "a record at the text caps was refused on a bound instead of the held check: {error}"
        );
        // Every post's ground position must be finite: the head carries
        // the post's vector for all nine kinds and the floats cross the
        // boundary into the engine's vector push, so a count kind with a
        // non-finite position is refused too.
        for event in [ObjectEvent::LandCollision, ObjectEvent::Collision] {
            for pos in [[f32::NAN, 0.0, 0.0], [0.0, f32::INFINITY, 0.0]] {
                let error = thread
                    .post_object(
                        item(27208),
                        ObjectPost {
                            event,
                            grab_update: false,
                            pos,
                            detect: DetectVars::empty(),
                        },
                    )
                    .unwrap_err();
                assert!(
                    matches!(
                        &error,
                        ScheduleError::Engine(text)
                            if text.contains("the post's ground position is not finite")
                    ),
                    "a non-finite ground position was not refused: {error}"
                );
            }
        }
        // A `grab_update` is a touch event's flag.
        let error = thread
            .post_object(
                item(27208),
                ObjectPost {
                    event: ObjectEvent::Collision,
                    grab_update: true,
                    pos: [0.0; 3],
                    detect: DetectVars::empty(),
                },
            )
            .unwrap_err();
        assert!(
            matches!(
                &error,
                ScheduleError::Engine(text) if text.contains("a grab update is a touch event")
            ),
            "a grab update on a collision was not refused: {error}"
        );
        thread.stop().unwrap();
    }

    /// The posted-object-event log's bound and its readout: the log cut is
    /// a bound like any other, and a check deleted from `PostedLog::push`
    /// leaves every other test green. A handlerless session driven past
    /// [`POSTED_EVENTS`] completions keeps the first 64 drops and counts
    /// the cut under `script.posted-events`, in the shape the permission
    /// sessions' observation log takes: the bound cuts new entries and
    /// counts them, and the readout drains both.
    #[test]
    fn the_posted_event_log_cuts_at_its_bound_and_counts_the_cut() {
        let mut thread = ScriptThread::start().unwrap();
        // The idle script: no handler, so every collision delivery drops
        // it and the log fills with drops.
        let source = b"default { state_entry() { } }";
        let (sink, _notes) = channel_sink();
        let t0 = 5_000u64;
        thread.set_region_clock(Some(t0)).unwrap();
        let start = thread
            .region_start(
                item(27209),
                asset(27209),
                source,
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished);
        let collider = collider_record(
            "00000000-0000-0000-0000-000000006666",
            "box",
            [1.0, 2.0, 3.0],
        );
        for _ in 0..=POSTED_EVENTS {
            thread
                .post_object(
                    item(27209),
                    ObjectPost {
                        event: ObjectEvent::Collision,
                        grab_update: false,
                        pos: [0.0; 3],
                        detect: DetectVars::one(collider.clone()),
                    },
                )
                .unwrap();
            // The frozen drain delivers the post: the session is driven,
            // the delivery drops it for the handlerless state and logs the
            // drop before the next post joins the queue.
            thread.set_region_clock(Some(t0)).unwrap();
        }
        let log = thread
            .posted_events(item(27209))
            .unwrap()
            .expect("the session is held");
        assert_eq!(
            log.events.len(),
            POSTED_EVENTS,
            "the log kept past its bound"
        );
        assert_eq!(log.dropped, 1, "the bound's cut was not counted");
        assert_eq!(log.bound, POSTED_EVENTS as u64);
        assert!(
            ferroan_diag::metrics().contains("script.posted-events"),
            "the log's cut left no readout"
        );
        for entry in &log.events {
            assert_eq!(entry.event, ObjectEvent::Collision);
            assert_eq!(entry.outcome, PostedOutcome::Dropped);
            assert_eq!(entry.count, 1);
            assert_eq!(entry.detect.len(), 1);
        }
        thread.stop().unwrap();
    }

    /// The queue-side half of the repeat discipline: a handler mid-flight
    /// when the fires come leaves the repeats waiting in the queue, and the
    /// fire's own arm is refused while a `touch` waits — the pin hands the
    /// next repeat over at the dequeue (`TransitionToWait`'s
    /// `CheckAndResetTouchWait`, `PhloxExecutionScheduler.cs` 1526-1530),
    /// and Ferroan's delivery re-arms there too. A `touch_start` whose
    /// handler sleeps 250 ms: the +100 fire arms and posts the first repeat,
    /// the +200 fire finds it waiting and posts the second without arming,
    /// the sleep's end inside the +300 pump drains both — and the second's
    /// delivery re-arms, so the third repeat fires at +400 and the chain
    /// lives on. Without the delivery's re-arm the chain dies at the second
    /// repeat and no wake is left; an arm that ignored the waiting `touch`
    /// posted a backlog instead (the +300 pump runs three repeats, not two),
    /// and the counts and the wake readout below read either wrong.
    #[test]
    fn a_touch_start_over_a_sleeping_handler_keeps_the_repeat_firing() {
        let source = b"default {
    state_entry() {
    }
    touch_start(integer n) {
        llSleep(0.25);
    }
    touch(integer n) {
    }
    touch_end(integer n) {
    }
}";
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        let (sink, _notes) = channel_sink();
        let start = thread
            .region_start(
                item(27210),
                asset(27210),
                source,
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished && start.ran_state_entry);

        // The grab: `touch_start` opens the sequence and arms the first
        // repeat.
        thread
            .post_object(
                item(27210),
                ObjectPost {
                    event: ObjectEvent::TouchStart,
                    grab_update: false,
                    pos: [0.0; 3],
                    detect: DetectVars::empty(),
                },
            )
            .unwrap();

        let mut entries: Vec<PostedObjectEvent> = Vec::new();
        // The pump delivers the start, whose handler parks in `llSleep`
        // until +250: nothing has fired yet.
        thread.set_region_clock(Some(t0)).unwrap();
        entries.extend(read_log(&thread, item(27210)));
        assert_eq!(touch_runs(&entries), 0, "the touches at {t0}");

        // The +100 fire: the arm reads an empty queue, so it arms +200 and
        // posts the first repeat — which waits, the sleep holding the
        // session.
        thread.set_region_clock(Some(t0 + 100)).unwrap();
        entries.extend(read_log(&thread, item(27210)));
        assert_eq!(touch_runs(&entries), 0, "the touches at {}", t0 + 100);

        // The +200 fire: the first repeat still waits, so the arm is
        // refused and the second posts without one — the heap keeps nothing
        // but the sleep's own wake. The chain now rides the delivery.
        thread.set_region_clock(Some(t0 + 200)).unwrap();
        entries.extend(read_log(&thread, item(27210)));
        assert_eq!(touch_runs(&entries), 0, "the touches at {}", t0 + 200);
        assert_eq!(
            thread
                .session_state(item(27210))
                .unwrap()
                .expect("the session is held")
                .wake,
            Some(t0 + 250),
            "the refused arm left the sleep's wake as the heap's only entry"
        );

        // The sleep's end falls inside the +300 pump: the handler finishes,
        // the queue drains — both repeats run — and the second's delivery
        // re-arms the third at +400, the wake the refused arm left off.
        thread.set_region_clock(Some(t0 + 300)).unwrap();
        entries.extend(read_log(&thread, item(27210)));
        assert_eq!(touch_runs(&entries), 2, "the touches at {}", t0 + 300);
        assert_eq!(
            thread
                .session_state(item(27210))
                .unwrap()
                .expect("the session is held")
                .wake,
            Some(t0 + 400),
            "the delivery re-armed the repeat the refused arm left off"
        );

        // The +400 and +500 fires post the third and the fourth: the chain
        // lives on past the busy handler, one repeat per interval.
        thread.set_region_clock(Some(t0 + 400)).unwrap();
        entries.extend(read_log(&thread, item(27210)));
        assert_eq!(touch_runs(&entries), 3, "the touches at {}", t0 + 400);
        thread.set_region_clock(Some(t0 + 500)).unwrap();
        entries.extend(read_log(&thread, item(27210)));
        assert_eq!(touch_runs(&entries), 4, "the touches at {}", t0 + 500);

        // `touch_end` closes the sequence and takes the wake off the heap:
        // the step past it posts nothing and leaves no wake, and the
        // accumulated log reads the whole run — the start's entry resolves
        // when the handler finishes, then one ran entry per repeat, in
        // completion order, and the end's own.
        thread
            .post_object(
                item(27210),
                ObjectPost {
                    event: ObjectEvent::TouchEnd,
                    grab_update: false,
                    pos: [0.0; 3],
                    detect: DetectVars::empty(),
                },
            )
            .unwrap();
        thread.set_region_clock(Some(t0 + 600)).unwrap();
        entries.extend(read_log(&thread, item(27210)));
        assert_eq!(touch_runs(&entries), 4, "the touches after the end");
        assert_eq!(
            thread
                .session_state(item(27210))
                .unwrap()
                .expect("the session is held")
                .wake,
            None,
            "the end took the repeat's wake off the heap"
        );
        let events: Vec<(ObjectEvent, PostedOutcome)> = entries
            .iter()
            .map(|entry| (entry.event, entry.outcome))
            .collect();
        assert_eq!(
            events,
            vec![
                (ObjectEvent::TouchStart, PostedOutcome::Ran),
                (ObjectEvent::Touch, PostedOutcome::Ran),
                (ObjectEvent::Touch, PostedOutcome::Ran),
                (ObjectEvent::Touch, PostedOutcome::Ran),
                (ObjectEvent::Touch, PostedOutcome::Ran),
                (ObjectEvent::TouchEnd, PostedOutcome::Ran),
            ],
            "the log's completion order"
        );
        thread.stop().unwrap();
    }

    // ── Q837's routing gate: the pin's ProcessObjectGrab pass rule ──────────

    /// One post of the routing tests: `touch_start` with the recording's
    /// toucher's one record and the zero offset the grab carries, as the
    /// pin's grab path builds it (`PhloxEngine.cs` 1122-1123's
    /// `BuildTouchDetectParams` with `Vector3.Zero`).
    fn touch_start_post() -> ObjectPost {
        ObjectPost {
            event: ObjectEvent::TouchStart,
            grab_update: false,
            pos: [0.0; 3],
            detect: DetectVars::one(toucher_record(
                "00000000-0000-0000-0000-000000005555",
                [12.5, 50.0, 23.0],
                [0.0; 3],
            )),
        }
    }

    /// Start one held session from the recording's named script.
    fn start_recording_script(
        thread: &mut ScriptThread,
        id: Uuid,
        sources: &[(String, String)],
        name: &str,
    ) {
        let source = script(sources, name);
        let (sink, _notes) = channel_sink();
        let start = thread
            .region_start(
                id,
                asset(id.as_u128()),
                source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished && start.ran_state_entry);
    }

    /// Start one held session from a source the test writes itself, as the
    /// subscription-implication test does. The recording's six scripts
    /// are fixed by its digest and carry no `collision` handler, and the
    /// continuing kind is the one the two-array route posts.
    fn start_inline_script(thread: &mut ScriptThread, id: Uuid, source: &str) {
        let (sink, _notes) = channel_sink();
        let start = thread
            .region_start(
                id,
                asset(id.as_u128()),
                source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished && start.ran_state_entry);
    }

    /// One session's log as the (event, outcome) pairs the assertions read.
    fn log_pairs(thread: &ScriptThread, id: Uuid) -> Vec<(ObjectEvent, PostedOutcome)> {
        read_log(thread, id)
            .iter()
            .map(|entry| (entry.event, entry.outcome))
            .collect()
    }

    /// Q837's gate, the pin's first branch: the touched part's scripts take
    /// the post, and with no `llPassTouches` the walk stops before the root
    /// (`Scene.PacketHandlers.cs` 315-429 at Pin10: the child's post, then
    /// `if (!part.PassTouches) return;`).
    #[test]
    fn a_touch_the_child_part_handled_stops_before_the_root() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(27220), &sources, "fold");
        start_recording_script(&mut thread, item(27221), &sources, "touch");

        let route = ObjectTouchRoute {
            touched: 7,
            pass_touches: false,
            items: vec![item(27220)],
            root: Some(ObjectTouchPart {
                local_id: 3,
                items: vec![item(27221)],
            }),
        };
        thread.post_object_touch(route, touch_start_post()).unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(27220)),
            vec![(ObjectEvent::TouchStart, PostedOutcome::Ran)],
            "the touched part's script ran the event"
        );
        assert!(
            read_log(&thread, item(27221)).is_empty(),
            "the root took nothing: the child handled the touch and the part carries no llPassTouches"
        );
        thread.stop().unwrap();
    }

    /// The pin's fall-through: a touched part whose scripts take no hand for
    /// the event posts nothing of its own, and the root branch still runs
    /// (`partLocalId != rootLocalId && (obj.RootPart.ScriptEvents & bit) != 0`).
    #[test]
    fn the_root_takes_a_touch_the_child_did_not_handle() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(27222), &sources, "idle");
        start_recording_script(&mut thread, item(27223), &sources, "fold");

        let route = ObjectTouchRoute {
            touched: 7,
            pass_touches: false,
            items: vec![item(27222)],
            root: Some(ObjectTouchPart {
                local_id: 3,
                items: vec![item(27223)],
            }),
        };
        thread.post_object_touch(route, touch_start_post()).unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert!(
            read_log(&thread, item(27222)).is_empty(),
            "the touched part's scripts subscribe no touch event: the pin's gate posts nothing"
        );
        assert_eq!(
            log_pairs(&thread, item(27223)),
            vec![(ObjectEvent::TouchStart, PostedOutcome::Ran)],
            "the root took the touch the child did not handle"
        );
        thread.stop().unwrap();
    }

    /// `llPassTouches` carries a touch the child handled to the root as well
    /// (`Scene.PacketHandlers.cs` 315-429: the `return` stands down only when
    /// the part does not pass, and the root branch then runs).
    #[test]
    fn ll_pass_touches_carries_a_handled_touch_to_the_root_too() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(27224), &sources, "fold");
        start_recording_script(&mut thread, item(27225), &sources, "touch");

        let route = ObjectTouchRoute {
            touched: 7,
            pass_touches: true,
            items: vec![item(27224)],
            root: Some(ObjectTouchPart {
                local_id: 3,
                items: vec![item(27225)],
            }),
        };
        thread.post_object_touch(route, touch_start_post()).unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(27224)),
            vec![(ObjectEvent::TouchStart, PostedOutcome::Ran)],
            "the touched part still takes its own"
        );
        assert_eq!(
            log_pairs(&thread, item(27225)),
            vec![(ObjectEvent::TouchStart, PostedOutcome::Ran)],
            "and the root takes the passed touch"
        );
        thread.stop().unwrap();
    }

    /// The pass rule's other gate: `llPassTouches` reaches the root, but the
    /// root's own scripts subscribe no touch event, so nothing posts there.
    #[test]
    fn ll_pass_touches_to_a_root_whose_scripts_take_no_touch_posts_nothing_there() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(27226), &sources, "fold");
        start_recording_script(&mut thread, item(27227), &sources, "idle");

        let route = ObjectTouchRoute {
            touched: 7,
            pass_touches: true,
            items: vec![item(27226)],
            root: Some(ObjectTouchPart {
                local_id: 3,
                items: vec![item(27227)],
            }),
        };
        thread.post_object_touch(route, touch_start_post()).unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(27226)),
            vec![(ObjectEvent::TouchStart, PostedOutcome::Ran)]
        );
        assert!(
            read_log(&thread, item(27227)).is_empty(),
            "the root's gate is its own: a passed touch still needs a script that subscribes it"
        );
        thread.stop().unwrap();
    }

    /// A part whose scripts subscribe no touch event at all — the pin's
    /// `part.ScriptEvents & bit == 0` — posts nothing, and with the touched
    /// part the root there is no second branch (`partLocalId != rootLocalId`
    /// is false). This is the recording's no-handler shape read through the
    /// gate rather than through the delivery's drop.
    #[test]
    fn a_part_whose_scripts_take_no_touch_gets_no_post() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(27228), &sources, "idle");

        let route = ObjectTouchRoute {
            touched: 7,
            pass_touches: false,
            items: vec![item(27228)],
            root: None,
        };
        thread.post_object_touch(route, touch_start_post()).unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert!(
            read_log(&thread, item(27228)).is_empty(),
            "the pin's gate stops the post before any session's log"
        );
        thread.stop().unwrap();
    }

    /// The pin's one subscription implication (`LSLSystemAPI.MapEventFlag`
    /// 19607-19612): a script that declares `touch()` and nothing else still
    /// takes the grab path's first post — the region asks for touch_start and
    /// touch_end with it — and the post drops at its delivery because the
    /// state has no handler for it, as `PhloxEngine.cs` 1132-1133's comment
    /// and the recording's no-handler section both show. The fold that follows
    /// proves the dropped start still opened the sequence
    /// (`CheckAndResetTouchWait`, `PhloxExecutionScheduler.cs` 1634-1664).
    #[test]
    fn a_touch_only_script_takes_start_through_the_subscription_implication() {
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        let source = "default { state_entry() { llSay(0, \"entry\"); } touch(integer n) { llSay(0, \"touch \" + (string) n); } }";
        let (sink, _notes) = channel_sink();
        let start = thread
            .region_start(
                item(27229),
                asset(27229),
                source.as_bytes(),
                CHANGED_REGION_START,
                true,
                sink,
                test_routing(),
                None,
            )
            .unwrap();
        assert!(start.finished && start.ran_state_entry);

        let route = ObjectTouchRoute {
            touched: 7,
            pass_touches: false,
            items: vec![item(27229)],
            root: None,
        };
        thread
            .post_object_touch(route.clone(), touch_start_post())
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        // The grab update folds onto the sequence the dropped start opened.
        let mut update = touch_start_post();
        update.event = ObjectEvent::Touch;
        update.grab_update = true;
        update.detect = DetectVars::one(toucher_record(
            "00000000-0000-0000-0000-000000005555",
            [12.5, 50.0, 23.0],
            [1.5, -2.5, 3.5],
        ));
        thread.post_object_touch(route, update).unwrap();
        thread.set_region_clock(Some(t0 + 10)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(27229)),
            vec![
                (ObjectEvent::TouchStart, PostedOutcome::Dropped),
                (ObjectEvent::Touch, PostedOutcome::Folded),
            ],
            "the implication let the start through to the delivery's drop, and the start opened the sequence the update folded onto"
        );
        thread.stop().unwrap();
    }

    /// The pin's `DrainPrimLane` fan-out (`PhloxEngine.cs` 2036-2044): the
    /// one post goes to every item of the part that takes it, in inventory
    /// order — here both of the touched part's scripts run the event, and
    /// with the touched part the root there is no second branch.
    #[test]
    fn the_route_posts_to_every_item_of_the_part_that_takes_it() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(27230), &sources, "fold");
        start_recording_script(&mut thread, item(27231), &sources, "touch");

        let route = ObjectTouchRoute {
            touched: 3,
            pass_touches: false,
            items: vec![item(27230), item(27231)],
            root: None,
        };
        thread.post_object_touch(route, touch_start_post()).unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(27230)),
            vec![(ObjectEvent::TouchStart, PostedOutcome::Ran)]
        );
        assert_eq!(
            log_pairs(&thread, item(27231)),
            vec![(ObjectEvent::TouchStart, PostedOutcome::Ran)],
            "the fan-out reaches every item of the part, not only the first that takes the event"
        );
        thread.stop().unwrap();
    }

    /// The routed door rides `post_object`'s caps: the detect record count
    /// refuses past [`POST_DETECT_RECORDS`] before the command queues, under
    /// the same `script.object-post-detect` id.
    #[test]
    fn the_routed_post_rides_the_same_detect_caps_as_the_single_item_post() {
        let mut thread = ScriptThread::start().unwrap();
        let route = ObjectTouchRoute {
            touched: 7,
            pass_touches: false,
            items: vec![],
            root: None,
        };
        let post = ObjectPost {
            event: ObjectEvent::TouchStart,
            grab_update: false,
            pos: [0.0; 3],
            detect: DetectVars::many(vec![DetectRecord::default(); POST_DETECT_RECORDS + 1]),
        };
        let error = thread.post_object_touch(route, post).unwrap_err();
        assert!(
            matches!(error, ScheduleError::Engine(_)),
            "the refusal is the cap's: {error}"
        );
        thread.stop().unwrap();
    }

    // ── Q928's collision route: the pin's SendCollisionEvent rule ────────────

    /// One collider's detect record as `CreateDetObject(SceneObjectPart)`
    /// (`SceneObjectPart.cs` 2848-2862 at Pin10 `7dbaf74dd6`) writes it: the
    /// part's key and name, its owner, its world position and rotation, its
    /// velocity, the kind physics left on it (zero for a part that is neither
    /// an agent nor an NPC) and the link number of **the struck part** —
    /// `LinkNum` is `this`'s on both of `CreateColliderArgs`'s two calls, so a
    /// root's event carries the child's link number (2860, 2877, 2899).
    fn collision_det(key: &str, name: &str, pos: [f32; 3], link: i32) -> DetectRecord {
        DetectRecord {
            key: key.to_owned(),
            owner: key.to_owned(),
            group: NIL_KEY.to_owned(),
            name: name.to_owned(),
            kind: 0,
            pos,
            rot: DETECT_ZERO_ROTATION,
            vel: [0.0; 3],
            grab: [0.0; 3],
            link_number: link,
            ..DetectRecord::default()
        }
    }

    /// The two collider keys the collision routes name, in the recording's
    /// key form: the canonical text `UUID.ToString()` writes and
    /// `ConvertDetectParams` stores (`PhloxEngine.cs` 2486-2490).
    const COLLIDER_A: &str = "00000000-0000-0000-0000-0000000000aa";
    const COLLIDER_B: &str = "00000000-0000-0000-0000-0000000000bb";

    /// The struck part's local id and its root's, the shape the routing tests
    /// hand the seam: a child at 7 and the root of its group at 3, so the
    /// pin's `rootID != LocalId` (2954) is true and the second branch runs.
    const STRUCK_PART: u32 = 7;
    const STRUCK_ROOT: u32 = 3;

    /// Q928's gate, the pin's first branch: the struck part's scripts take the
    /// collision and carry no `llPassCollisions`, so the walk stops before the
    /// root (`SceneObjectPart.cs` 2942-2949 at Pin10). Unlike the touch route
    /// this is where the walk *ends* — there the root takes the post when the
    /// touched part did not handle it, and here a destination with a handler
    /// that does not pass reaches the root never.
    #[test]
    fn a_collision_the_child_part_handled_stops_before_the_root() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92800), &sources, "collide");
        start_recording_script(&mut thread, item(92801), &sources, "collide");

        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: false,
            items: vec![item(92800)],
            detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92801)],
                detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(92800)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "the struck part's script ran the collision"
        );
        assert!(
            read_log(&thread, item(92801)).is_empty(),
            "the root took nothing: the part handled the collision and carries no llPassCollisions"
        );
        thread.stop().unwrap();
    }

    /// The pin's fall-through, and the fact the row's evidence names first: a
    /// struck part whose scripts take no hand for the event posts nothing of
    /// its own, and the root branch still runs on the root's own mask alone
    /// (`rootID != LocalId && (root.ScriptEvents & ev) != 0`, 2954). The pass
    /// flag is not read at all on this path — 2948 stands inside the mask
    /// branch — so a route carrying `pass_collisions: false` reaches the root
    /// exactly as one carrying `true` does.
    #[test]
    fn the_root_takes_a_collision_the_child_did_not_handle() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92802), &sources, "idle");
        start_recording_script(&mut thread, item(92803), &sources, "collide");

        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: false,
            items: vec![item(92802)],
            detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92803)],
                detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert!(
            read_log(&thread, item(92802)).is_empty(),
            "the struck part's scripts subscribe no collision event: the pin's gate posts nothing"
        );
        assert_eq!(
            log_pairs(&thread, item(92803)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "the root took the collision the child did not handle"
        );
        thread.stop().unwrap();
    }

    /// `llPassCollisions` carries a collision the part handled to the root as
    /// well (2948-2957: the `return` stands down only when the part does not
    /// pass). The two posts are separate notifications — `notify(LocalId, …)`
    /// and then `notify(rootID, …)` — so both parts' scripts run.
    #[test]
    fn ll_pass_collisions_carries_a_handled_collision_to_the_root_too() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92804), &sources, "collide");
        start_recording_script(&mut thread, item(92805), &sources, "collide");

        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: true,
            items: vec![item(92804)],
            detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92805)],
                detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(92804)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "the struck part still takes its own"
        );
        assert_eq!(
            log_pairs(&thread, item(92805)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "and the root takes the passed collision"
        );
        thread.stop().unwrap();
    }

    /// The pin gates each notification on the array *that part's own filter*
    /// left (2945, 2957), so a part whose array came back empty is not
    /// notified — and a destination that handled the event still reads its
    /// `PassCollisions` before returning, so an empty array with no pass stops
    /// the walk at the destination rather than falling through to the root.
    #[test]
    fn an_empty_destination_array_stops_at_the_pass_flag() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92806), &sources, "collide");
        start_recording_script(&mut thread, item(92807), &sources, "collide");

        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: false,
            items: vec![item(92806)],
            detect: DetectVars::empty(),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92807)],
                detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert!(
            read_log(&thread, item(92806)).is_empty(),
            "2945: the destination's own array decides whether it is notified"
        );
        assert!(
            read_log(&thread, item(92807)).is_empty(),
            "and the pass flag was read anyway: no llPassCollisions returns before the root branch"
        );
        thread.stop().unwrap();
    }

    /// The same empty destination array with the flag set: the walk falls
    /// through and the root takes the event on its own array and its own mask.
    /// This is the pair with the test above — together they say the flag is
    /// read inside the mask branch and not after it.
    #[test]
    fn an_empty_destination_array_still_reaches_a_passing_root() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92808), &sources, "collide");
        start_recording_script(&mut thread, item(92809), &sources, "collide");

        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: true,
            items: vec![item(92808)],
            detect: DetectVars::empty(),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92809)],
                detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert!(read_log(&thread, item(92808)).is_empty());
        assert_eq!(
            log_pairs(&thread, item(92809)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "the root's notification rides the root's own array"
        );
        thread.stop().unwrap();
    }

    /// The mirror of the two above, and the one that witnesses the root's own
    /// gate: the destination handled the event, passed it through and was
    /// notified on its own array, but the root's filter left **its** array
    /// empty, so 2957 withholds the root's notification. Without this the
    /// root's empty-array test and the destination's are the same line of
    /// code to a mutation, and lifting either passes the other.
    #[test]
    fn a_passing_root_whose_own_array_is_empty_is_not_notified() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92813), &sources, "collide");
        start_recording_script(&mut thread, item(92814), &sources, "collide");

        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: true,
            items: vec![item(92813)],
            detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92814)],
                detect: DetectVars::empty(),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(92813)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "the destination took the event on its own array"
        );
        assert!(
            read_log(&thread, item(92814)).is_empty(),
            "2957: the root's own array decides whether the root is notified, and a passing \
             destination does not carry it past an empty one"
        );
        thread.stop().unwrap();
    }

    /// The two notifications are not one post with two destinations: each part
    /// is handed the array `CreateColliderArgs` built **for it** (2943, 2956),
    /// so a collider the struck part's filter dropped is still in the root's.
    /// The count a script sees is the count its own array allowed, which is
    /// what `FilteredColliders`'s doc says the second consult is for
    /// (`PhloxEngine.cs` 1250-1256).
    #[test]
    fn the_two_notifications_carry_the_arrays_built_for_each_part() {
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        // The continuing kind, which the recording's six scripts carry no
        // handler for: the source is the test's own, as the
        // subscription-implication test above writes one.
        let source = "default { state_entry() { llSay(0, \"entry\"); } \
collision(integer n) { llSay(0, \"collide\"); } }";
        start_inline_script(&mut thread, item(92810), source);
        start_inline_script(&mut thread, item(92811), source);

        // Two colliders the struck part's filter lets through and one the
        // root's filter drops, so the two counts differ and a route that handed
        // one array to both notifications answers 2 and 2 where the pin answers
        // 2 and 1.
        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: true,
            items: vec![item(92810)],
            detect: DetectVars::many(vec![
                collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7),
                collision_det(COLLIDER_B, "crate", [13.5, 40.0, 23.0], 7),
            ]),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92811)],
                detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::Collision, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        let dest = read_log(&thread, item(92810));
        assert_eq!(dest.len(), 1, "the struck part's log holds one event");
        assert_eq!(dest[0].event, ObjectEvent::Collision);
        assert_eq!(dest[0].count, 2, "the struck part's own count");
        assert_eq!(dest[0].detect.len(), 2);
        assert_eq!(
            dest[0].detect.key(0),
            COLLIDER_A,
            "the first record is the collider both arrays kept"
        );

        let root = read_log(&thread, item(92811));
        assert_eq!(root.len(), 1, "the root's log holds one event");
        assert_eq!(root[0].event, ObjectEvent::Collision);
        assert_eq!(
            root[0].count, 1,
            "the root's count is its own array's, not the struck part's"
        );
        assert_eq!(root[0].detect.len(), 1);
        assert_eq!(
            root[0].detect.link_number(0),
            7,
            "the root's event carries the struck part's link number, as 2860 stamps it"
        );
        // The six kinds post the record count and no position, and no
        // collision post is a grab update.
        assert_eq!(
            root[0].pos, [0.0; 3],
            "a collision post carries no position"
        );
        thread.stop().unwrap();
    }

    /// `rootID != LocalId` (2954): the struck part *is* the root of its group,
    /// so the second branch never runs and the root is notified once, through
    /// the first. A route that posted to both branches would log two events on
    /// the one session.
    #[test]
    fn a_root_that_is_the_destination_gets_no_second_notification() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92812), &sources, "collide");

        let route = ObjectCollisionRoute {
            dest: STRUCK_ROOT,
            pass_collisions: true,
            items: vec![item(92812)],
            detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 3)),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92812)],
                detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 3)),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(92812)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "one notification, from the part's own branch"
        );
        thread.stop().unwrap();
    }

    /// The seam takes the three collision kinds and nothing else: the pin's
    /// three call sites are `PhysicsCollision`'s started, continuing and ended
    /// (3103, 3105, 3111), and the three land kinds go out through
    /// `SendLandCollisionEvent` with an empty detect array and their own
    /// handlers. A touch kind on this seam is a caller fault and is refused
    /// before the queue, as `validate_object_post`'s `grab_update` test is.
    #[test]
    fn a_collision_post_refuses_a_kind_that_is_not_a_collision() {
        let mut thread = ScriptThread::start().unwrap();
        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: false,
            items: vec![],
            detect: DetectVars::empty(),
            root: None,
        };
        for event in [
            ObjectEvent::TouchStart,
            ObjectEvent::Touch,
            ObjectEvent::TouchEnd,
            ObjectEvent::LandCollisionStart,
        ] {
            let error = thread
                .post_object_collision(event, clone_empty_route(&route))
                .unwrap_err();
            assert!(
                matches!(error, ScheduleError::Engine(_)),
                "{event:?} is not a collision kind and the refusal is the shape's: {error}"
            );
        }
        thread.stop().unwrap();
    }

    /// The route is moved by the call, so the kind refusal test hands each of
    /// its four events a fresh copy of the same empty route.
    fn clone_empty_route(route: &ObjectCollisionRoute) -> ObjectCollisionRoute {
        ObjectCollisionRoute {
            dest: route.dest,
            pass_collisions: route.pass_collisions,
            items: route.items.clone(),
            detect: route.detect.clone(),
            root: route.root.clone(),
        }
    }

    /// The route rides `post_object`'s caps over **both** arrays, and each
    /// array is charged to the post it belongs to and not to the route (Q928's
    /// third finding). This is the review's probe turned around: the struck
    /// part's own array is one record past the cap and the root's is valid, with
    /// `llPassCollisions` on so the root's branch is reached. 2945 withholds the
    /// destination's notification because its array is now empty - the bound and
    /// its readout are kept, as the finding asked - and the root's valid array
    /// still reaches 2958, which a route-wide refusal would have dropped along
    /// with the child's event in the case below.
    #[test]
    fn an_over_cap_destination_array_does_not_cancel_the_roots_event() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92819), &sources, "collide");
        start_recording_script(&mut thread, item(92820), &sources, "collide");

        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: true,
            items: vec![item(92819)],
            detect: DetectVars::many(vec![
                collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7);
                POST_DETECT_RECORDS + 1
            ]),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92820)],
                detect: DetectVars::one(collision_det(COLLIDER_B, "crate", [13.5, 40.0, 23.0], 7)),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert!(
            read_log(&thread, item(92819)).is_empty(),
            "2945 withholds the destination's notification: its own array is past \
             the cap and is emptied, and the bound is kept rather than lifted"
        );
        assert_eq!(
            log_pairs(&thread, item(92820)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "and the root's valid array still reached 2958 on its own post"
        );
        assert!(
            ferroan_diag::metrics().contains("script.object-post-detect"),
            "the refused array left no readout"
        );
        thread.stop().unwrap();
    }

    /// The review's own probe, and the reason the cap is charged per post: one
    /// child record and 65 root records, which is what a route carries when
    /// only the child's filter lets the colliders through, `llPassCollisions`
    /// off and the child's handler running. 2946 notifies the child and 2949
    /// returns before the root is examined, so the root's array being too long
    /// for its post says nothing about the child's event. Before this the
    /// refusal answered `Err` for the whole command and the child's valid
    /// record was dropped with it.
    #[test]
    fn an_over_cap_root_array_does_not_cancel_the_struck_parts_event() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92821), &sources, "collide");
        start_recording_script(&mut thread, item(92822), &sources, "collide");

        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: false,
            items: vec![item(92821)],
            detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92822)],
                detect: DetectVars::many(vec![
                    collision_det(
                        COLLIDER_B,
                        "crate",
                        [13.5, 40.0, 23.0],
                        7
                    );
                    POST_DETECT_RECORDS + 1
                ]),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert_eq!(
            log_pairs(&thread, item(92821)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "2946 notified the struck part before the pass flag was read at 2948"
        );
        assert!(
            read_log(&thread, item(92822)).is_empty(),
            "the root was never reached: 2949 returned"
        );
        assert!(
            ferroan_diag::metrics().contains("script.object-post-detect"),
            "the root's over-cap array still reported under its own id"
        );
        thread.stop().unwrap();
    }

    /// `SetScriptEventFlags` (`LSLSystemAPI.cs` 559-570 at Pin10
    /// `7dbaf74dd6`) writes **zero** for a script that may not run — its gate
    /// at 563 is `GeneralEnable && Enabled && LocalDisable == None` — so a part
    /// whose only collision handler is stopped carries a clear `ScriptEvents`
    /// and 2942's test is false for it: the whole branch is skipped,
    /// `PassCollisions` at 2948 is never read, and the walk falls through to
    /// 2952 where the root takes the event on its own mask alone. Reading the
    /// declared mask instead let the stopped child claim the event for its part,
    /// and with `llPassCollisions` off the root heard nothing at all — the
    /// review's probe, which got zero events.
    #[test]
    fn a_stopped_child_script_does_not_suppress_the_roots_collision() {
        let Recording { sources, .. } = recording();
        let t0 = 5_000u64;
        let mut thread = ScriptThread::start().unwrap();
        thread.set_region_clock(Some(t0)).unwrap();
        start_recording_script(&mut thread, item(92823), &sources, "collide");
        start_recording_script(&mut thread, item(92824), &sources, "collide");
        assert!(
            thread.region_set_enabled(item(92823), false).unwrap(),
            "the struck part's session is there to stop, so the gate below is not vacuous"
        );
        thread.set_region_clock(Some(t0)).unwrap();

        let route = ObjectCollisionRoute {
            dest: STRUCK_PART,
            pass_collisions: false,
            items: vec![item(92823)],
            detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            root: Some(ObjectCollisionRoot {
                local_id: STRUCK_ROOT,
                items: vec![item(92824)],
                detect: DetectVars::one(collision_det(COLLIDER_A, "box", [12.5, 40.0, 23.0], 7)),
            }),
        };
        thread
            .post_object_collision(ObjectEvent::CollisionStart, route)
            .unwrap();
        thread.set_region_clock(Some(t0)).unwrap();

        assert!(
            read_log(&thread, item(92823)).is_empty(),
            "2942 is clear for a stopped script: its declared handler no longer subscribes the event"
        );
        assert_eq!(
            log_pairs(&thread, item(92824)),
            vec![(ObjectEvent::CollisionStart, PostedOutcome::Ran)],
            "the root took the collision on its own mask, as 2954 gives it"
        );
        thread.stop().unwrap();
    }
}
