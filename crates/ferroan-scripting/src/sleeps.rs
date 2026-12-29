// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The P4.19o function-sleep recording, and the match against it.
//!
//! `fixtures/script-oracle/sleeps.txt` is written by `tools/script-oracle`
//! (P4.19): a real Phlox engine at the pin ran ten sections on the frozen
//! engine clock moved by hand, with the engine's shipped anti-abuse defaults —
//! every throttle on and NotecardPause at sl — and recorded the sleep each
//! function left: the 15 ms after a throttled say and none with the chat
//! throttle off, the 200 ms of `llSetPos`, `llSetRot` and `llSetLocalRot`,
//! email's 20 s, an IM's 2 s, the 50 ms link back-pressure beside an empty
//! receiver's control, the notecard count and line pauses, the reset storm's
//! 5 s, and the `llHTTPRequest` sleeps — 80 ms on the core throttle's refusal
//! and none with the in-flight throttle off, the queue-pressure sleep at 48,
//! 1 and none ms, and (Q372's first-pass review, check 4) the eight refusal
//! pauses: a second on the outbound-filter and media-type refusals with the
//! chat throttle either way, their sleeps unconditional, 15 ms with the
//! throttle on and none with it off on the odd-options, invalid-flag and
//! valueless-custom-header refusals, and none with the throttle either way on
//! the three custom-header refusals the pin answers without a pause at all.
//! `sleeps.lsl` holds the scripts behind the marker lines.
//!
//! PR #513 re-scoped the oracle rows: P4.19o recorded and verified the C#
//! side, and P4.23 (Q275) is the row that implements the sleep numbers and
//! runs the compare against this file. The engine environment carries the
//! functions the recording names now. The five chat calls the scene answers —
//! `llWhisper`, `llShout`, `llOwnerSay`, `llRegionSay` and `llRegionSayTo` —
//! take `ChatSleep`'s 15 ms on the answer their handler gives, the three pose
//! writes take their 200 ms, and `llMessageLinked`'s back-pressure takes its
//! 50 ms under `[InWorldz.Phlox] LinkMessageThrottle`; the other six sections'
//! numbers landed with their own rows, each beside the const its module doc
//! names in `crates/ferroan-scene/src/sleeps.rs`. `llSay` is the one call the
//! native binding serves rather than the scene, and its 15 ms is carried at the
//! call rather than where the host drains the outbox: `executor.cpp`'s
//! `ll_start_say` packs the say as before and then adds the sleep and marks the
//! host asleep, under a `t_chat_throttle` the shim holds and
//! `ferroan_executor_set_chat_throttle` sets from `ScriptThread::set_engine_throttles`
//! — the same install `frame/run.rs` 510 runs before any script, so a region
//! reads the operator's ini and a bare thread, which is the pin's CLI harness,
//! reads the harness's own off. The pin parks the handler there too
//! (`LSLSystemAPI.cs` 248-249 with `PhloxExecutionScheduler.cs` 1458 and
//! 1492-1495), so the compare in `ferroan-scene`'s `frame/tests/sleeps_run.rs`
//! reads the `say` section's wake of 15 and state of `Sleeping` and not a
//! completed run. `docs/found/Q275.md` records the shape and the one divergence
//! from it.
//!
//! The pause belongs to the pin's wrapper and not to the transport both halves
//! share. `ScriptShoutError` (`LSLSystemAPI.cs` 269-272 at Pin10) is
//! `ShoutError` plus `ChatSleep`; the bare `ShoutError` (658-662) sends the same
//! line on `DEBUG_CHANNEL` and sleeps nothing, so the script's own next line
//! runs at once. `executor.cpp` has an emitter for each — `script_shout_error`
//! and `shout_error` — over the one transport, and `ll_start_say`'s park is gated
//! on `t_chat_throttle` and on the bare form's hold of it being off. A
//! diagnostic the pin raises bare therefore parks nothing: `llAdjustDamage`'s
//! denial (20148), the two regex catches (15649-15653 and 12423-12424) and the
//! four `osAES` refusals (11888-11889) among them.
//!
//! The test below is the recording side: the digest covers the file, the
//! script hashes tie it to `sleeps.lsl`, the recorded revision is the
//! project's Pin10 (docs/REFERENCES.md), the engine is the pin's Phlox, every
//! line is one the recorder writes, and the facts the row names are the facts
//! recorded — each sleep's wake and the run state behind it. The controls are
//! what a wrong implementation would miss: a sleep with the chat throttle off,
//! a sleep with an empty receiver, a sleep past the pressure threshold, a
//! sleep with the in-flight throttle off, the three parameter refusals' 15 ms
//! with the chat throttle off, and the three custom-header refusals the pin
//! answers with no pause at all — each is recorded as none.
//!
//! The run compare is `crates/ferroan-scene/src/frame/tests/sleeps_run.rs`,
//! which drives `sleeps.lsl`'s own scripts on the frame's injected clock and
//! reads its expected figures off this file rather than off a literal.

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

    /// The pin's refusal text, as `LSLSystemAPI.ShoutError` prefixes and shouts
    /// it on DEBUG_CHANNEL: "Script error: " plus the throttle's own words
    /// (`LSLSystemAPI.cs`, the llHTTPRequest refusal).
    const REFUSAL: &str = "Script error: llHTTPRequest: request throttled: too many HTTP requests from this object or owner.";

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

    /// P4.19o's recording against the row: every sleep the row names, its wake
    /// on the frozen clock and the run state behind it, and the four controls
    /// that rule a wrong implementation out. The expected values are the
    /// recording; the run-side compare is `frame/tests/sleeps_run.rs` in
    /// `ferroan-scene`, which reads these same lines off the same file.
    #[test]
    fn the_sleeps_recording_matches_the_p4_19o_row() {
        let text = include_str!("../../../fixtures/script-oracle/sleeps.txt");
        let digest = include_str!("../../../fixtures/script-oracle/sleeps.sha256");
        let lsl = include_str!("../../../fixtures/script-oracle/sleeps.lsl");

        // The digest is this set's own (`sleeps.sha256`, written by
        // the oracle beside the recording, Q432), so the file this test reads
        // is the pinned one and not an edited copy.
        assert_eq!(sha256(text.as_bytes()), digest.trim());

        // The header: the pin, the engine, and the twenty-two script hashes.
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
                _ => panic!("unknown header line in sleeps.txt: {line}"),
            }
        }
        // The recording is of the project's Pin10, the checkout the oracle
        // runs. The literal is bound to the reference record itself: the
        // fixture's pin equals the literal, and the literal is the revision of
        // the pin table's OpenSim-Tranquillity row in docs/REFERENCES.md.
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

        // The scripts behind the sleeps.lsl markers are the scripts the
        // recording hashes, in the same order.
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
        assert_eq!(
            parts.len(),
            scripts.len(),
            "the marker count and the hash count differ"
        );
        for ((lsl_name, lsl_body), (script_name, sha)) in parts.iter().zip(&scripts) {
            assert_eq!(lsl_name, script_name);
            assert_eq!(sha256(lsl_body.as_bytes()), *sha, "script {script_name}");
        }

        // The ten sections, in the order the row names the behaviors.
        let sections = split_sections(text);
        assert_eq!(
            sections
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            [
                "say",
                "moves",
                "email",
                "im",
                "link",
                "notecard",
                "storm",
                "http-capped",
                "http-pressure",
                "http-refusals"
            ]
        );

        // ── The throttled say: 15 ms, and none with the throttle off ─────────
        assert_eq!(
            sections[0].1,
            [
                "chat-throttle true",
                "say wake 15",
                "say state Sleeping",
                "owner-say wake 15",
                "owner-say state Sleeping",
                "said say",
                "chat-throttle false",
                "say-off wake none",
                "say-off state Waiting",
            ],
            "the say section is not the throttled 15 ms with its control"
        );

        // ── The 200 ms move sleeps ───────────────────────────────────────────
        assert_eq!(
            sections[1].1,
            [
                "set-pos wake 200".to_owned(),
                "set-pos state Sleeping".to_owned(),
                "set-rot wake 200".to_owned(),
                "set-rot state Sleeping".to_owned(),
                "set-local-rot wake 200".to_owned(),
                "set-local-rot state Sleeping".to_owned(),
            ],
            "the move section is not the three 200 ms sleeps"
        );

        // ── Email's 20 s and an IM's 2 s ─────────────────────────────────────
        assert_eq!(
            sections[2].1,
            [
                "email wake 20000".to_owned(),
                "email state Sleeping".to_owned()
            ],
            "the email section is not the 20 s sleep"
        );
        assert_eq!(
            sections[3].1,
            ["im wake 2000".to_owned(), "im state Sleeping".to_owned()],
            "the im section is not the 2 s sleep"
        );

        // ── The 50 ms link back-pressure, beside an empty receiver ───────────
        assert_eq!(
            sections[4].1,
            [
                "drive 1 wake none".to_owned(),
                "drive 1 state Waiting".to_owned(),
                "receiver-queue 63".to_owned(),
                "drive 2 wake 50".to_owned(),
                "drive 2 state Sleeping".to_owned(),
            ],
            "the link section is not the empty-receiver control and the 50 ms back-pressure"
        );

        // ── The notecard pauses: the shipped sl preset, 100 ms each ──────────
        assert_eq!(
            sections[5].1,
            [
                "notecard-pause sl".to_owned(),
                "count wake 100".to_owned(),
                "count state Sleeping".to_owned(),
                "line wake 100".to_owned(),
                "line state Sleeping".to_owned(),
            ],
            "the notecard section is not the two 100 ms pauses"
        );

        // ── The reset storm's 5 s ────────────────────────────────────────────
        assert_eq!(
            sections[6].1,
            [
                "chat-throttle false".to_owned(),
                "resets 6".to_owned(),
                "throttled-at 6".to_owned(),
                "reset-sleeps 1".to_owned(),
                "storm state Sleeping".to_owned(),
                "storm wake 5000".to_owned(),
                "warned-count 1".to_owned(),
                "entries 6".to_owned(),
                "entries after wake 7".to_owned(),
            ],
            "the storm section is not the sixth reset's 5 s sleep"
        );

        // ── The llHTTPRequest cap sleep: 80 ms, and none with it off ─────────
        let refusal_hex = REFUSAL
            .bytes()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert_eq!(
            sections[7].1,
            [
                "in-flight-throttle true".to_owned(),
                "requests 4".to_owned(),
                format!("said 2147483647 {refusal_hex}"),
                "capped wake 80".to_owned(),
                "capped state Sleeping".to_owned(),
                "in-flight-throttle false".to_owned(),
                format!("said-off 2147483647 {refusal_hex}"),
                "capped-off wake none".to_owned(),
                "capped-off state Waiting".to_owned(),
            ],
            "the http-capped section is not the refusal's 80 ms with its control"
        );
        // The shouted bytes decode to the pin's refusal text, so a fixture
        // edited by hand cannot carry a different error.
        for line in sections[7]
            .1
            .iter()
            .filter(|line| line.starts_with("said ") || line.starts_with("said-off "))
        {
            let rest = line
                .strip_prefix("said ")
                .or_else(|| line.strip_prefix("said-off "))
                .expect("a said line");
            let (channel, hex) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("a said line carries channel and hex: {line}"));
            assert_eq!(
                channel, "2147483647",
                "the refusal is not on DEBUG_CHANNEL: {line}"
            );
            assert_eq!(
                hex_bytes(hex),
                REFUSAL.as_bytes(),
                "the shouted text is not the pin's: {line}"
            );
        }

        // ── The queue-pressure sleep: 48 at 63 queued, 1 at 39, none at 38 ───
        assert_eq!(
            sections[8].1,
            [
                "fill 64".to_owned(),
                "queued 63 wake 48 state Sleeping".to_owned(),
                "fill 40".to_owned(),
                "queued 39 wake 1 state Sleeping".to_owned(),
                "fill 39".to_owned(),
                "queued 38 wake none state Waiting".to_owned(),
                "queue drained 0".to_owned(),
            ],
            "the http-pressure section is not the scaling sleep with its threshold edge"
        );

        // ── Q372's refusal pauses: a second on the filter and media-type
        // refusals with the chat throttle either way, 15 ms on the three
        // parameter refusals with it on and none with it off, and none either
        // way on the three custom-header refusals the pin answers with no
        // pause — the section's negative controls ─────────────────────────────
        assert_eq!(
            sections[9].1,
            [
                "chat-throttle true".to_owned(),
                "filter wake 1000 state Sleeping".to_owned(),
                "mime wake 1000 state Sleeping".to_owned(),
                "odd-options wake 15 state Sleeping".to_owned(),
                "invalid-flag wake 15 state Sleeping".to_owned(),
                "valueless-custom-header wake 15 state Sleeping".to_owned(),
                "content-type wake none state Waiting".to_owned(),
                "proxy-name wake none state Waiting".to_owned(),
                "header-cut wake none state Waiting".to_owned(),
                "chat-throttle false".to_owned(),
                "filter-off wake 1000 state Sleeping".to_owned(),
                "mime-off wake 1000 state Sleeping".to_owned(),
                "odd-options-off wake none state Waiting".to_owned(),
                "invalid-flag-off wake none state Waiting".to_owned(),
                "valueless-custom-header-off wake none state Waiting".to_owned(),
                "content-type-off wake none state Waiting".to_owned(),
                "proxy-name-off wake none state Waiting".to_owned(),
                "header-cut-off wake none state Waiting".to_owned(),
            ],
            "the http-refusals section is not the eight refusal pauses with the \
             chat throttle's two readings"
        );
    }
}
