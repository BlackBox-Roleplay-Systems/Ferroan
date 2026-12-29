// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The P4.F3.9 URL calls (Q373) against the pin's recording. The recording
//! is `fixtures/script-oracle/url.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the pin over six module states: no module at
//! all, the module disabled with [Network] missing and with the host name
//! unset, enabled with localhost and both listeners, at the cap, and enabled
//! without the https listener. `url.lsl` is the one script every section
//! rez'd, and its hash is the recording's `script` line.
//!
//! Each section is replayed here on the Ferroan engine with the recording's
//! own module facts: the bridge is the region's `ScriptUrlHost` over the
//! ported URL module (`lsl_http`, Q334), and the worker entry
//! `ScriptThread::region_start` drives the session as the production frame
//! will once it opens a URL module with the session. Every said line must
//! match the recording byte for byte after the same normalization the tool
//! applied - the random keys the module drew become `<code1>` and `<code2>`
//! in the order the script first said them, and the ports become their
//! tokens - and the grants are checked against the values the replay really
//! used: the event's key is the key the request returned, and the event's
//! URL is the module's URL for that key on the replay's own port. The
//! no-module section keeps its literal NULL_KEY: that constant is the
//! evidence there, not a random draw.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use ferroan_region::{
    lsl_http::{UrlConfig, UrlModule},
    url_host::{RegionUrlSource, ScriptUrlHost},
};
use ferroan_scripting::{
    CHANGED_REGION_START, EngineLayout, HostSay, RegionNote, RegionSink, ScriptThread,
    StartRouting, UrlHost, UrlHostSource, UrlSeat,
};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The pin's fixed window that proves something did not happen
/// (`tools/region-trace-oracle` `Settle`: 200 ms).
const SETTLE: Duration = Duration::from_millis(200);

/// The replay's own ports. The recording normalized the pin's ports to
/// tokens, so the normalizer below replaces these exactly as the tool
/// replaced the pin's; the comparison never sees a raw port.
const HTTP_PORT: u32 = 8080;
const HTTPS_PORT: u32 = 8443;

/// The fixed ids of the replay: none of them appears in the recording.
fn item_id() -> Uuid {
    Uuid::from_u128(0x0373_0000_0000_0000_0000_0000_0000_0001)
}
fn asset_id() -> Uuid {
    Uuid::from_u128(0x0373_0000_0000_0000_0000_0000_0000_0002)
}
fn part_id() -> Uuid {
    Uuid::from_u128(0x0373_0000_0000_0000_0000_0000_0000_0003)
}
fn group_id() -> Uuid {
    Uuid::from_u128(0x0373_0000_0000_0000_0000_0000_0000_0004)
}

const RECORDING: &str = include_str!("../../../fixtures/script-oracle/url.txt");
const SCRIPT: &str = include_str!("../../../fixtures/script-oracle/url.lsl");
// The digest is this set's own (`url.sha256`, written by the oracle beside
// the recording, Q432's per-set convention), so no other set's files are
// joined here.
const DIGEST: &str = include_str!("../../../fixtures/script-oracle/url.sha256");

/// One recorded section: its name, the module line and the said lines the
/// recording holds (already normalized by the tool).
struct Section {
    name: String,
    module: String,
    said: Vec<String>,
}

/// What a section's module line says about the module the replay builds.
struct Facts {
    absent: bool,
    enabled: bool,
    host: String,
    https: bool,
    total: i32,
}

fn sections() -> Vec<Section> {
    let mut out = Vec::new();
    let mut current: Option<Section> = None;
    for line in RECORDING.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("section ") {
            if let Some(done) = current.take() {
                out.push(done);
            }
            current = Some(Section {
                name: name.to_owned(),
                module: String::new(),
                said: Vec::new(),
            });
            continue;
        }
        let Some(section) = current.as_mut() else {
            continue;
        };
        if let Some(module) = line.strip_prefix("module ") {
            section.module = module.to_owned();
        } else if let Some(said) = line.strip_prefix("said ") {
            section.said.push(said.to_owned());
        }
        // The event, queue and runstate lines are the tool's own trace of
        // the pin's engine; the replay compares the says and checks the
        // session finished below.
    }
    if let Some(done) = current {
        out.push(done);
    }
    assert_eq!(out.len(), 6, "the url recording holds six sections");
    out
}

fn section(name: &str) -> Section {
    sections()
        .into_iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"))
}

fn facts(module_line: &str) -> Facts {
    // "absent"
    // "disabled host - total <n>"
    // "enabled host <host> http <http-port> [https <https-port>] total <n>"
    if module_line == "absent" {
        return Facts {
            absent: true,
            enabled: false,
            host: String::new(),
            https: false,
            total: 0,
        };
    }
    let words: Vec<&str> = module_line.split(' ').collect();
    assert!(
        words[0] == "disabled" || words[0] == "enabled",
        "the module line is neither: {module_line}"
    );
    let host = words
        .iter()
        .position(|word| *word == "host")
        .and_then(|index| words.get(index + 1))
        .unwrap_or_else(|| panic!("the module line carries no host: {module_line}"));
    let total = words
        .iter()
        .position(|word| *word == "total")
        .and_then(|index| words.get(index + 1))
        .unwrap_or_else(|| panic!("the module line carries no total: {module_line}"));
    Facts {
        absent: false,
        enabled: words[0] == "enabled",
        host: (*host).to_owned(),
        https: words.contains(&"https"),
        total: total.parse().expect("the module line's total is a number"),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Splits an event line's text after "event <status> " into the key and the
/// bracketed body: the body runs from the first " [" to the last "]", so the
/// pin's own brackets inside an error string stay inside it.
fn parse_event(line: &str) -> (String, String, String) {
    let rest = line
        .strip_prefix("event ")
        .unwrap_or_else(|| panic!("an event line is missing its prefix: {line}"));
    let (status, after) = rest
        .split_once(' ')
        .unwrap_or_else(|| panic!("an event line is missing its status: {line}"));
    let open = after
        .find(" [")
        .unwrap_or_else(|| panic!("an event line carries no bracketed body: {line}"));
    assert!(
        after.ends_with(']'),
        "an event line does not close its body: {line}"
    );
    (
        status.to_owned(),
        after[..open].to_owned(),
        after[open + 2..after.len() - 1].to_owned(),
    )
}

/// The tool's normalization, mirrored exactly: the two random keys become
/// their tokens in the order the script first said them (the no-module
/// section keeps its literal NULL_KEY, as the tool did), and the replay's
/// ports become the tokens the recording holds.
fn normalize(text: &str, k1: &str, k2: &str, with_module: bool) -> String {
    let mut text = text.to_owned();
    if with_module {
        text = text.replace(k1, "<code1>").replace(k2, "<code2>");
    }
    text.replace(&format!("localhost:{HTTP_PORT}/"), "localhost:<http-port>/")
        .replace(
            &format!("localhost:{HTTPS_PORT}/"),
            "localhost:<https-port>/",
        )
}

/// The denial body of the recording's first denial: the exact reason the
/// pin's module posted, which the disabled replay's config carries.
fn denied_reason(said: &[String]) -> String {
    for line in said {
        if line.starts_with("event URL_REQUEST_DENIED ") {
            return parse_event(line).2;
        }
    }
    panic!("the section recorded no denial");
}

/// A sink that hands every note to the test, and the collector that takes
/// every say once, then the pin's settle window, which must add nothing.
fn channel_sink() -> (RegionSink, mpsc::Receiver<RegionNote>) {
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    (sink, rx)
}

fn says_then_settle(notes: &mpsc::Receiver<RegionNote>, count: usize) -> Vec<HostSay> {
    let mut says = Vec::new();
    while says.len() < count {
        match notes.recv_timeout(WAIT) {
            Ok(RegionNote::Says(more)) => says.extend(more),
            // The drive's event trace: this test reads the says, and the
            // region's delivery ignores these too (P4.6).
            Ok(RegionNote::Ran(_)) => {}
            Ok(RegionNote::Fault(fault)) => panic!("the session faulted: {fault}"),
            Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
            Err(error) => panic!("only {} says arrived: {error}", says.len()),
        }
    }
    // The settle window: the session must add nothing - no further says,
    // no fault, no kill. The drive's Ran trace is expected output of every
    // start (P4.6): the region's delivery ignores these too, so a Ran note
    // inside the window is not something arriving.
    loop {
        match notes.recv_timeout(SETTLE) {
            Ok(RegionNote::Ran(_)) => continue,
            Ok(note) => panic!("a note arrived inside the settle window: {note:?}"),
            Err(_) => break,
        }
    }
    says
}

/// One section's replay: the recording's module facts into the region's
/// bridge over the ported module, the recorded script through the worker
/// entry, and every say the session made. The session must finish - the
/// engine's queue drained, every posted event ran.
fn replay(section: &Section) -> (Vec<HostSay>, String, String) {
    let facts = facts(&section.module);
    let module = if facts.absent {
        None
    } else {
        let config = UrlConfig {
            enabled: facts.enabled,
            // The disabled module's own error text is the recording's first
            // denial body - the pin's literal, not a constant of the test.
            error: if facts.enabled {
                String::new()
            } else {
                denied_reason(&section.said)
            },
            host: if facts.enabled {
                facts.host.clone()
            } else {
                String::new()
            },
            http_port: if facts.enabled { HTTP_PORT } else { 0 },
            https_port: if facts.enabled && facts.https {
                HTTPS_PORT
            } else {
                0
            },
            total_urls: facts.total,
            shard: "OpenSim".to_owned(),
            user_agent: String::new(),
        };
        Some(Arc::new(Mutex::new(
            UrlModule::new(config).expect("the recorded facts build a module"),
        )))
    };

    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = item_id();
    let (sink, notes) = channel_sink();
    let bridge: Option<Arc<dyn UrlHost>> = module.map(|module| {
        Arc::new(ScriptUrlHost::new(module, item, part_id(), group_id())) as Arc<dyn UrlHost>
    });
    // The routing the region's `decide` hands the thread for a fresh start:
    // the storing part, no stored choice, the shipped ini's layout. The
    // recorded script compiles on Phlox, so the routing only names the
    // object if a compile refuses, and that stays an ordinary error.
    let routing = StartRouting {
        object: part_id(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    };
    let start = thread
        .region_start(
            item,
            asset_id(),
            SCRIPT.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing,
            bridge,
        )
        .expect("the start is admitted");
    assert!(
        start.ran_state_entry,
        "the recorded script ran its state_entry"
    );
    let says = says_then_settle(&notes, section.said.len());

    let until = Instant::now() + WAIT;
    loop {
        let state = thread
            .region_state(item)
            .expect("the held state reads")
            .expect("the session is held");
        if state.finished {
            break;
        }
        assert!(Instant::now() < until, "the session never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    thread.stop().expect("the thread stops");

    let (k1, k2) = keys_of(&says);
    (says, k1, k2)
}

/// The two keys the script said its requests returned: the second and third
/// says, each "<call> <key>".
fn keys_of(says: &[HostSay]) -> (String, String) {
    let text = |index: usize| -> String {
        let say = &says[index];
        assert_eq!(say.channel, 0, "the script said off channel 0");
        String::from_utf8(say.message.clone()).expect("the say is text")
    };
    let req = text(1);
    let sec = text(2);
    assert!(
        req.starts_with("req "),
        "the second say is the request's key: {req}"
    );
    assert!(
        sec.starts_with("sec "),
        "the third say is the secure key: {sec}"
    );
    let k1 = req["req ".len()..].to_owned();
    let k2 = sec["sec ".len()..].to_owned();
    Uuid::parse_str(&k1).expect("the request returned a key");
    Uuid::parse_str(&k2).expect("the secure request returned a key");
    (k1, k2)
}

/// The section's replay against its recording: every said line matches byte
/// for byte after the tool's normalization, and each event line carries the
/// values the replay really used - the key is the key that request returned,
/// and a grant's body is the module's URL for that key on the replay's own
/// port, while a denial's body is the reason the recording holds.
fn compare(section: &Section, says: &[HostSay], k1: &str, k2: &str) {
    let facts = facts(&section.module);
    let with_module = !facts.absent;
    let raw: Vec<String> = says
        .iter()
        .map(|say| {
            assert_eq!(say.channel, 0, "the script said off channel 0");
            String::from_utf8(say.message.clone()).expect("the say is text")
        })
        .collect();
    assert_eq!(
        raw.len(),
        section.said.len(),
        "the replay said a different number of lines"
    );

    let events: Vec<&String> = raw
        .iter()
        .filter(|line| line.starts_with("event "))
        .collect();
    let recorded: Vec<&String> = section
        .said
        .iter()
        .filter(|line| line.starts_with("event "))
        .collect();
    assert_eq!(
        events.len(),
        recorded.len(),
        "the replay ran a different number of events"
    );
    for (position, (line, recorded_line)) in events.iter().zip(recorded.iter()).enumerate() {
        let (status, id, body) = parse_event(line);
        let (recorded_status, recorded_id, recorded_body) = parse_event(recorded_line);
        assert_eq!(
            status, recorded_status,
            "event {position} ran a different status"
        );
        let key = if position == 0 { k1 } else { k2 };
        assert_eq!(
            normalize(&id, k1, k2, with_module),
            recorded_id,
            "event {position} belongs to a different request"
        );
        if status == "URL_REQUEST_GRANTED" {
            let expected = if position == 1 && facts.https {
                format!("https://{}:{HTTPS_PORT}/lslhttps/{key}/", facts.host)
            } else {
                format!("http://{}:{HTTP_PORT}/lslhttp/{key}/", facts.host)
            };
            assert_eq!(
                body, expected,
                "the grant at event {position} carries a different URL"
            );
        } else {
            assert_eq!(
                body, recorded_body,
                "the denial at event {position} carries a different reason"
            );
        }
    }

    for (index, line) in raw.iter().enumerate() {
        assert_eq!(
            normalize(line, k1, k2, with_module),
            section.said[index],
            "said line {index} differs"
        );
    }
}

/// The recording is the pin's, it is of this script, and the set's own
/// digest covers it.
#[test]
fn the_recording_is_the_pins_and_of_this_script() {
    assert_eq!(
        sha256_hex(RECORDING.as_bytes()),
        DIGEST.trim(),
        "url.txt does not match its url.sha256"
    );
    let mut pin: Option<&str> = None;
    let mut engine: Option<&str> = None;
    let mut script: Option<&str> = None;
    for line in RECORDING.lines() {
        if let Some(value) = line.strip_prefix("pin ") {
            pin = Some(value);
        } else if let Some(value) = line.strip_prefix("engine ") {
            engine = Some(value);
        } else if let Some(value) = line.strip_prefix("script ") {
            script = Some(value);
        }
    }
    assert_eq!(pin, Some(PIN), "url.txt is not the recording at the pin");
    assert_eq!(
        engine,
        Some("InWorldz.Phlox"),
        "url.txt was not recorded on the pinned Phlox engine"
    );
    assert_eq!(
        script,
        Some(sha256_hex(SCRIPT.as_bytes()).as_str()),
        "url.txt is not the recording of url.lsl"
    );
}

/// No module: the engine's own returns - NULL_KEY from both requests, 0 from
/// the free count, and a release that reaches nothing. The keys stay literal:
/// the constant is the evidence, not a random draw.
#[test]
fn no_module_returns_the_pins_nulls_and_zeros() {
    let section = section("no-module");
    assert_eq!(section.module, "absent", "the section records no module");
    let (says, k1, k2) = replay(&section);
    assert_eq!(
        k1, "00000000-0000-0000-0000-000000000000",
        "the no-module request returned the null key"
    );
    assert_eq!(k2, k1, "the no-module secure request returned the null key");
    assert!(
        says.iter().all(|say| !say.message.starts_with(b"event ")),
        "the no-module section ran no event"
    );
    compare(&section, &says, &k1, &k2);
}

/// The [Network] section missing: the pin's own error text, drawn from the
/// recording's first denial, denies both requests, and the free count is the
/// disabled module's 0 - its total was never read.
#[test]
fn a_missing_network_section_denies_with_the_pins_error() {
    let section = section("network-missing");
    let facts = facts(&section.module);
    assert!(!facts.enabled, "the section records a disabled module");
    assert_eq!(facts.total, 0, "the disabled module read no total");
    let (says, k1, k2) = replay(&section);
    assert_ne!(
        k1, "00000000-0000-0000-0000-000000000000",
        "a disabled module still draws its key"
    );
    assert_eq!(
        denied_reason(&section.said),
        "[Network] configuration missing, HTTP listener for LSL disabled",
        "the recording carries the pin's missing-network text"
    );
    compare(&section, &says, &k1, &k2);
}

/// The host name unset: the pin's own unset-host text denies both requests.
#[test]
fn an_unset_host_denies_with_the_pins_error() {
    let section = section("host-unset");
    let facts = facts(&section.module);
    assert!(!facts.enabled, "the section records a disabled module");
    assert_eq!(facts.total, 0, "the disabled module read no total");
    let (says, k1, k2) = replay(&section);
    assert_ne!(
        k1, "00000000-0000-0000-0000-000000000000",
        "a disabled module still draws its key"
    );
    assert_eq!(
        denied_reason(&section.said),
        "ExternalHostNameForLSL not defined in configuration, HTTP listener for LSL disabled",
        "the recording carries the pin's unset-host text"
    );
    compare(&section, &says, &k1, &k2);
}

/// Enabled with both listeners: both requests grant, each event's key is the
/// key its request returned, each body is the module's URL for that key with
/// the legacy ending slash, and the handler's releases free the URLs back.
#[test]
fn an_enabled_module_grants_both_urls_and_frees_them_back() {
    let section = section("enabled");
    let facts = facts(&section.module);
    assert!(facts.enabled, "the section records an enabled module");
    assert!(facts.https, "the section records both listeners");
    assert_eq!(facts.host, "localhost", "the section records the host");
    assert_eq!(facts.total, 1000, "the section records the total");
    let (says, k1, k2) = replay(&section);
    assert_ne!(k1, k2, "the two requests drew different keys");
    compare(&section, &says, &k1, &k2);
}

/// At the cap: the first request takes the only slot, the second is denied
/// with the pin's too-many text, and the release frees the slot back.
#[test]
fn the_cap_denies_the_second_request() {
    let section = section("at-cap");
    let facts = facts(&section.module);
    assert!(facts.enabled, "the section records an enabled module");
    assert_eq!(facts.total, 1, "the section records a total of one");
    let (says, k1, _k2) = replay(&section);
    assert_ne!(k1, "00000000-0000-0000-0000-000000000000");
    let denial = says
        .iter()
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .find(|line| line.starts_with("event URL_REQUEST_DENIED "))
        .expect("the section records a denial");
    assert_eq!(
        parse_event(&denial).2,
        "Too many URLs already open",
        "the cap denial carries the pin's text"
    );
    compare(&section, &says, &k1, &_k2);
}

/// Enabled without the https listener: the http request grants, the secure
/// request is denied with the empty body the pin posts when its https server
/// is null.
#[test]
fn a_missing_https_listener_denies_the_secure_request() {
    let section = section("secure-off");
    let facts = facts(&section.module);
    assert!(facts.enabled, "the section records an enabled module");
    assert!(!facts.https, "the section records no https listener");
    let (says, k1, _k2) = replay(&section);
    assert_ne!(k1, "00000000-0000-0000-0000-000000000000");
    let denial = says
        .iter()
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .find(|line| line.starts_with("event URL_REQUEST_DENIED "))
        .expect("the section records a denial");
    assert_eq!(
        parse_event(&denial).2,
        "",
        "the secure-off denial carries the empty body"
    );
    compare(&section, &says, &k1, &_k2);
}

/// The region's source answers a bridge for **every** seat, including one whose
/// module is off, and the bridge it boxes reaches the module the source holds.
///
/// This is the seat-side half of Q844a's door and the claim the frame's own
/// replay cannot make: a disabled module needs a bridge to answer *through*,
/// because `UrlModule.cs` 227-231 posts the denial with the module's own error
/// text when `m_enabled` is false, and the absence of a module is a different
/// answer (`LSLSystemAPI.cs` 15397-15399, `UUID.Zero`). A region whose
/// `[Network]` gate refused therefore installs the source and its scripts get
/// the denial, which is what the recording's two disabled rows carry.
///
/// The second half is the seat the frame cannot name: one with no root. The pin
/// would charge the URL to the root's UUID (`UrlModule.cs` 243), and refusing
/// such a seat would refuse a URL the pin grants, so the source answers it and
/// the module charges the nil key.
#[test]
fn the_region_source_answers_a_bridge_for_a_disabled_module_and_a_rootless_seat() {
    let module = Arc::new(Mutex::new(
        UrlModule::new(UrlConfig {
            enabled: false,
            error: "[Network] configuration missing, HTTP listener for LSL disabled".to_owned(),
            host: String::new(),
            http_port: 0,
            https_port: 0,
            total_urls: 0,
            shard: "OpenSim".to_owned(),
            user_agent: String::new(),
        })
        .expect("a disabled module builds"),
    ));
    let source = RegionUrlSource::new(Arc::clone(&module));

    let bridge = source
        .host(UrlSeat {
            item: item_id(),
            part: part_id(),
            group: group_id(),
        })
        .expect("the source answers a seat whose module is off");
    assert_eq!(
        bridge.free_urls(),
        0,
        "a module with no total has no free URLs"
    );
    let answer = bridge
        .request(false)
        .expect("the disabled module answers rather than faults");
    assert_eq!(answer.status, "URL_REQUEST_DENIED");
    assert_eq!(
        answer.body, "[Network] configuration missing, HTTP listener for LSL disabled",
        "the denial carries the module's own error text, not the nil key"
    );

    let rootless = source
        .host(UrlSeat {
            item: item_id(),
            part: part_id(),
            group: Uuid::nil(),
        })
        .expect("a seat with no root still gets a bridge");
    assert_eq!(rootless.free_urls(), 0);
}

/// The source's module is the one the region's inbound listener matches a
/// request in: both ends hold the same `Arc`, so a grant's code is a code the
/// listener can look up.
#[test]
fn the_region_source_hands_out_the_module_it_holds() {
    let module = Arc::new(Mutex::new(
        UrlModule::new(UrlConfig {
            enabled: true,
            error: String::new(),
            host: "localhost".to_owned(),
            http_port: 9000,
            https_port: 0,
            total_urls: 10,
            shard: "OpenSim".to_owned(),
            user_agent: String::new(),
        })
        .expect("an enabled module builds"),
    ));
    let source = RegionUrlSource::new(Arc::clone(&module));
    let held = source.module();
    assert!(
        Arc::ptr_eq(&held, &module),
        "the source handed out a module that is not the region's"
    );
    assert_eq!(held.lock().expect("the module's lock").free_urls(), 10);
}
