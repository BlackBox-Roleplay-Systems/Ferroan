// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The pinned scheduler's region-trace capture, read the same way by every
//! test that compares against it (Q799).
//!
//! `fixtures/region-trace/trace.txt` is written by `tools/region-trace-oracle`
//! from the pin's own `Tests/InWorldz.Phlox.Tests` `SchedulerHarness`. Three test
//! binaries read it: `tests/region_trace.rs`, which compares the region start's
//! event order and lifetime; `tests/script_lifecycle.rs`, which compares the
//! lifecycle acts Q799 added and the item's flag Q878 writes; and
//! `tests/thread_save.rs`, which reads the figure a stopped row carries (Q878).
//! The parser and the pin line live here so the three cannot drift, as
//! `tests/rot_harness/mod.rs` gives the two rotation tests.
//!
//! Each test binary compiles this module on its own, so a reader one binary
//! never calls is dead code in the other. The digest only `region_trace.rs`
//! hashes rides in its; what is left here is the part every reader needs — the
//! source, the facts and the says — which is why the module carries the allow
//! below. `thread_save.rs` reads one fact of one scenario and leaves the source
//! and the names it does not need unused, and a lint that fires per binary would
//! otherwise make every reader here a reader every binary has to call.
#![allow(dead_code)]

/// The pin the capture is of. A capture taken anywhere else fails here rather
/// than comparing quietly.
pub const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

pub const TRACE: &str = include_str!("../../../../fixtures/region-trace/trace.txt");

/// One captured scenario: its name, the source the pin ran, the says in order
/// (`channel`, `message bytes`) and the fact lines beside them.
pub struct Scenario {
    pub name: String,
    pub source: Vec<u8>,
    pub said: Vec<(i32, Vec<u8>)>,
    pub facts: Vec<(String, String)>,
}

impl Scenario {
    /// One recorded fact, as the string it was captured as.
    pub fn fact(&self, key: &str) -> Option<&str> {
        self.facts
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// A recorded fact that has to be there: a scenario whose key went missing
    /// fails the test that reads it, and not silently compares against nothing.
    pub fn requires(&self, key: &str) -> &str {
        self.fact(key)
            .unwrap_or_else(|| panic!("the {} scenario records no {key}", self.name))
    }

    /// The source the pin ran, as the text the script thread compiles.
    pub fn source_text(&self) -> &str {
        std::str::from_utf8(&self.source).expect("the capture's source is UTF-8")
    }

    /// The recorded says as the host's own say type, in the order they ran.
    pub fn says(&self) -> Vec<ferroan_scripting::HostSay> {
        self.said
            .iter()
            .map(|(channel, message)| ferroan_scripting::HostSay {
                channel: *channel,
                message: message.clone(),
            })
            .collect()
    }
}

fn parse() -> Vec<Scenario> {
    let mut out = Vec::new();
    let mut current: Option<Scenario> = None;
    for line in TRACE.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(pin) = line.strip_prefix("pin ") {
            assert_eq!(pin, PIN, "the capture was taken off the pin");
            continue;
        }
        if let Some(name) = line.strip_prefix("scenario ") {
            if let Some(done) = current.take() {
                out.push(done);
            }
            current = Some(Scenario {
                name: name.to_owned(),
                source: Vec::new(),
                said: Vec::new(),
                facts: Vec::new(),
            });
            continue;
        }
        let Some(scenario) = current.as_mut() else {
            continue;
        };
        if let Some(source) = line.strip_prefix("source ") {
            scenario.source = source.as_bytes().to_vec();
        } else if let Some(rest) = line.strip_prefix("said ") {
            let (channel, message) = rest
                .split_once(':')
                .expect("a said line is channel:message");
            scenario.said.push((
                channel.parse().expect("a said channel is a number"),
                message.as_bytes().to_vec(),
            ));
        } else if line != "said" {
            let (key, value) = line.split_once(' ').expect("a fact line is key value");
            scenario.facts.push((key.to_owned(), value.to_owned()));
        }
    }
    if let Some(done) = current {
        out.push(done);
    }
    out
}

/// The capture's scenarios, in the order the tool wrote them.
pub fn scenarios() -> Vec<Scenario> {
    parse()
}

/// One scenario by name.
pub fn scenario(name: &str) -> Scenario {
    scenarios()
        .into_iter()
        .find(|scenario| scenario.name == name)
        .unwrap_or_else(|| panic!("the fixture records no {name} scenario"))
}

/// One word of a scenario's `lifetime` line. The line is a single recorded fact
/// carrying several `key=value` words — `interpreter`, `all-scripts`,
/// `general-enable` and `run-state` — so a figure inside it is read out rather
/// than asked for by name, which is why Q878's held start and its saved row,
/// whose witness is a scenario's own lifetime, have this and not
/// [`Scenario::requires`].
pub fn lifetime_word(trace: &Scenario, key: &str) -> String {
    let prefix = format!("{key}=");
    let lifetime = trace.requires("lifetime");
    lifetime
        .split(' ')
        .find_map(|word| word.strip_prefix(prefix.as_str()))
        .map(str::to_owned)
        .unwrap_or_else(|| panic!("the capture's lifetime line carries no {key}: {lifetime}"))
}

/// The same, as the boolean a Ferroan read answers: `SchedulerHarness.StatusOf`
/// spells the scheduler's `GeneralEnable` as `True` or `False`.
pub fn lifetime_flag(trace: &Scenario, key: &str) -> bool {
    match lifetime_word(trace, key).as_str() {
        "True" => true,
        "False" => false,
        other => panic!("the capture's lifetime {key} is neither True nor False: {other}"),
    }
}
