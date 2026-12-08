// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The P4.19c listens recording and the P4.7 match against it.
//!
//! `fixtures/script-oracle/listens.txt` is written by `tools/script-oracle`
//! (P4.19): a real Phlox engine at the pin delivered chat to listens under
//! the shipped caps. The file carries the filter chain Phlox applies in
//! order - channel, then distance, then name, key and message
//! (`PhloxListenManager.DeliverChat`) - a prim not hearing itself, the 64,
//! 1000 and 20 caps, a refused 65th listen, and a speaker exactly at the
//! range not heard (the range test is `>=` on the squared distance). The
//! chain's order is shown from the side effects the checks leave, because the
//! checks themselves are pure predicates and their deliveries are the same
//! under any order. The distance probe's far speaker says what would time out
//! the probe's name and message regexes, and both probe listeners staying
//! active with no notice shows the distance check ran before them, while the
//! same speakers from inside the range time both out
//! (`PhloxListenManager.RegexMatches`). The three order probes do the same
//! for the name, key and message checks against each other: each pairs a
//! check that refuses with a later regex that times out, so the pin's order -
//! name (563), key (568), message (572) - is the only one that leaves the
//! first listener switched off and the other two active. The key check and
//! the exact comparisons are pure, but ordering one against a regex check is
//! observable through that regex's timeout side effect.
//!
//! P4.7 (Q241) implements the listens against this file, and its expected
//! values are the recording. This test matches the file now: the digest
//! covers it, the script hash ties it to `listens.lsl`, the heard lines are
//! exactly the five the filters let through, every refused line is a chat the
//! scene carried and the listener did not get, the caps are the shipped 64,
//! 1000 and 20, the 65th listen is refused by the -1 its own call returns -
//! kept beside the 64 successes, as the pin's ListenCapConfigTests check that
//! return - the region fills at 1000, the rate window delivers 20 of 25, and
//! the speaker exactly at the 20 m say range is the one not heard. Ferroan's
//! own listen delivery comes with P4.7; until then this is the recording side
//! of the match.

#![cfg(test)]

mod tests {
    /// One chat line: the speaker, the channel and the message, as the scene
    /// carried it.
    struct Chat {
        speaker: String,
        channel: i64,
        message: String,
    }

    /// One listen line: what Phlox posted to the listener, the four arguments
    /// the VM hands the handler.
    #[derive(PartialEq, Debug)]
    struct Heard {
        channel: i64,
        name: String,
        key: String,
        message: String,
    }

    /// One order probe's registration, as the engine holds it for the handle
    /// `osListenRegex` returned: the channel, the name and message filters, the
    /// key filter and the `osListenRegex` bitfield.
    struct OrderListen {
        role: String,
        channel: i64,
        name: String,
        key: String,
        msg: String,
        bits: i64,
        handle: i64,
    }

    /// One order probe's speaker: its prim, where it stands and what it is
    /// named, which is what the name check compares.
    struct OrderSpeaker {
        role: String,
        id: String,
        at: (f64, f64, f64),
        name: String,
    }

    /// One order probe's stage: the handle its registration returned, what the
    /// manager says the listener is now, and the notices that stage shouted.
    struct OrderStage {
        role: String,
        handle: i64,
        state: String,
        notices: i64,
    }

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn unhex(text: &str) -> String {
        let bytes: Vec<u8> = text
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                let digit = |c: u8| match c {
                    b'0'..=b'9' => c - b'0',
                    b'a'..=b'f' => c - b'a' + 10,
                    _ => panic!("not hex: {}", String::from_utf8_lossy(pair)),
                };
                (digit(pair[0]) << 4) | digit(pair[1])
            })
            .collect();
        String::from_utf8(bytes).expect("the recording's hex is UTF-8")
    }

    /// A position triple as the recording writes it (`12.5 40 23`).
    fn position(words: &[&str]) -> (f64, f64, f64) {
        let mut parts = words.iter();
        let mut value = || {
            parts
                .next()
                .and_then(|word| word.parse::<f64>().ok())
                .unwrap_or_else(|| panic!("not a position: {words:?}"))
        };
        (value(), value(), value())
    }

    fn distance(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
        let (dx, dy, dz) = (a.0 - b.0, a.1 - b.1, a.2 - b.2);
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    /// P4.19c's listens recording against the row: what Phlox delivered under
    /// the shipped caps, and the numbers the row names. The expected numbers
    /// are the recording; the row itself gives the filter order - shown by the
    /// order probe's timeouts, since the checks' delivery alone is the same
    /// under any order - the caps, the refused 65th listen and its kept -1,
    /// and the exact-range refusal.
    #[test]
    fn the_listens_recording_matches_the_p4_19c_row() {
        let defaults = include_str!("../../../fixtures/script-oracle/default.txt");
        let flood = include_str!("../../../fixtures/script-oracle/flood.txt");
        let detect = include_str!("../../../fixtures/script-oracle/detect.txt");
        let text = include_str!("../../../fixtures/script-oracle/listens.txt");
        let digest = include_str!("../../../fixtures/script-oracle/digest.txt");
        let script = include_str!("../../../fixtures/script-oracle/listens.lsl");

        // The digest covers the whole recording set, and the run is of this script.
        assert_eq!(
            sha256(format!("{defaults}{flood}{detect}{text}").as_bytes()),
            digest.trim()
        );

        let mut engine = None;
        let mut script_hash = None;
        let mut caps = None;
        let mut ranges = None;
        let mut listener = None;
        let mut listener_at = None;
        let mut speakers: Vec<(String, String, (f64, f64, f64))> = Vec::new();
        let mut chats: Vec<Chat> = Vec::new();
        let mut heard: Vec<Heard> = Vec::new();
        let mut rate = None;
        let mut fills: Vec<(i64, i64, i64, i64)> = Vec::new();
        let mut listens = None;
        let mut queue = None;
        // The order probe's recording: the prims, the pin's timing case, the
        // chats it carried, the handles the registrations returned, what each
        // stage left the two probe listeners, and the notices they shouted.
        let mut probe_listener_at = None;
        let mut probe_far_at = None;
        let mut probe_near_at = None;
        let mut probe_evil: Option<String> = None;
        let mut probe_input: Option<String> = None;
        let mut probe_chats: Vec<(String, i64, String)> = Vec::new();
        let mut probe_handles: Option<(i64, i64)> = None;
        let mut probe_far: Option<(i64, String, i64, String, i64)> = None;
        let mut probe_near: Option<(i64, String, i64, String, i64)> = None;
        let mut probe_notices: Vec<String> = Vec::new();
        // The name, key and message order probe's recording: the listener, the
        // exact name and the timing case, each probe's registration as the
        // engine holds it, its speaker, the line the scene carried, what the
        // listener is left with and the notices it shouted.
        let mut order_listener_at = None;
        let mut order_exact: Option<String> = None;
        let mut order_evil: Option<String> = None;
        let mut order_input: Option<String> = None;
        let mut order_listens: Vec<OrderListen> = Vec::new();
        let mut order_speakers: Vec<OrderSpeaker> = Vec::new();
        let mut order_chats: Vec<(String, i64, String)> = Vec::new();
        let mut order_stages: Vec<OrderStage> = Vec::new();
        let mut order_notices: Vec<String> = Vec::new();
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", _] => {}
                ["engine", name] => engine = Some(*name),
                ["script", hash] => script_hash = Some(*hash),
                [
                    "caps",
                    "per-script",
                    per_script,
                    "per-region",
                    per_region,
                    "rate",
                    rate_cap,
                ] => {
                    caps = Some((
                        per_script.parse().unwrap(),
                        per_region.parse().unwrap(),
                        rate_cap.parse().unwrap(),
                    ));
                }
                ["ranges", "whisper", whisper, "say", say, "shout", shout] => {
                    ranges = Some((
                        whisper.parse().unwrap(),
                        say.parse().unwrap(),
                        shout.parse().unwrap(),
                    ));
                }
                ["listener", name, id, "owner", _owner, "at", ..] => {
                    assert_eq!(*name, "Listener");
                    listener = Some(*id);
                    listener_at = Some(position(&words[6..]));
                }
                ["speaker", name, id, "at", ..] => {
                    speakers.push(((*name).to_owned(), (*id).to_owned(), position(&words[4..])));
                }
                // The rate run's own prims; the rate line carries the result.
                ["ratee", ..] | ["burst", ..] => {}
                ["chat", speaker, channel, hex] => chats.push(Chat {
                    speaker: (*speaker).to_owned(),
                    channel: channel.parse().unwrap(),
                    message: unhex(hex),
                }),
                ["listen", channel, name, key, hex] => heard.push(Heard {
                    channel: channel.parse().unwrap(),
                    name: (*name).to_owned(),
                    key: (*key).to_owned(),
                    message: unhex(hex),
                }),
                ["rate", sent, delivered, refused] => {
                    rate = Some((
                        sent.parse().unwrap(),
                        delivered.parse().unwrap(),
                        refused.parse().unwrap(),
                    ));
                }
                // The 65th call's own return, kept apart from the totals: the
                // pin's ListenCapConfigTests check it is -1, and a totals-only
                // line would also accept an earlier refusal with a 65th taken.
                ["fill", script, accepted, refused, over] => fills.push((
                    script.parse().unwrap(),
                    accepted.parse().unwrap(),
                    refused.parse().unwrap(),
                    over.parse().unwrap(),
                )),
                ["listens", total] => listens = Some(*total),
                ["queue", left] => queue = Some(*left),
                // The order probe: the pin's own timing case (a name and a
                // message regex that time out) shows which checks the engine
                // reaches, from the side effects they leave.
                ["probe", "listener", _name, _id, "at", ..] => {
                    probe_listener_at = Some(position(&words[5..]));
                }
                ["probe", "speaker", "far", _id, "at", ..] => {
                    probe_far_at = Some(position(&words[5..]));
                }
                ["probe", "speaker", "near", _id, "at", ..] => {
                    probe_near_at = Some(position(&words[5..]));
                }
                ["probe", "evil", hex] => probe_evil = Some(unhex(hex)),
                ["probe", "input", hex] => probe_input = Some(unhex(hex)),
                ["probe", "chat", role, channel, hex] => {
                    probe_chats.push(((*role).to_owned(), channel.parse().unwrap(), unhex(hex)))
                }
                ["probe", "handles", message, name] => {
                    probe_handles = Some((message.parse().unwrap(), name.parse().unwrap()))
                }
                ["probe", "far", m, m_state, n, n_state, "notices", refused] => {
                    probe_far = Some((
                        m.parse().unwrap(),
                        (*m_state).to_owned(),
                        n.parse().unwrap(),
                        (*n_state).to_owned(),
                        refused.parse().unwrap(),
                    ))
                }
                ["probe", "near", m, m_state, n, n_state, "notices", refused] => {
                    probe_near = Some((
                        m.parse().unwrap(),
                        (*m_state).to_owned(),
                        n.parse().unwrap(),
                        (*n_state).to_owned(),
                        refused.parse().unwrap(),
                    ))
                }
                ["probe", "notice", hex] => probe_notices.push(unhex(hex)),
                // The name, key and message order probes. The registration
                // line carries what the engine holds for the handle the call
                // returned, so the pairing of a refusing check with a timing
                // regex is in the file and not only in the tool.
                ["order", "listener", _name, _id, "at", ..] => {
                    order_listener_at = Some(position(&words[5..]));
                }
                ["order", "exact", hex] => order_exact = Some(unhex(hex)),
                ["order", "evil", hex] => order_evil = Some(unhex(hex)),
                ["order", "input", hex] => order_input = Some(unhex(hex)),
                [
                    "order",
                    "listen",
                    role,
                    channel,
                    "name",
                    name,
                    "key",
                    key,
                    "msg",
                    msg,
                    "bits",
                    bits,
                    "handle",
                    handle,
                ] => order_listens.push(OrderListen {
                    role: (*role).to_owned(),
                    channel: channel.parse().unwrap(),
                    name: unhex(name),
                    key: (*key).to_owned(),
                    msg: unhex(msg),
                    bits: bits.parse().unwrap(),
                    handle: handle.parse().unwrap(),
                }),
                ["order", "speaker", role, id, "at", .., "name", name] => {
                    order_speakers.push(OrderSpeaker {
                        role: (*role).to_owned(),
                        id: (*id).to_owned(),
                        at: position(&words[5..words.len() - 2]),
                        name: unhex(name),
                    })
                }
                ["order", "chat", role, channel, hex] => {
                    order_chats.push(((*role).to_owned(), channel.parse().unwrap(), unhex(hex)))
                }
                ["order", role, handle, state, "notices", count] => order_stages.push(OrderStage {
                    role: (*role).to_owned(),
                    handle: handle.parse().unwrap(),
                    state: (*state).to_owned(),
                    notices: count.parse().unwrap(),
                }),
                ["order", "notice", hex] => order_notices.push(unhex(hex)),
                _ => panic!("unknown line in listens.txt: {line}"),
            }
        }

        // The run is the pin's Phlox on the listener script.
        assert_eq!(engine, Some("InWorldz.Phlox"));
        assert_eq!(script_hash, Some(sha256(script.as_bytes()).as_str()));

        // The caps the row names: 64 per script, 1000 per region, 20 a second.
        assert_eq!(caps, Some((64, 1000, 20)));
        // The ranges are the shipped defaults, so the say range the exact-range
        // case turns on is 20 m.
        assert_eq!(ranges, Some((10, 20, 100)));

        assert!(listener.is_some(), "the recording has no listener");
        let listener_at = listener_at.expect("the recording has no listener position");
        let speaker = |name: &str| {
            speakers
                .iter()
                .find(|(speaker, _, _)| speaker == name)
                .unwrap_or_else(|| panic!("the recording has no speaker {name}"))
        };
        let named = speaker("Named");
        let inside = speaker("Inside");
        let edge = speaker("Edge");
        let other = speaker("Other");

        // The script registers the four listens the chain turns on: the plain
        // channel, the name, the key and the message filters, with the Named
        // speaker's key as the key filter's literal.
        assert!(
            script.contains("llListen(11, \"\", NULL_KEY, \"\");"),
            "the script does not register the plain listen"
        );
        assert!(
            script.contains("llListen(12, \"Named\", NULL_KEY, \"\");"),
            "the script does not register the name filter"
        );
        assert!(
            script.contains(&format!(
                "llListen(13, \"\", \"{id}\", \"\");",
                id = named.1
            )),
            "the script does not register the key filter on the Named speaker"
        );
        assert!(
            script.contains("llListen(14, \"\", NULL_KEY, \"exact words\");"),
            "the script does not register the message filter"
        );

        // The filter chain, in the order Phlox applies it: channel, then
        // distance, then name, key and message. The five heard lines are
        // exactly the lines the filters let through, in delivery order; the
        // order itself is the order probe's evidence below, since these lines
        // alone are the same under any order of the checks.
        assert_eq!(
            heard,
            vec![
                Heard {
                    channel: 11,
                    name: "Named".to_owned(),
                    key: named.1.clone(),
                    message: "hello there".to_owned(),
                },
                Heard {
                    channel: 12,
                    name: "Named".to_owned(),
                    key: named.1.clone(),
                    message: "hi".to_owned(),
                },
                Heard {
                    channel: 13,
                    name: "Named".to_owned(),
                    key: named.1.clone(),
                    message: "keyed".to_owned(),
                },
                Heard {
                    channel: 14,
                    name: "Named".to_owned(),
                    key: named.1.clone(),
                    message: "exact words".to_owned(),
                },
                Heard {
                    channel: 11,
                    name: "Inside".to_owned(),
                    key: inside.1.clone(),
                    message: "nearby".to_owned(),
                },
            ],
            "the listener heard more or fewer than the five the filters let"
        );

        // Every heard line is a chat the scene carried, from the speaker whose
        // key the line holds.
        for line in &heard {
            assert!(
                chats.iter().any(|chat| chat.speaker == line.name
                    && chat.channel == line.channel
                    && chat.message == line.message),
                "the listener heard {} {:?} which the scene never carried",
                line.channel,
                line.message
            );
        }

        // The refusals, one per filter and the self case: each is a chat the
        // scene carried and the listener did not get.
        let refused = |speaker: &str, channel: i64, message: &str| {
            assert!(
                chats.iter().any(|chat| chat.speaker == speaker
                    && chat.channel == channel
                    && chat.message == message),
                "the scene never carried {speaker}'s {message:?} on {channel}"
            );
            assert!(
                !heard.iter().any(|line| line.channel == channel
                    && line.message == message
                    && line.name == speaker),
                "{speaker}'s {message:?} on {channel} was heard although the row refuses it"
            );
        };
        // A prim does not hear itself: the listener's own say on its own channel.
        refused("Listener", 11, "myself");
        // Channel: the listener holds no listen on 21.
        refused("Named", 21, "wrong channel");
        // Name: channel 12 answers only the name the filter holds.
        refused("Other", 12, "hi");
        // Key: channel 13 answers only the key the filter holds.
        refused("Other", 13, "keyed");
        // Message: channel 14 answers only the exact message.
        refused("Named", 14, "almost exact");

        // Distance: the speaker exactly at the say range is not heard, and the
        // speaker just inside it is. The positions are the recording's, and
        // the range is the recording's say range.
        let say_range = ranges.expect("the recording has no ranges").1 as f64;
        assert_eq!(
            distance(edge.2, listener_at),
            say_range,
            "the Edge speaker is not exactly at the range"
        );
        refused("Edge", 11, "at the edge");
        assert!(
            distance(inside.2, listener_at) < say_range,
            "the Inside speaker is not inside the range"
        );
        // Other's two refusals above are the name and key filters' evidence,
        // and that evidence holds only while Other stands inside the say
        // range: beyond it the distance check would refuse the same two
        // lines and the filters would show nothing.
        assert!(
            distance(other.2, listener_at) < say_range,
            "the Other speaker is not inside the range, so its refusals show no filter"
        );

        // The distance probe: the distance check is one of the chain's checks
        // whose order the recording can show, because the name and message
        // checks leave a side effect when their regex times out
        // (PhloxListenManager.RegexMatches switches the listener off and the
        // owner is told once). The far speaker is beyond the say range and the
        // near speaker inside it, both named with the input the pin's own
        // timing case uses (ListenRegexTimeoutTests' Evil pattern and its 30-a
        // Victim input). If the engine reached the name or message check before
        // the distance check, the far speaker's say would time a regex out; the
        // far stage shows both probe listeners still active and no notice, and
        // the near stage times both out with the pin's notice. That orders the
        // distance check against the two regex checks; the three order probes
        // below order the name, key and message checks against each other, the
        // same side effect reaching the pure checks.
        assert_eq!(
            probe_evil.as_deref(),
            Some("(a+)+$"),
            "the probe does not run the pin's timing pattern"
        );
        assert_eq!(
            probe_input.as_deref(),
            Some(format!("{}!", "a".repeat(30)).as_str()),
            "the probe does not run the pin's timing input"
        );
        let probe_at = probe_listener_at.expect("the recording has no probe listener");
        let probe_far_at = probe_far_at.expect("the recording has no probe far speaker");
        let probe_near_at = probe_near_at.expect("the recording has no probe near speaker");
        assert!(
            distance(probe_far_at, probe_at) >= say_range,
            "the probe far speaker is not beyond the say range"
        );
        assert!(
            distance(probe_near_at, probe_at) < say_range,
            "the probe near speaker is not inside the say range"
        );
        // Each speaker said the input on both probe channels, and the scene
        // carried all four lines.
        let mut probe_chat_keys: Vec<(String, i64)> = probe_chats
            .iter()
            .map(|(role, channel, _)| (role.clone(), *channel))
            .collect();
        probe_chat_keys.sort();
        assert_eq!(
            probe_chat_keys,
            vec![
                ("far".to_owned(), 41),
                ("far".to_owned(), 42),
                ("near".to_owned(), 41),
                ("near".to_owned(), 42),
            ],
            "the probe speakers did not each say on the message and name channels"
        );
        for (_, _, message) in &probe_chats {
            assert_eq!(
                message,
                probe_input
                    .as_deref()
                    .expect("the recording has no probe input"),
                "a probe chat did not carry the pin's timing input"
            );
        }
        let (message_handle, name_handle) =
            probe_handles.expect("the recording has no probe handles");
        assert!(
            message_handle > 0 && name_handle > 0,
            "the probe registrations returned {} and {}",
            message_handle,
            name_handle
        );
        let (far_m, far_m_state, far_n, far_n_state, far_notices) =
            probe_far.expect("the recording has no probe far stage");
        let (near_m, near_m_state, near_n, near_n_state, near_notices) =
            probe_near.expect("the recording has no probe near stage");
        assert_eq!(
            (far_m, far_n),
            (message_handle, name_handle),
            "the far stage does not name the probe handles"
        );
        assert_eq!(
            (near_m, near_n),
            (message_handle, name_handle),
            "the near stage does not name the probe handles"
        );
        assert_eq!(
            (far_m_state.as_str(), far_n_state.as_str(), far_notices),
            ("active", "active", 0),
            "the far speaker reached the name or message check although it is beyond the range"
        );
        assert_eq!(
            (near_m_state.as_str(), near_n_state.as_str(), near_notices),
            ("disabled", "disabled", 2),
            "the near speaker did not time both probe regexes out"
        );
        assert_eq!(
            probe_notices.len(),
            near_notices as usize,
            "the recording does not carry one notice per shouted timeout"
        );
        for notice in &probe_notices {
            // The pin's own texts: the shout's prefix (LSLSystemAPI.ShoutError)
            // over the manager's notice (PhloxListenManager 644).
            assert_eq!(
                notice, "Script error: osListenRegex: pattern timed out; listener disabled",
                "the probe notice is not the pin's"
            );
        }

        // The name, key and message order probes. The key check and the exact
        // name and message comparisons are pure, so a delivery alone cannot
        // order them - but RegexMatches leaves a side effect when its regex
        // times out (PhloxListenManager 619-642: the listener is switched off
        // and the owner is told once), and ordering a regex check against a
        // pure check is observable through it. Each probe below pairs a check
        // that refuses with a later regex that times out, and the pin's order -
        // name (563), key (568), message (572) - is the only one that leaves
        // the first listener switched off with one notice and the other two
        // active with none:
        //
        //   a key ahead of the name leaves all three active with no notice,
        //   because the first probe's key refuses before its name regex runs;
        //   a message ahead of the key switches the second probe's listener
        //   off as well, and a message ahead of the name switches the third
        //   one off.
        //
        // The registrations are the engine's own, read back out of the manager,
        // so the pairing is in the file: the first probe's name filter is the
        // timing pattern behind a key no speaker carries, and the other two
        // hold their pattern as the message filter.
        assert_eq!(
            order_evil.as_deref(),
            Some("(a+)+$"),
            "the order probes do not run the pin's timing pattern"
        );
        assert_eq!(
            order_input.as_deref(),
            Some(format!("{}!", "a".repeat(30)).as_str()),
            "the order probes do not run the pin's timing input"
        );
        let order_at = order_listener_at.expect("the recording has no order probe listener");
        let order_input = order_input
            .clone()
            .expect("the recording has no order probe input");
        let order_exact = order_exact.expect("the recording has no order probe exact name");
        // The third probe's exact name matches none of the speakers, so that
        // check refuses before the message regex can run.
        assert_ne!(
            order_exact, order_input,
            "the order probe's exact name is the speaker's name, so the name check cannot refuse"
        );
        assert_eq!(
            order_listens.len(),
            3,
            "the recording does not carry three registrations"
        );
        assert_eq!(
            order_speakers.len(),
            3,
            "the recording does not carry three speakers"
        );
        assert_eq!(
            order_chats.len(),
            3,
            "the recording does not carry three probe lines"
        );
        assert_eq!(
            order_stages.len(),
            3,
            "the recording does not carry three probe stages"
        );
        let order_role = |role: &str| {
            let listen = order_listens
                .iter()
                .find(|found| found.role == role)
                .unwrap_or_else(|| panic!("the recording has no {role} registration"));
            let speaker = order_speakers
                .iter()
                .find(|found| found.role == role)
                .unwrap_or_else(|| panic!("the recording has no {role} speaker"));
            let chat = order_chats
                .iter()
                .find(|(found, ..)| found == role)
                .unwrap_or_else(|| panic!("the recording has no {role} chat line"));
            let stage = order_stages
                .iter()
                .find(|found| found.role == role)
                .unwrap_or_else(|| panic!("the recording has no {role} stage"));
            (listen, speaker, chat, stage)
        };
        let mut seen_handles = Vec::new();
        let mut seen_channels = Vec::new();
        for role in ["name-key", "key-msg", "name-msg"] {
            let (listen, speaker, chat, stage) = order_role(role);
            // Each probe's speaker stands inside the say range, so the distance
            // check lets its line through and the probe's own checks are met.
            assert!(
                distance(speaker.at, order_at) < say_range,
                "the {role} speaker is not inside the say range, so its probe shows no check"
            );
            // Every speaker is named with the input and says it, so whichever
            // of the two regex checks runs first runs on the pin's timing case.
            assert_eq!(
                speaker.name, order_input,
                "the {role} speaker is not named with the pin's timing input"
            );
            assert_eq!(
                chat.2, order_input,
                "the {role} probe line does not carry the pin's timing input"
            );
            assert_eq!(
                chat.1, listen.channel,
                "the {role} line is not on its own channel"
            );
            // One script numbers its own listens from 1, so the three handles
            // and the three channels are distinct: two alike would mean two
            // probes described one listener and the recording would prove less.
            assert!(
                !seen_handles.contains(&listen.handle),
                "the {role} probe shares handle {} with another",
                listen.handle
            );
            assert!(
                !seen_channels.contains(&listen.channel),
                "the {role} probe shares channel {} with another",
                listen.channel
            );
            seen_handles.push(listen.handle);
            seen_channels.push(listen.channel);
            // The stage line names the handle its registration returned.
            assert_eq!(
                stage.handle, listen.handle,
                "the {role} stage does not name its handle"
            );
        }
        // The first probe: the timing pattern as the name filter, behind a key
        // no speaker carries. The name runs first at the pin and times out.
        let (listen, speaker, _, stage) = order_role("name-key");
        assert_eq!(
            listen.name, "(a+)+$",
            "the name-key probe does not hold the pattern as its name filter"
        );
        assert_eq!(
            listen.msg, "",
            "the name-key probe holds a message filter as well"
        );
        assert_eq!(
            listen.bits, 1,
            "the name-key probe is not registered as a name regex"
        );
        assert_ne!(
            listen.key, speaker.id,
            "the name-key probe's key filter is the speaker's key, so the key check cannot refuse"
        );
        assert_eq!(
            (stage.state.as_str(), stage.notices),
            ("disabled", 1),
            "the name check did not run before the key check"
        );
        // The second probe: a key no speaker carries ahead of the timing
        // pattern as the message filter. The key refuses first at the pin.
        let (listen, speaker, _, stage) = order_role("key-msg");
        assert_eq!(
            listen.name, "",
            "the key-msg probe holds a name filter as well"
        );
        assert_eq!(
            listen.msg, "(a+)+$",
            "the key-msg probe does not hold the pattern as its message filter"
        );
        assert_eq!(
            listen.bits, 2,
            "the key-msg probe is not registered as a message regex"
        );
        assert_ne!(
            listen.key, speaker.id,
            "the key-msg probe's key filter is the speaker's key, so the key check cannot refuse"
        );
        assert_eq!(
            (stage.state.as_str(), stage.notices),
            ("active", 0),
            "the key check did not run before the message check"
        );
        // The third probe: an exact name no speaker carries ahead of the timing
        // pattern as the message filter. The name refuses first at the pin.
        let (listen, _, _, stage) = order_role("name-msg");
        assert_eq!(
            listen.name, order_exact,
            "the name-msg probe does not hold the recorded exact name"
        );
        assert_eq!(
            listen.msg, "(a+)+$",
            "the name-msg probe does not hold the pattern as its message filter"
        );
        assert_eq!(
            listen.bits, 2,
            "the name-msg probe is not registered as a message regex"
        );
        assert_eq!(
            listen.key, "00000000-0000-0000-0000-000000000000",
            "the name-msg probe's key filter is not NULL_KEY, so the key check \
could be what refuses it and the name check would show nothing"
        );
        assert_eq!(
            (stage.state.as_str(), stage.notices),
            ("active", 0),
            "the name check did not run before the message check"
        );
        // One notice for the one timeout, and it is the pin's text. The count
        // is the stages' own: a stage that counted a notice the file does not
        // carry, or the file carrying one no stage counted, fails here.
        let counted: i64 = order_stages.iter().map(|stage| stage.notices).sum();
        assert_eq!(
            order_notices.len() as i64,
            counted,
            "the recording does not carry one notice per shouted timeout"
        );
        assert_eq!(
            counted, 1,
            "the three probes did not time exactly one regex out"
        );
        assert_eq!(
            order_notices[0], "Script error: osListenRegex: pattern timed out; listener disabled",
            "the order probe notice is not the pin's"
        );

        // The rate cap: the burst of 25 meets one window, 20 are delivered and
        // the rest refused.
        assert_eq!(rate, Some((25, 20, 5)));
        assert_eq!(
            rate.expect("no rate").1,
            caps.expect("no caps").2,
            "the delivered count is not the rate cap"
        );

        // The per-script cap: every fill script takes its 64 and the 65th,
        // made apart, returns -1 - the pin's own ListenCapConfigTests check
        // (AConfigured64GivesAScript64ListensAndThe65thReturnsMinusOne), kept
        // here beside the 64 successes so an earlier refusal with a 65th taken
        // cannot pass as these totals. The 16th meets the region cap first,
        // starting at the 960 the first fifteen hold, and the region stands at
        // 1000.
        assert_eq!(fills.len(), 16, "the recording fills neither cap");
        for (index, fill) in fills.iter().enumerate() {
            let (script, accepted, refused, over) = *fill;
            assert_eq!(script, index as i64 + 1);
            assert_eq!(
                accepted + refused,
                64,
                "fill {script} did not try 64 listens"
            );
            if script < 16 {
                assert_eq!(
                    (accepted, refused, over),
                    (64, 0, -1),
                    "fill {script} was not refused the 65th listen"
                );
            } else {
                assert_eq!(
                    (accepted, refused, over),
                    (40, 24, -1),
                    "fill {script} did not meet the region cap at 1000"
                );
            }
        }
        assert_eq!(listens, Some("1000"), "the region does not stand at 1000");

        // The listener's queue is empty at the end of the run.
        assert_eq!(queue, Some("0"));
    }
}
