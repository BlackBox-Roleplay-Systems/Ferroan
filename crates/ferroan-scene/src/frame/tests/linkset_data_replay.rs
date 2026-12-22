// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q440's linkset data against the pin: `fixtures/script-oracle/
//! linkset-data.txt`, the P4.G4.1 recording `tools/script-oracle` wrote from
//! a real Phlox engine at the pin, replayed here on the Ferroan frame — the
//! recording's own three scripts by their own hashes, through the region's
//! half of the pin's `llLinksetData*` chain.
//!
//! What the replay runs is the row's whole named surface, in the pin's own
//! two sections. Section one is the two-prim linkset: the writer in the root
//! runs the row's sequence inside `state_entry` — the write, the overwrite,
//! the same-value write, the read of a missing key, the empty name, the
//! empty value (the delete), the delete of a missing key, the blank key, the
//! counts and the available figures after each step, the reset and the
//! second reset the empty store answers silently — and says every figure.
//! Every change posts `linkset_data` through the pin's chain
//! (`LSLSystemAPI.cs` 17147-17154 → `PhloxEngine.cs` 2070-2088 →
//! `DrainPrimLane` 2022-2058): every LSL item of every part of the group
//! hears it, the writing prim's own included, so the listener in the child
//! and the writer's own handler both say what they received. A fan-out that
//! skipped the writing prim, reordered the events, dropped one, or carried
//! the wrong action or text fails the compare: the recording's `args` lines
//! are checked against the row's sequence, and every `said` line is compared
//! byte for byte per role.
//!
//! Section two is the quota prim: eight writes of a 16384-byte value carry
//! the account past its cap and still answer 0, the ninth and the shrinking
//! write are refused, one delete gives its cost back, and the store the
//! pin's object carries after the run is on the record. The replay reads the
//! same figures back through the frame's own store overlay.
//!
//! The store lines need one note. The pin's `store <role> <shape>` reads the
//! part-level field (`SceneObjectPart.LinksetData`, which for the root is
//! the group's store); Ferroan's overlay is keyed by the root's local id,
//! and the child's read resolves through it — the payload bridge that would
//! route a live store into the part's own `linksetdata` cell is deferred
//! (the stage-2 plan and Q667's note, docs/found/Q440.md). The two answers
//! agree on this fixture: the child never held a store, and the root's was
//! nulled by the reset, so both prims read the pin's null reference and the
//! overlay's absence alike.
//!
//! The compare runs the whole trace, as the on-rez replay's does: every say
//! of every script, every event each drive ran, the store and the queues.
//! The detect counts and the args lines are recording-side ties, not run
//! compares: every detect line is asserted to be the empty array the engine
//! builds from the null `DetectParams`, and the first section's five args
//! lines are matched against the row's sequence as literals — the post's
//! action, name and value reach the compare through the handlers' own said
//! lines, no note carrying them. Nothing is subtracted — the pin's recording
//! and the replay run the same sources, and the digests and script hashes
//! tie the run to them.

use super::*;
use ferroan_scripting::{RanEvent, RegionNote};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const LINKSET_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The window that proves nothing more arrives: a fixed window after the run
/// settled, the shape the link replay's quiet check uses.
const LINKSET_QUIET: Duration = Duration::from_millis(1500);

/// The item ids of the replay's three scripts. The recording names its
/// scripts by the hash of their source and not by an item id, so these are
/// the replay's own, in Q440's binding-id block's neighbourhood; the three
/// hash lines tie the sources to the recording.
const LINKSET_ITEM_WRITER: u128 = 0x4400_0011;
const LINKSET_ITEM_LISTENER: u128 = 0x4400_0012;
const LINKSET_ITEM_QUOTA: u128 = 0x4400_0013;

/// The row's named answers for section one's writer, decoded from the
/// recording's `said` lines: the write, the counts and the available figures
/// after each step, the missing-key read, the empty name's ENOKEY (2), the
/// same-value write's NOUPDATE (5), the blank key's NOUPDATE, the missing
/// key's delete NOTFOUND (4), and the post-reset figures — the count 0, the
/// full available 131072 and the empty read. The exact 27 lines are the
/// second reset's silence on the record: a posted event would add a sixth
/// handler line and a 28th say.
const WRITER_SAYS: [&[u8]; 27] = [
    b"writer entry",
    b"writer w1 0",
    b"writer c1 1",
    b"writer a1 131064",
    b"writer r1 one",
    b"writer w2 0",
    b"writer w3 5",
    b"writer a2 131064",
    b"writer r2 ",
    b"writer w4 2",
    b"writer w5 0",
    b"writer a3 131058",
    b"writer w6 0",
    b"writer a4 131064",
    b"writer r3 ",
    b"writer w7 4",
    b"writer w8 5",
    b"writer c2 1",
    b"writer c3 0",
    b"writer a5 131072",
    b"writer r4 ",
    b"writer done",
    b"writer got 1 alpha one",
    b"writer got 1 alpha two",
    b"writer got 1 gamma v",
    b"writer got 2 gamma ",
    b"writer got 0  ",
];

/// The listener's six lines: its entry and the five events it heard, each
/// with the action, name and value the post carried.
const LISTENER_SAYS: [&[u8]; 6] = [
    b"listener entry",
    b"listener got 1 alpha one",
    b"listener got 1 alpha two",
    b"listener got 1 gamma v",
    b"listener got 2 gamma ",
    b"listener got 0  ",
];

/// The row's named arithmetic for section two's quota script, decoded from
/// the recording: the cost of every write is 16386 (the 2-byte key and the
/// 16384-byte value), the free figure falls by it each time from 114686,
/// clamps at 0 once the eighth write has carried the used figure to 131088
/// — past the cap, and still answered 0 (TB224) — the ninth write and the
/// shrinking write are refused (1), the delete gives one cost back, and the
/// closing figures are the count 7 and the free 16370. The nine handler
/// lines carry the action, the name and the value's first 16 characters,
/// the seed the script doubles.
const QUOTA_SAYS: [&[u8]; 32] = [
    b"quota entry",
    b"quota w0 0",
    b"quota a0 114686",
    b"quota w1 0",
    b"quota a1 98300",
    b"quota w2 0",
    b"quota a2 81914",
    b"quota w3 0",
    b"quota a3 65528",
    b"quota w4 0",
    b"quota a4 49142",
    b"quota w5 0",
    b"quota a5 32756",
    b"quota w6 0",
    b"quota a6 16370",
    b"quota w7 0",
    b"quota a7 0",
    b"quota w8 1",
    b"quota s0 1",
    b"quota d3 0",
    b"quota c 7",
    b"quota f 16370",
    b"quota done",
    b"quota got 1 q0 0123456789abcdef",
    b"quota got 1 q1 0123456789abcdef",
    b"quota got 1 q2 0123456789abcdef",
    b"quota got 1 q3 0123456789abcdef",
    b"quota got 1 q4 0123456789abcdef",
    b"quota got 1 q5 0123456789abcdef",
    b"quota got 1 q6 0123456789abcdef",
    b"quota got 1 q7 0123456789abcdef",
    b"quota got 2 q3 ",
];

/// The five events of section one, in arrival order: the write, the
/// overwrite, the empty value's delete and the reset, with the pin's action
/// codes (`LSL_Constants.cs` 1147-1150 — RESET 0, UPDATE 1, DELETE 2). Both
/// scripts' `args` lines carry the same five, in the same order.
const SECTION1_ARGS: [(i32, &[u8], &[u8]); 5] = [
    (1, b"alpha", b"one"),
    (1, b"alpha", b"two"),
    (1, b"gamma", b"v"),
    (2, b"gamma", b""),
    (0, b"", b""),
];

/// The store line's shape: the pin's null reference, or the count and both
/// account figures the pin's object carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StoreShape {
    Null,
    Account(i32, i32, i32),
}

/// One recorded section: its name and every line it holds, in the recording's
/// order, grouped by the role the recording gives each line.
#[derive(Default)]
struct LinksetSection {
    name: String,
    engine: Option<String>,
    /// Each `script` line's role and hash.
    scripts: Vec<(String, String)>,
    /// Each `prim` line's name, UUID and link number.
    prims: Vec<(String, Uuid, i32)>,
    /// Each `event` line's role and `TYPE outcome`.
    events: Vec<(String, String)>,
    /// Each `detect` line's role and count text (`0` or `null`).
    detects: Vec<(String, String)>,
    /// Each `args` line's role, action and the two texts.
    args: Vec<(String, i32, Vec<u8>, Vec<u8>)>,
    /// Each `said` line's role and message bytes.
    says: Vec<(String, Vec<u8>)>,
    /// Each `store` line's role and shape.
    stores: Vec<(String, StoreShape)>,
    /// Each `queue` line's role and count.
    queues: Vec<(String, usize)>,
}

impl LinksetSection {
    /// One prim's UUID and link number, by the name the recording gives it.
    fn prim(&self, name: &str) -> (Uuid, i32) {
        self.prims
            .iter()
            .find(|(which, _, _)| which == name)
            .map(|(_, uuid, link)| (*uuid, *link))
            .unwrap_or_else(|| panic!("the recording's section holds no {name} prim"))
    }

    /// Every `said` line of one role, in the recording's order.
    fn says_of(&self, role: &str) -> Vec<Vec<u8>> {
        self.says
            .iter()
            .filter(|(r, _)| r == role)
            .map(|(_, bytes)| bytes.clone())
            .collect()
    }

    /// Every `event` line of one role, in the recording's order.
    fn events_of(&self, role: &str) -> Vec<String> {
        self.events
            .iter()
            .filter(|(r, _)| r == role)
            .map(|(_, line)| line.clone())
            .collect()
    }

    /// Every `args` line of one role, in the recording's order.
    fn args_of(&self, role: &str) -> Vec<(i32, Vec<u8>, Vec<u8>)> {
        self.args
            .iter()
            .filter(|(r, _, _, _)| r == role)
            .map(|(_, action, name, value)| (*action, name.clone(), value.clone()))
            .collect()
    }

    /// The `store` line of one role.
    fn store_of(&self, role: &str) -> StoreShape {
        *self
            .stores
            .iter()
            .find(|(r, _)| r == role)
            .map(|(_, shape)| shape)
            .unwrap_or_else(|| panic!("the recording's section holds no store line for {role}"))
    }

    /// The `queue` line of one role.
    fn queue_of(&self, role: &str) -> usize {
        *self
            .queues
            .iter()
            .find(|(r, _)| r == role)
            .map(|(_, count)| count)
            .unwrap_or_else(|| panic!("the recording's section holds no queue line for {role}"))
    }
}

fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            let digit = |c: u8| match c {
                b'0'..=b'9' => c - b'0',
                b'a'..=b'f' => c - b'a' + 10,
                _ => panic!("not hex: {}", String::from_utf8_lossy(pair)),
            };
            if pair.len() != 2 {
                panic!("an odd hex field: {}", String::from_utf8_lossy(pair));
            }
            (digit(pair[0]) << 4) | digit(pair[1])
        })
        .collect()
}

fn linkset_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One role's recorded `script` line against the source text this replay
/// runs: the hash the recording holds for the role must be the SHA-256 of
/// the fixture text itself, or the run below replays a recording made from
/// other sources than the one it feeds the frame.
fn assert_script_ties(section: &LinksetSection, role: &str, source: &str) {
    let recorded = section
        .scripts
        .iter()
        .find(|(r, _)| r == role)
        .unwrap_or_else(|| panic!("the recording holds no {role} script line"));
    assert_eq!(
        recorded.1,
        linkset_sha256(source.as_bytes()),
        "the {role} source is not the recording's {role} script"
    );
}

/// The recording and the ties the replays check before they run anything:
/// the digest over the file, the pin, the two sections in order, the three
/// script lines tied to the three sources this file runs, and each
/// section's strict shape — the scripts, prims, event, detect, args, said,
/// store and queue line counts the row's runs produce.
fn linkset_recording() -> (LinksetSection, LinksetSection) {
    let text = include_str!("../../../../../fixtures/script-oracle/linkset-data.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/linkset-data.sha256");
    assert_eq!(
        linkset_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut pin_seen = 0;
    let mut sections: Vec<LinksetSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        let current = sections.last_mut();
        match (words.next(), words.next()) {
            (Some("pin"), Some(revision)) => {
                assert_eq!(
                    revision, LINKSET_PIN,
                    "linkset-data.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
                assert!(sections.is_empty(), "a pin line follows a section");
                pin_seen += 1;
            }
            (Some("section"), Some(name)) => {
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(LinksetSection {
                    name: (*name).to_owned(),
                    ..Default::default()
                });
            }
            (Some("engine"), Some(name)) => {
                let section =
                    current.unwrap_or_else(|| panic!("an engine line precedes every section"));
                assert!(words.next().is_none(), "an engine line has extra words");
                assert_eq!(
                    name, "InWorldz.Phlox",
                    "the recording is not of the pin's Phlox engine"
                );
                assert!(
                    section.engine.is_none(),
                    "the {} section names two engines",
                    section.name
                );
                section.engine = Some((*name).to_owned());
            }
            (Some("script"), Some(role)) => {
                let section =
                    current.unwrap_or_else(|| panic!("a script line precedes every section"));
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert!(words.next().is_none(), "a script line has extra words");
                section
                    .scripts
                    .push(((*role).to_owned(), (*hash).to_owned()));
            }
            (Some("prim"), Some(which)) => {
                let section =
                    current.unwrap_or_else(|| panic!("a prim line precedes every section"));
                let id = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no uuid"));
                let uuid = id
                    .parse::<Uuid>()
                    .unwrap_or_else(|error| panic!("a prim line's uuid is malformed: {error}"));
                assert_eq!(words.next(), Some("owner"), "a prim line carries no owner");
                let owner = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no owner"));
                owner
                    .parse::<Uuid>()
                    .unwrap_or_else(|error| panic!("a prim line's owner is malformed: {error}"));
                assert_eq!(words.next(), Some("at"), "a prim line carries no position");
                for axis in 0..3 {
                    let figure = words
                        .next()
                        .unwrap_or_else(|| panic!("a prim line's position has no axis {axis}"));
                    figure.parse::<f32>().unwrap_or_else(|error| {
                        panic!("a prim line's position is malformed: {error}")
                    });
                }
                assert_eq!(
                    words.next(),
                    Some("link"),
                    "a prim line carries no link number"
                );
                let link = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no link number"))
                    .parse::<i32>()
                    .unwrap_or_else(|error| {
                        panic!("a prim line's link number is malformed: {error}")
                    });
                assert!(words.next().is_none(), "a prim line has extra words");
                section.prims.push(((*which).to_owned(), uuid, link));
            }
            (Some("event"), Some(role)) => {
                let section =
                    current.unwrap_or_else(|| panic!("an event line precedes every section"));
                let event = words
                    .next()
                    .unwrap_or_else(|| panic!("an event line has no event"));
                let outcome = words
                    .next()
                    .unwrap_or_else(|| panic!("an event line has no outcome"));
                assert!(words.next().is_none(), "an event line has extra words");
                assert!(
                    matches!(outcome, "ran" | "dropped"),
                    "an event line's outcome is neither ran nor dropped: {outcome}"
                );
                section
                    .events
                    .push(((*role).to_owned(), format!("{event} {outcome}")));
            }
            (Some("detect"), Some(role)) => {
                let section =
                    current.unwrap_or_else(|| panic!("a detect line precedes every section"));
                let event = words
                    .next()
                    .unwrap_or_else(|| panic!("a detect line has no event"));
                assert_eq!(
                    event, "LINKSET_DATA",
                    "a detect line is not a linkset data's"
                );
                let count = words
                    .next()
                    .unwrap_or_else(|| panic!("a detect line has no count"));
                assert!(words.next().is_none(), "a detect line has extra words");
                section
                    .detects
                    .push(((*role).to_owned(), (*count).to_owned()));
            }
            (Some("args"), Some(role)) => {
                let section =
                    current.unwrap_or_else(|| panic!("an args line precedes every section"));
                let event = words
                    .next()
                    .unwrap_or_else(|| panic!("an args line has no event"));
                assert_eq!(
                    event, "LINKSET_DATA",
                    "an args line is not a linkset data's"
                );
                let action = words
                    .next()
                    .unwrap_or_else(|| panic!("an args line has no action"))
                    .parse::<i32>()
                    .unwrap_or_else(|error| panic!("an args line's action is malformed: {error}"));
                // The empty text hexes to nothing, so the DELETE and RESET
                // lines end in an empty field; `split(' ')` carries it as the
                // empty word it is.
                let name_hex = words
                    .next()
                    .unwrap_or_else(|| panic!("an args line has no name field"));
                let value_hex = words
                    .next()
                    .unwrap_or_else(|| panic!("an args line has no value field"));
                assert!(words.next().is_none(), "an args line has extra words");
                section.args.push((
                    (*role).to_owned(),
                    action,
                    unhex(name_hex),
                    unhex(value_hex),
                ));
            }
            (Some("said"), Some(role)) => {
                let section =
                    current.unwrap_or_else(|| panic!("a said line precedes every section"));
                let channel = words
                    .next()
                    .unwrap_or_else(|| panic!("a said line has no channel"));
                let bytes = words
                    .next()
                    .unwrap_or_else(|| panic!("a said line has no message"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, "0", "the recording says on a channel other than 0");
                section.says.push(((*role).to_owned(), unhex(bytes)));
            }
            (Some("store"), Some(role)) => {
                let section =
                    current.unwrap_or_else(|| panic!("a store line precedes every section"));
                let shape = match (words.next(), words.next(), words.next(), words.next()) {
                    (Some("null"), None, None, None) => StoreShape::Null,
                    (Some(count), Some(used), Some(free), None) => StoreShape::Account(
                        count.parse::<i32>().unwrap_or_else(|error| {
                            panic!("a store line's count is malformed: {error}")
                        }),
                        used.parse::<i32>().unwrap_or_else(|error| {
                            panic!("a store line's used figure is malformed: {error}")
                        }),
                        free.parse::<i32>().unwrap_or_else(|error| {
                            panic!("a store line's free figure is malformed: {error}")
                        }),
                    ),
                    _ => panic!("a store line is neither null nor three figures: {line}"),
                };
                section.stores.push(((*role).to_owned(), shape));
            }
            (Some("queue"), Some(role)) => {
                let section =
                    current.unwrap_or_else(|| panic!("a queue line precedes every section"));
                let count = words
                    .next()
                    .unwrap_or_else(|| panic!("a queue line has no count"))
                    .parse::<usize>()
                    .unwrap_or_else(|error| panic!("a queue line's count is malformed: {error}"));
                assert!(words.next().is_none(), "a queue line has extra words");
                section.queues.push(((*role).to_owned(), count));
            }
            (Some(other), _) => panic!("the recording holds an unrecognised line: {other}: {line}"),
            (None, _) => panic!("the recording holds an empty line"),
        }
    }

    assert_eq!(pin_seen, 1, "the recording holds not exactly one pin line");
    assert_eq!(
        sections.len(),
        2,
        "the recording does not hold the row's two sections"
    );

    // The three `script` lines tie the recording to the three sources this
    // file runs: each role's recorded hash is the SHA-256 of the fixture
    // text the section tests feed the frame, so a recording made from other
    // sources cannot pass here.
    assert_script_ties(
        &sections[0],
        "writer",
        include_str!("../../../../../fixtures/script-oracle/linkset-data-writer.lsl"),
    );
    assert_script_ties(
        &sections[0],
        "listener",
        include_str!("../../../../../fixtures/script-oracle/linkset-data-listener.lsl"),
    );
    assert_script_ties(
        &sections[1],
        "quota",
        include_str!("../../../../../fixtures/script-oracle/linkset-data-quota.lsl"),
    );

    // Section one's shape: the two scripts, the two prims at links 1 and 2,
    // six event lines per script, the five detects and five args lines each,
    // the 27 and 6 said lines, the two null stores and the two queue zeros.
    let first = &sections[0];
    assert_eq!(
        first.name, "write-read-reset",
        "the recording's first section is not the row's"
    );
    assert!(first.engine.is_some(), "the first section names no engine");
    assert_eq!(
        first.scripts.len(),
        2,
        "the first section ties not two scripts"
    );
    assert_eq!(
        first.prims.len(),
        2,
        "the first section holds not two prims"
    );
    assert_eq!(
        first.prim("root").1,
        1,
        "the first section's root is not at link 1"
    );
    assert_eq!(
        first.prim("child").1,
        2,
        "the first section's child is not at link 2"
    );
    assert_eq!(
        first.events.len(),
        12,
        "the first section holds not twelve event lines"
    );
    assert_eq!(
        first.events_of("writer").len(),
        6,
        "the writer's trace is not six lines"
    );
    assert_eq!(
        first.events_of("listener").len(),
        6,
        "the listener's trace is not six lines"
    );
    assert_eq!(
        first.detects.len(),
        10,
        "the first section holds not ten detect lines"
    );
    assert_eq!(
        first.args.len(),
        10,
        "the first section holds not ten args lines"
    );
    assert_eq!(
        first.says.len(),
        33,
        "the first section holds not thirty-three said lines"
    );
    assert_eq!(
        first.says_of("writer").len(),
        27,
        "the writer said not twenty-seven lines"
    );
    assert_eq!(
        first.says_of("listener").len(),
        6,
        "the listener said not six lines"
    );
    assert_eq!(
        first.stores.len(),
        2,
        "the first section holds not two store lines"
    );
    assert_eq!(
        first.queues.len(),
        2,
        "the first section holds not two queue lines"
    );

    // Section two's shape: the one script, the one prim at the solo link 0,
    // ten event lines, nine detect lines, no args lines (its values are the
    // same 16384 characters eight times over), the 32 said lines, the one
    // store line and the one queue zero.
    let second = &sections[1];
    assert_eq!(
        second.name, "quota",
        "the recording's second section is not the row's"
    );
    assert!(
        second.engine.is_some(),
        "the second section names no engine"
    );
    assert_eq!(
        second.scripts.len(),
        1,
        "the second section ties not one script"
    );
    assert_eq!(
        second.prims.len(),
        1,
        "the second section holds not one prim"
    );
    // The solo prim was never linked: the recording carries the pin's own
    // reading of its LinkNum, 0 — the number a part holds until a link gives
    // it one (section one's root carries 1 only because LinkToGroup ran).
    assert_eq!(
        second.prim("root").1,
        0,
        "the second section's root is not at the solo prim's link 0"
    );
    assert_eq!(
        second.events.len(),
        10,
        "the second section holds not ten event lines"
    );
    assert_eq!(
        second.detects.len(),
        9,
        "the second section holds not nine detect lines"
    );
    assert!(
        second.args.is_empty(),
        "the second section carries args lines"
    );
    assert_eq!(
        second.says.len(),
        32,
        "the second section holds not thirty-two said lines"
    );
    assert_eq!(
        second.stores.len(),
        1,
        "the second section holds not one store line"
    );
    assert_eq!(
        second.queues.len(),
        1,
        "the second section holds not one queue line"
    );

    (sections.remove(0), sections.remove(0))
}

/// One stored part of a replay section: a blank part at the recording's uuid
/// and link number, holding the given running LSL items in the given order —
/// the shape `link_replay`'s parts carry, both type columns at the script's.
fn linkset_part(uuid: Uuid, link_num: i32, items: &[u128]) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.link_num = link_num;
    for item in items {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(*item);
        row.inv_type = INV_TYPE_LSL;
        row.asset_type = ASSET_TYPE_LSL_TEXT;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// The event name the recording's `event` lines carry for one ran event.
fn ran_event_name(event: &RanEvent) -> &'static str {
    match event {
        RanEvent::StateEntry => "STATE_ENTRY",
        RanEvent::LinksetData => "LINKSET_DATA",
        other => panic!("the trace carries {other:?}, which the recording has no line for"),
    }
}

/// One script's run: every channel-0 line it said, every event a drive
/// reported as run, and every fault.
#[derive(Default)]
struct LinksetScriptRun {
    says: Vec<Vec<u8>>,
    ran: Vec<RanEvent>,
    faults: Vec<String>,
}

impl LinksetScriptRun {
    fn from_notes(notes: &[RegionNote]) -> Self {
        let mut run = Self::default();
        for note in notes {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        assert_eq!(say.channel, 0, "the script said on a channel other than 0");
                        run.says.push(say.message.clone());
                    }
                }
                // A dropped completion is not a line this script ran, as the
                // link replay's collector reads it: the recording's trace
                // carries the drop as its own outcome word.
                RegionNote::Ran(events) => run.ran.extend(
                    events
                        .iter()
                        .filter(|(_, ran_ok)| *ran_ok)
                        .map(|(event, _)| *event),
                ),
                RegionNote::Fault(text) => run.faults.push(text.clone()),
                RegionNote::Killed { message } => run.faults.push(message.clone()),
            }
        }
        run
    }

    /// The ran trace in the recording's own words: each event's name with
    /// its outcome, every line `ran` — a drop here is a fan-out the
    /// recording does not hold.
    fn trace(&self) -> Vec<String> {
        self.ran
            .iter()
            .map(|event| format!("{} ran", ran_event_name(event)))
            .collect()
    }
}

/// Every note a sink has, up to the quiet window that proves none more comes.
fn drain_notes(rx: &mpsc::Receiver<RegionNote>) -> Vec<RegionNote> {
    let mut notes = Vec::new();
    loop {
        match rx.recv_timeout(LINKSET_QUIET) {
            Ok(note) => notes.push(note),
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => return notes,
        }
    }
}

/// The region start of one stored item through the frame, the production
/// path's, with the item's own sink. Returns the start's answer and the
/// receiver of every note the drives hand the sink.
///
/// The start's own readout is not the run's verdict: the first drive's work
/// bound (Q630a's slices) can leave a heavy entry unfinished — the changed
/// replay's accommodation — so both sections judge the run on the whole note
/// stream below, which every drive hands the sink.
fn start_linkset_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
) -> (RegionScriptOutcome, mpsc::Receiver<RegionNote>) {
    let record = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(record, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    (outcome, rx)
}

/// The script thread's handle, as the replays drive it: the drain and the
/// queue read-backs run on the thread.
fn linkset_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// The drain, as the changed replay runs it: the thread's own reading, until
/// nothing is runnable or a cap stops it — and the cap is the failure.
fn drain_thread(thread: &ScriptThread) {
    let report = thread.set_region_clock(None).unwrap();
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
}

/// The store read the replay answers for one part: the frame's overlay, read
/// through the part's local id, against the shape the recording's `store`
/// line holds.
fn assert_store_matches(frame: &TerrainFrame, part: Uuid, recorded: StoreShape, what: &str) {
    let local = frame
        .local_id_of_uuid(part)
        .unwrap_or_else(|| panic!("the frame does not hold the {what} part"));
    let account = frame.objects.linkset_account_for_test(local);
    match recorded {
        StoreShape::Null => assert_eq!(
            account, None,
            "the {what} part's store is not the recording's null"
        ),
        StoreShape::Account(count, used, free) => assert_eq!(
            account,
            Some((count, used, free)),
            "the {what} part's store is not the recording's account"
        ),
    }
}

/// The queue read-backs: every session held with its queue empty, against the
/// recording's `queue` lines.
fn assert_queues_drained(thread: &ScriptThread, roles: &[(&str, u128)], section: &LinksetSection) {
    for (role, item) in roles {
        let held = Uuid::from_u128(*item);
        let state = thread
            .session_state(held)
            .unwrap()
            .unwrap_or_else(|| panic!("the {role} session is gone after the drain"));
        assert!(
            state.queue.is_empty(),
            "the {role} script still holds {:?} after the drain",
            state.queue
        );
        assert_eq!(
            section.queue_of(role),
            0,
            "the recording's {role} queue is not empty"
        );
    }
}

/// Section one of P4.G4.1 against the row: the writer's sequence answered
/// every figure the pin recorded, the five events reached both scripts in
/// the recording's order with the recording's own parameters, the queues and
/// the stores ended where the recording ends them, and nothing more arrived
/// inside the window.
#[test]
fn the_write_read_reset_section_matches_the_p4_g4_1_recording() {
    let (section, _quota) = linkset_recording();

    // The recording's said lines are the row's named answers, decoded: the
    // literal compare first, so a recording that drifted from the row's
    // sequence fails here and not only in the replay compare below.
    assert_eq!(
        section.says_of("writer"),
        WRITER_SAYS
            .iter()
            .map(|line| line.to_vec())
            .collect::<Vec<Vec<u8>>>(),
        "the recording's writer lines are not the row's named answers"
    );
    assert_eq!(
        section.says_of("listener"),
        LISTENER_SAYS
            .iter()
            .map(|line| line.to_vec())
            .collect::<Vec<Vec<u8>>>(),
        "the recording's listener lines are not the row's named answers"
    );
    // The recording's args lines are the row's five events, per script, in
    // arrival order: the write, the overwrite, the empty value's delete and
    // the reset.
    for role in ["writer", "listener"] {
        let recorded = section.args_of(role);
        let want: Vec<(i32, Vec<u8>, Vec<u8>)> = SECTION1_ARGS
            .iter()
            .map(|(action, name, value)| (*action, name.to_vec(), value.to_vec()))
            .collect();
        assert_eq!(
            recorded, want,
            "the recording's {role} args lines are not the row's five events"
        );
    }
    // Every detect line is the empty array the engine builds from the null
    // `DetectParams` (`PhloxEngine.cs` 2073-2074), told from none: the
    // count, never `null`.
    for (role, count) in &section.detects {
        assert_eq!(
            count, "0",
            "the recording's {role} detect is not the empty array"
        );
    }

    let (root, _) = section.prim("root");
    let (child, _) = section.prim("child");
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![
                linkset_part(root, 1, &[LINKSET_ITEM_WRITER]),
                linkset_part(child, 2, &[LINKSET_ITEM_LISTENER]),
            ],
        }]),
        None,
    )
    .unwrap();

    // The listener first, as the oracle rezzes it: the writer's entry posts
    // every event of the run, and the run posts only once every receiver is
    // loaded — the rule `link.txt`'s rezzes follow before its touch.
    let listener_source =
        include_str!("../../../../../fixtures/script-oracle/linkset-data-listener.lsl");
    let (listener_start, listener_rx) =
        start_linkset_script(&frame, child, LINKSET_ITEM_LISTENER, listener_source);
    assert!(
        matches!(listener_start, RegionScriptOutcome::Started { .. }),
        "the listener did not start: {listener_start:?}"
    );
    let writer_source =
        include_str!("../../../../../fixtures/script-oracle/linkset-data-writer.lsl");
    let (writer_start, writer_rx) =
        start_linkset_script(&frame, root, LINKSET_ITEM_WRITER, writer_source);
    assert!(
        matches!(writer_start, RegionScriptOutcome::Started { .. }),
        "the writer did not start: {writer_start:?}"
    );

    let thread = linkset_thread(&frame);
    drain_thread(&thread);

    let writer_run = LinksetScriptRun::from_notes(&drain_notes(&writer_rx));
    let listener_run = LinksetScriptRun::from_notes(&drain_notes(&listener_rx));
    assert!(
        writer_run.faults.is_empty() && listener_run.faults.is_empty(),
        "a script faulted: {:?} {:?}",
        writer_run.faults,
        listener_run.faults
    );

    // The whole trace, per role, in the recording's own order: the writer's
    // twenty-seven lines and the listener's six, byte for byte.
    assert_eq!(
        writer_run.says,
        section.says_of("writer"),
        "the writer's said lines are not the recording's"
    );
    assert_eq!(
        listener_run.says,
        section.says_of("listener"),
        "the listener's said lines are not the recording's"
    );

    // The ran traces: each script's state entry and the five events, in the
    // recording's completion order. A fan-out that dropped an event, skipped
    // the writing prim or reordered them fails here.
    assert_eq!(
        writer_run.trace(),
        section.events_of("writer"),
        "the writer's ran trace is not the recording's"
    );
    assert_eq!(
        listener_run.trace(),
        section.events_of("listener"),
        "the listener's ran trace is not the recording's"
    );

    assert_queues_drained(
        &thread,
        &[
            ("writer", LINKSET_ITEM_WRITER),
            ("listener", LINKSET_ITEM_LISTENER),
        ],
        &section,
    );

    // The stores: the recording's two nulls — the reset nulled the root's
    // store and the child never held one. The overlay is root-keyed and the
    // child's read resolves through it; on this fixture both prims answer
    // the pin's null reference alike.
    assert_eq!(section.store_of("root"), StoreShape::Null);
    assert_eq!(section.store_of("child"), StoreShape::Null);
    assert_store_matches(&frame, root, StoreShape::Null, "root");
    assert_store_matches(&frame, child, StoreShape::Null, "child");

    // The quiet window: nothing more arrives from either script.
    assert!(
        drain_notes(&writer_rx).is_empty() && drain_notes(&listener_rx).is_empty(),
        "a script said or ran more after the window"
    );
}

/// Section two of P4.G4.1 against the row: the quota prim's eight writes
/// carried the account past its cap and still answered 0, the ninth and the
/// shrinking write were refused, the delete gave one cost back, and the
/// store the replay reads back is the account the recording's own `store`
/// line holds — the count 7, the used 114702 and the free 16370.
#[test]
fn the_quota_section_matches_the_p4_g4_1_recording() {
    let (_section, quota) = linkset_recording();

    // The recording's thirty-two lines are the row's quota arithmetic,
    // decoded; the literal compare first, as section one's.
    assert_eq!(
        quota.says_of("quota"),
        QUOTA_SAYS
            .iter()
            .map(|line| line.to_vec())
            .collect::<Vec<Vec<u8>>>(),
        "the recording's quota lines are not the row's named arithmetic"
    );
    for (role, count) in &quota.detects {
        assert_eq!(
            count, "0",
            "the recording's {role} detect is not the empty array"
        );
    }
    // The store line the recording holds is the account the row's arithmetic
    // lands on: 7 entries, 8 × 16386 = 131088 used carried past the cap, one
    // 16386 cost given back by the delete, 16370 free.
    assert_eq!(
        quota.store_of("root"),
        StoreShape::Account(7, 114702, 16370),
        "the recording's store line is not the row's quota arithmetic"
    );

    let (root, link) = quota.prim("root");
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![linkset_part(root, link, &[LINKSET_ITEM_QUOTA])],
        }]),
        None,
    )
    .unwrap();

    let quota_source = include_str!("../../../../../fixtures/script-oracle/linkset-data-quota.lsl");
    let (start, rx) = start_linkset_script(&frame, root, LINKSET_ITEM_QUOTA, quota_source);
    assert!(
        matches!(start, RegionScriptOutcome::Started { .. }),
        "the quota script did not start: {start:?}"
    );

    let thread = linkset_thread(&frame);
    drain_thread(&thread);

    let run = LinksetScriptRun::from_notes(&drain_notes(&rx));
    assert!(
        run.faults.is_empty(),
        "the quota script faulted: {:?}",
        run.faults
    );

    // The whole trace: the thirty-two lines, the state entry and the nine
    // events — the eight writes and the delete — in the recording's order.
    assert_eq!(
        run.says,
        quota.says_of("quota"),
        "the quota script's said lines are not the recording's"
    );
    assert_eq!(
        run.trace(),
        quota.events_of("quota"),
        "the quota script's ran trace is not the recording's"
    );

    assert_queues_drained(&thread, &[("quota", LINKSET_ITEM_QUOTA)], &quota);

    // The store: the recording's account, read back through the frame's own.
    let recorded = quota.store_of("root");
    assert_store_matches(&frame, root, recorded, "root");

    // The quiet window: nothing more arrives.
    assert!(
        drain_notes(&rx).is_empty(),
        "the quota script said or ran more after the window"
    );
}

// ── The fan-out's own count bound ───────────────────────────────────────────

/// The bound's figure as the record carries it: 4,096 items per event, the
/// number [`script.linkset-data-fanout`](../../../docs/limits/script.linkset-data-fanout.md)
/// and both entries hold, and `64 × 64` — `script.region-held`'s held scripts
/// times `script.event-queue`'s queued events.
///
/// The witnesses build their groups from this literal and not from the
/// production constant, so a retune of the bound reddens them here instead of
/// moving with it: the pair is the boundary's record as much as its behaviour,
/// and a bound whose figure changes is a decision the record has to carry.
const FANOUT_BOUND: usize = 4_096;

/// The bound witness's ids: the root prim, the listener and the writer, and
/// the filler items. They sit in Q440's neighbourhood and clear of the
/// recording's three script ids above, which the replay's hash lines tie to
/// the pin's sources; these two scripts are Ferroan's own witnesses and have
/// no recording.
const LINKSET_FANOUT_ROOT: u128 = 0x4400_0030;
const LINKSET_FANOUT_LISTENER: u128 = 0x4400_0021;
const LINKSET_FANOUT_WRITER: u128 = 0x4400_0022;
const LINKSET_FANOUT_FILLER: u128 = 0x4400_1000;

/// The witness's writer: one write inside `state_entry` and the store's answer
/// said, with no `linkset_data` handler of its own, so every event the fan-out
/// offers is the listener's to hear. The entry says a line because the rez
/// path's default-script runner refuses a run whose `state_entry` says nothing
/// (`state_entry did not say`, `run_compiled` in `executor.cpp` 10517).
const FANOUT_WRITER_SOURCE: &str = r#"// Q440's fan-out bound witness: the writer.
default
{
    state_entry()
    {
        integer r;
        llSay(0, "writer entry");
        r = llLinksetDataWrite("alpha", "one");
        llSay(0, "writer w " + (string)r);
    }
}
"#;

/// The witness's listener, first in the group's inventory order so the walk
/// offers it the event before any filler item.
const FANOUT_LISTENER_SOURCE: &str = r#"// Q440's fan-out bound witness: the listener.
default
{
    state_entry()
    {
        llSay(0, "listener entry");
    }
    linkset_data(integer action, string name, string value)
    {
        llSay(0, "listener got " + (string)action + " " + name + " " + value);
    }
}
"#;

/// The bound witness's items: the listener first, the writer after it, and
/// then fillers up to `total`, each an `AssetType.LSLText` item the thread
/// holds nothing for. The fillers are what widens the group past the bound
/// without starting thousands of scripts — the region holds 64
/// (`script.region-held`) — and the walk counts and offers every one of them,
/// held or not, as the pin's `DrainPrimLane` does.
fn fanout_items(total: usize) -> Vec<u128> {
    let mut items = vec![LINKSET_FANOUT_LISTENER, LINKSET_FANOUT_WRITER];
    let mut filler = LINKSET_FANOUT_FILLER;
    while items.len() < total {
        items.push(filler);
        filler += 1;
    }
    items.truncate(total);
    items
}

/// The bound witness's frame: one prim holding the whole witness group.
fn fanout_frame(items: &[u128]) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![linkset_part(Uuid::from_u128(LINKSET_FANOUT_ROOT), 1, items)],
        }]),
        None,
    )
    .unwrap()
}

/// Both witness runs of one frame: the two scripts started through the
/// production region-start path, the listener first as the oracle rezzes it so
/// every receiver is loaded before the writer's entry posts, the thread
/// drained, and both note channels left for the quiet window.
struct FanoutWitness {
    thread: Arc<ScriptThread>,
    writer: LinksetScriptRun,
    listener: LinksetScriptRun,
    writer_rx: mpsc::Receiver<RegionNote>,
    listener_rx: mpsc::Receiver<RegionNote>,
}

fn run_fanout_witness(frame: &TerrainFrame) -> FanoutWitness {
    let root = Uuid::from_u128(LINKSET_FANOUT_ROOT);
    let (listener_start, listener_rx) =
        start_linkset_script(frame, root, LINKSET_FANOUT_LISTENER, FANOUT_LISTENER_SOURCE);
    assert!(
        matches!(listener_start, RegionScriptOutcome::Started { .. }),
        "the listener did not start: {listener_start:?}"
    );
    let (writer_start, writer_rx) =
        start_linkset_script(frame, root, LINKSET_FANOUT_WRITER, FANOUT_WRITER_SOURCE);
    assert!(
        matches!(writer_start, RegionScriptOutcome::Started { .. }),
        "the writer did not start: {writer_start:?}"
    );
    let thread = linkset_thread(frame);
    drain_thread(&thread);
    FanoutWitness {
        thread,
        writer: LinksetScriptRun::from_notes(&drain_notes(&writer_rx)),
        listener: LinksetScriptRun::from_notes(&drain_notes(&listener_rx)),
        writer_rx,
        listener_rx,
    }
}

/// The witness's two sessions hold nothing after the drain, and neither said
/// or ran more inside the quiet window.
fn assert_witness_quiet(witness: &FanoutWitness) {
    for (role, item) in [
        ("writer", LINKSET_FANOUT_WRITER),
        ("listener", LINKSET_FANOUT_LISTENER),
    ] {
        let state = witness
            .thread
            .session_state(Uuid::from_u128(item))
            .unwrap()
            .unwrap_or_else(|| panic!("the {role} session is gone after the drain"));
        assert!(
            state.queue.is_empty(),
            "the {role} script still holds {:?} after the drain",
            state.queue
        );
    }
    assert!(
        drain_notes(&witness.writer_rx).is_empty() && drain_notes(&witness.listener_rx).is_empty(),
        "a script said or ran more after the window"
    );
}

/// A linkset one item wider than the fan-out's bound is refused before the
/// first post: one readout on `script.linkset-data-fanout`, no script of the
/// linkset hearing the event, and the write's own answer unchanged.
///
/// The bound is the fan-out's own count bound beside the two text bounds. The
/// pin walks `group.Parts` and posts to every LSL item of each, capping no
/// count (`PhloxEngine.cs` 2070-2088 at Pin10), and Ferroan's own caps bound
/// the walk's two factors separately — `region.linkset-prims` 10,000 prims and
/// `object.task-items` 10,000 items — with no cap on their product, so one
/// write could offer the event to as many items as the store admits.
///
/// The group holds the listener first, in the position the walk offers first,
/// then the writer, then fillers past the bound, so a fan-out that reached the
/// walk would offer the event to the listener before any filler and the
/// listener would say what it heard. The test asserts the counter moved by
/// exactly one — a bound checked inside the item loop would read as one per
/// item past the bound — that the listener ran no handler and holds nothing,
/// and that the writer still answered the store's 0: the refusal is the
/// fan-out's and not the write's, and the event is dropped rather than cut.
#[test]
fn a_linkset_wider_than_the_fanout_bound_is_refused_before_the_first_post() {
    let _limits = crate::parcels::limits_lock();
    let before = crate::parcels::limit_hits(ferroan_diag::SCRIPT_LINKSET_DATA_FANOUT, "refuse");

    let items = fanout_items(FANOUT_BOUND + 1);
    assert_eq!(
        items.len(),
        FANOUT_BOUND + 1,
        "the witness group is not one item wider than the bound"
    );
    let frame = fanout_frame(&items);
    let witness = run_fanout_witness(&frame);

    assert!(
        witness.writer.faults.is_empty() && witness.listener.faults.is_empty(),
        "a script faulted: {:?} {:?}",
        witness.writer.faults,
        witness.listener.faults
    );
    assert_eq!(
        witness.writer.says,
        vec![b"writer entry".to_vec(), b"writer w 0".to_vec()],
        "the writer's lines are not its entry and the store's answer to its write"
    );
    assert_eq!(
        witness.writer.trace(),
        vec!["STATE_ENTRY ran".to_owned()],
        "the writer ran more than its state entry"
    );
    assert_eq!(
        witness.listener.says,
        vec![b"listener entry".to_vec()],
        "the listener heard the event the bound refuses"
    );
    assert_eq!(
        witness.listener.trace(),
        vec!["STATE_ENTRY ran".to_owned()],
        "the listener ran a linkset_data the bound refuses"
    );

    let after = crate::parcels::limit_hits(ferroan_diag::SCRIPT_LINKSET_DATA_FANOUT, "refuse");
    assert_eq!(
        after,
        before + 1,
        "a linkset one item past the bound must read as exactly one refusal, where a bound \
         checked per item would read as one per item past it"
    );

    assert_witness_quiet(&witness);
}

/// A linkset exactly as wide as the fan-out's bound is not refused: the bound
/// stops a walk that would offer the event to more items than the region can
/// hold, and a group at the bound is posted to in full.
///
/// This is the other half of the pair above. The listener is offered first and
/// runs the event with the store's action and the write's own texts, so a bound
/// one item tighter, or one that refused the event before the walk rather than
/// at its end, reddens here while the test above stays green. The command
/// channel's own 64 (`script.command-queue`) refuse the posts past it however
/// wide the group is — that bound is the channel's, not this one, and the
/// `link_message` fan-out posts the same way — so what this proves is the
/// walk's reach and the listener's delivery, not that every post was taken.
#[test]
fn a_linkset_exactly_as_wide_as_the_fanout_bound_is_posted_to_in_full() {
    let _limits = crate::parcels::limits_lock();
    let before = crate::parcels::limit_hits(ferroan_diag::SCRIPT_LINKSET_DATA_FANOUT, "refuse");

    let items = fanout_items(FANOUT_BOUND);
    assert_eq!(
        items.len(),
        FANOUT_BOUND,
        "the witness group is not exactly as wide as the bound"
    );
    let frame = fanout_frame(&items);
    let witness = run_fanout_witness(&frame);

    assert!(
        witness.writer.faults.is_empty() && witness.listener.faults.is_empty(),
        "a script faulted: {:?} {:?}",
        witness.writer.faults,
        witness.listener.faults
    );
    assert_eq!(
        witness.listener.says,
        vec![
            b"listener entry".to_vec(),
            b"listener got 1 alpha one".to_vec(),
        ],
        "the listener's lines are not its entry and the write's event"
    );
    assert_eq!(
        witness.listener.trace(),
        vec!["STATE_ENTRY ran".to_owned(), "LINKSET_DATA ran".to_owned()],
        "the listener's trace is not its state entry and the refused-width event"
    );
    assert_eq!(
        witness.writer.says,
        vec![b"writer entry".to_vec(), b"writer w 0".to_vec()],
        "the writer's lines are not its entry and the store's answer to its write"
    );

    let after = crate::parcels::limit_hits(ferroan_diag::SCRIPT_LINKSET_DATA_FANOUT, "refuse");
    assert_eq!(
        after, before,
        "a linkset exactly as wide as the bound is not a refusal"
    );

    assert_witness_quiet(&witness);
}

/// The wide-group witness's shape: the prims' count, the filler rows each
/// filler prim holds and the filler items' id base. The count is a stand-in
/// for the review's figure — the group the walk may reach is
/// `region.linkset-prims`'s 10,000 — wide enough that a walk which stopped
/// at the first script-less prim, or skipped a prim whose rows were none of
/// them scripts, would never reach the listener and redden here.
const WIDE_FANOUT_PARTS: usize = 64;
const WIDE_FANOUT_FILLER_ROWS: usize = 2;
const WIDE_FANOUT_FILLER_ITEM: u128 = 0x4400_1200;

/// The review's shape end to end: a wide group whose prims mostly hold no
/// script — the root's writer, `WIDE_FANOUT_PARTS - 2` filler-only prims and
/// the listener's prim last — posts in full. The walk visits every part,
/// offers nothing from the filler prims and reaches the listener in the last
/// one, the 4,096 cap never in reach and no part cloned along the way: the
/// fan-out reads each part's script-item ids through `StoredScene::script_item_ids`,
/// the read the first pass's fix replaced the per-part clone with, so the
/// per-event work stays inside the group's stored inventory the two factor
/// bounds name. The listener is offered the event with the store's action and
/// the write's own texts, as the exactly-as-wide witness holds, and no
/// readout on the fan-out's id lands: a wide group of few scripts is not a
/// refusal.
#[test]
fn a_wide_group_with_few_scripts_posts_to_its_last_part() {
    let _limits = crate::parcels::limits_lock();
    let before = crate::parcels::limit_hits(ferroan_diag::SCRIPT_LINKSET_DATA_FANOUT, "refuse");

    let root = Uuid::from_u128(LINKSET_FANOUT_ROOT);
    let child = Uuid::from_u128(LINKSET_FANOUT_ROOT + 1);
    let mut parts = vec![linkset_part(root, 1, &[LINKSET_FANOUT_WRITER])];
    let mut filler_item = WIDE_FANOUT_FILLER_ITEM;
    for i in 1..WIDE_FANOUT_PARTS - 1 {
        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(LINKSET_FANOUT_ROOT + 0x10 + i as u128);
        part.link_num = i as i32 + 1;
        for _ in 0..WIDE_FANOUT_FILLER_ROWS {
            let mut row = crate::xml::blank_item(1);
            row.item_id = Uuid::from_u128(filler_item);
            filler_item += 1;
            // The blank row's asset type stays 0: not a script row.
            part.items.push(row);
        }
        parts.push(part);
    }
    parts.push(linkset_part(
        child,
        WIDE_FANOUT_PARTS as i32,
        &[LINKSET_FANOUT_LISTENER],
    ));
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
    )
    .unwrap();

    // The listener first, as the oracle rezzes it: every receiver is loaded
    // before the writer's entry posts, the rule the bound witnesses follow.
    let (listener_start, listener_rx) = start_linkset_script(
        &frame,
        child,
        LINKSET_FANOUT_LISTENER,
        FANOUT_LISTENER_SOURCE,
    );
    assert!(
        matches!(listener_start, RegionScriptOutcome::Started { .. }),
        "the listener did not start: {listener_start:?}"
    );
    let (writer_start, writer_rx) =
        start_linkset_script(&frame, root, LINKSET_FANOUT_WRITER, FANOUT_WRITER_SOURCE);
    assert!(
        matches!(writer_start, RegionScriptOutcome::Started { .. }),
        "the writer did not start: {writer_start:?}"
    );

    let thread = linkset_thread(&frame);
    drain_thread(&thread);
    let writer_run = LinksetScriptRun::from_notes(&drain_notes(&writer_rx));
    let listener_run = LinksetScriptRun::from_notes(&drain_notes(&listener_rx));
    assert!(
        writer_run.faults.is_empty() && listener_run.faults.is_empty(),
        "a script faulted: {:?} {:?}",
        writer_run.faults,
        listener_run.faults
    );
    assert_eq!(
        writer_run.says,
        vec![b"writer entry".to_vec(), b"writer w 0".to_vec()],
        "the writer's lines are not its entry and the store's answer to its write"
    );
    assert_eq!(
        writer_run.trace(),
        vec!["STATE_ENTRY ran".to_owned()],
        "the writer ran more than its state entry"
    );
    assert_eq!(
        listener_run.says,
        vec![
            b"listener entry".to_vec(),
            b"listener got 1 alpha one".to_vec(),
        ],
        "the listener's lines are not its entry and the write's event"
    );
    assert_eq!(
        listener_run.trace(),
        vec!["STATE_ENTRY ran".to_owned(), "LINKSET_DATA ran".to_owned()],
        "the listener's trace is not its state entry and the wide group's event"
    );

    let after = crate::parcels::limit_hits(ferroan_diag::SCRIPT_LINKSET_DATA_FANOUT, "refuse");
    assert_eq!(
        after, before,
        "a wide group of few scripts is not a refusal"
    );

    assert_witness_quiet(&FanoutWitness {
        thread,
        writer: writer_run,
        listener: listener_run,
        writer_rx,
        listener_rx,
    });
}
