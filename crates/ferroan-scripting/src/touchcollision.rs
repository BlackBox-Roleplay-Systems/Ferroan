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
//! posts. Ferroan's engine environment has no touch or collision delivery yet
//! (`crates/ferroan-scripting/src/executor.cpp` registers the memory
//! functions, Say, the region stats, the pure string functions and the integer
//! conversions, and none of them delivers a touch or a collision), so the
//! recording has no run to match here.
//! The test below is the recording side: the digest covers the file, the six
//! script hashes tie it to `touchcollision.lsl`, the recorded revision is the
//! project's Pin10 (docs/REFERENCES.md), the engine is the pin's Phlox, every
//! line is one the recorder writes, and the facts the row names are the facts
//! recorded — the one touch event with the toucher's detect record, the folded
//! grab update whose offset rides the next repeat, the repeats held at 99 and
//! 199 ms and run at 100 and 200 and stopped by `touch_end`, the handler-less
//! script's drop with the same detect record the handled script ran, and the
//! land collision's empty detect array and ground argument.
//!
//! Q272 adds the run compare against this file; its expected values are the
//! recording, not the C# lines the plan cites.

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
        let defaults = include_str!("../../../fixtures/script-oracle/default.txt");
        let flood = include_str!("../../../fixtures/script-oracle/flood.txt");
        let strings = include_str!("../../../fixtures/script-oracle/strings.txt");
        let overflow = include_str!("../../../fixtures/script-oracle/overflow.txt");
        let reset = include_str!("../../../fixtures/script-oracle/reset.txt");
        let permissions = include_str!("../../../fixtures/script-oracle/permissions.txt");
        let int = include_str!("../../../fixtures/script-oracle/int.txt");
        let int_kill = include_str!("../../../fixtures/script-oracle/int-kill.txt");
        let parse = include_str!("../../../fixtures/script-oracle/parsestring2list.txt");
        let min_delay = include_str!("../../../fixtures/script-oracle/mindelay.txt");
        let timers = include_str!("../../../fixtures/script-oracle/timers.txt");
        let vec = include_str!("../../../fixtures/script-oracle/vec.txt");
        let json = include_str!("../../../fixtures/script-oracle/json.txt");
        let json_get = include_str!("../../../fixtures/script-oracle/json-lone-surrogate-get.txt");
        let json_list =
            include_str!("../../../fixtures/script-oracle/json-lone-surrogate-list.txt");
        let text = include_str!("../../../fixtures/script-oracle/touchcollision.txt");
        let digest = include_str!("../../../fixtures/script-oracle/digest.txt");
        let lsl = include_str!("../../../fixtures/script-oracle/touchcollision.lsl");

        // The digest covers the whole recording set — default, flood, strings,
        // overflow, reset, permissions, int, int-kill, parsestring2list,
        // mindelay, timers, vec, the three json recordings and touchcollision,
        // joined in that order.
        assert_eq!(
            sha256(
                format!(
                    "{defaults}{flood}{strings}{overflow}{reset}{permissions}{int}{int_kill}{parse}{min_delay}{timers}{vec}{json}{json_get}{json_list}{text}"
                )
                .as_bytes()
            ),
            digest.trim()
        );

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
}
