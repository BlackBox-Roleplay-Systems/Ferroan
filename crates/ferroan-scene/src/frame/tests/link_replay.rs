// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q243's link-message delivery against the pin: `fixtures/script-oracle/
//! link.txt`, the P4.19e recording `tools/script-oracle` wrote from a real
//! Phlox engine at the pin, replayed here on the Ferroan frame — the same
//! two-prim linkset, the recording's own three scripts by their own hashes,
//! and the message the recording's own `args` line carries — through the
//! region's half of the pin's post.
//!
//! What the replay runs is the delivery, which is what P4.9 owns: the message
//! reaches every script of the targeted prim, the one with a `link_message`
//! handler runs it on the four parameters and the empty detect array, the one
//! without has its post dropped, and a prim that was not targeted hears
//! nothing. The pin's chain is `llMessageLinked` → `PostObjectEvent` per
//! targeted prim → `DrainPrimLane` walking the prim's task inventory →
//! `PostScriptEvent` per LSL item → the scheduler's `FindEventHandler`, which
//! drops a post the state has no handler for (`LSLSystemAPI.cs` 3076-3089 and
//! `PhloxEngine.cs` 1968-2059, `PhloxExecutionScheduler.cs` 1811 at Pin10).
//! `TerrainFrame::post_link_message` is that walk and that post; the script
//! thread's posted queue and the engine's delivery point are the rest.
//!
//! Two of the recording's lines are the pin's own call side and have no
//! Ferroan counterpart yet, and the replay says so rather than faking them:
//! `event sender TOUCH_START ran` and the `said` line it raises
//! (`"sender sent"`) need a touch the scene raises — Q272 (P4.20) has landed
//! the posts and their delivery on the script thread, and the wiring that
//! would raise one from the scene is a later row — and the call
//! that raised the message is `llMessageLinked`, which is P4.F3.7 (Q371) and
//! depends on this row. The compare runs the recording's said lines less
//! exactly that one line, in the recording's own order, and asserts the
//! subtraction holds — a third line the replay cannot run, or one it runs that
//! the pin did not, fails it.
//!
//! The rules the recording cannot carry are tested beside it: the second test
//! posts the same message to the *root* prim, whose sender carries a handler
//! of its own, and requires it to run there. The recording's silence from the
//! sender is then a fact about targeting and not about handlers, and a
//! delivery that posted to every prim, or to none, or to the wrong one, would
//! match neither test.
//!
//! Another such rule is the walk's type filter: the pin posts only to a row
//! whose type is `AssetType.LSLText` or `10` (`PhloxEngine.cs` 2042), and the
//! recording's prims hold scripts only, so a test holds one script beside one
//! captured notecard row — `InvType` 7, the type the captured C# inventory
//! names "note" (`fixtures/take/cases.json`) — and requires the reply to
//! count the script alone. The check reads the **asset**-type column
//! (`TaskInventoryItem.Type`, filled from the `assetType` column), not the
//! inventory-type column beside it, and the two are independent in a stored
//! row, so a further test holds one row of each mismatched shape and requires
//! the walk to answer 0 and 1 where a filter on the other column answers the
//! reverse.

use super::*;
use ferroan_scripting::{LinkMessagePost, POST_LINK_TEXT_BYTES, RanEvent, RegionNote};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const LINK_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The window that proves nothing more arrives: a fixed window after the run
/// settled, the shape the scale and remote-data replays' settle check uses.
const LINK_QUIET: Duration = Duration::from_millis(1500);

/// The item ids of the replay's three scripts. The recording names its
/// scripts by the hash of their source and not by an item id, so these are the
/// replay's own; the three hash lines tie the sources to the recording.
const LINK_ITEM_SENDER: u128 = 0x2430_0011;
const LINK_ITEM_TARGET: u128 = 0x2430_0012;
const LINK_ITEM_PLAIN: u128 = 0x2430_0013;

/// The message's four parameters, as the recording's `args` line carries them.
struct LinkArgs {
    sender_link: i32,
    num: i32,
    text: Vec<u8>,
    key: String,
}

impl LinkArgs {
    /// The post the pin's call builds from these four: `m_host.LinkNum`,
    /// `num`, `str`, `id` (`LSLSystemAPI.cs` 3081-3082). The key crosses as
    /// its text — the recording's own id text, the form the pin's body
    /// receives and the delivery's engine cast compresses (Q371's fix).
    fn post(&self) -> LinkMessagePost {
        LinkMessagePost {
            sender_link: self.sender_link,
            num: self.num,
            text: self.text.clone().into(),
            key: Arc::from(self.key.clone().into_bytes()),
        }
    }

    /// The line the recording's own handler says with them, in the script's
    /// text: `"<tag> got <sender> <num> <str> <id>"`.
    fn said_line(&self, tag: &str) -> Vec<u8> {
        format!(
            "{tag} got {} {} {} {}",
            self.sender_link,
            self.num,
            String::from_utf8_lossy(&self.text),
            self.key
        )
        .into_bytes()
    }
}

fn link_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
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
            (digit(pair[0]) << 4) | digit(pair[1])
        })
        .collect()
}

/// The whole recording and the ties the replay checks before it runs anything.
struct LinkRecording {
    /// The two prims, by the name the recording gives them: their UUID and the
    /// link number the harness's link gave them.
    root: (Uuid, i32),
    child: (Uuid, i32),
    /// Each script's event line, in the recording's order.
    events: Vec<(String, String)>,
    /// Each `detect` line's count, by tag.
    detects: Vec<(String, usize)>,
    /// Each `args` line's four parameters, by tag.
    args: Vec<(String, LinkArgs)>,
    /// Every `said` line's message bytes, in the recording's order.
    says: Vec<Vec<u8>>,
    /// Each `queue` line's count, by tag.
    queues: Vec<(String, usize)>,
}

/// The recording, every tie checked: the digest over the file, the pin, the
/// engine, the three script hashes against the three `link-*.lsl` sources the
/// replay runs, and the shape — two prims at the two link numbers, six event
/// lines, two detect counts, two args lines, five said lines and three queue
/// counts.
fn link_recording() -> LinkRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/link.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/link.sha256");
    assert_eq!(
        link_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    // The three sources, each tied to the hash line the recording carries for
    // it: the replay runs these bytes and the pin ran the ones they hash to.
    let sources = [
        (
            "sender",
            include_str!("../../../../../fixtures/script-oracle/link-sender.lsl"),
        ),
        (
            "target",
            include_str!("../../../../../fixtures/script-oracle/link-target.lsl"),
        ),
        (
            "plain",
            include_str!("../../../../../fixtures/script-oracle/link-plain.lsl"),
        ),
    ];

    let mut engine_seen = false;
    let mut prims: Vec<(String, Uuid, i32)> = Vec::new();
    let mut script_count = 0;
    let mut events: Vec<(String, String)> = Vec::new();
    let mut detects: Vec<(String, usize)> = Vec::new();
    let mut args: Vec<(String, LinkArgs)> = Vec::new();
    let mut says: Vec<Vec<u8>> = Vec::new();
    let mut queues: Vec<(String, usize)> = Vec::new();

    for line in text.lines() {
        let mut words = line.split(' ');
        match (words.next(), words.next()) {
            (Some("pin"), Some(revision)) => {
                assert_eq!(
                    revision, LINK_PIN,
                    "link.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            (Some("engine"), Some(name)) => {
                assert!(words.next().is_none(), "an engine line has extra words");
                assert_eq!(
                    name, "InWorldz.Phlox",
                    "the recording is not of the pin's Phlox engine"
                );
                engine_seen = true;
            }
            (Some("script"), Some(tag)) => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert!(words.next().is_none(), "a script line has extra words");
                let (_, source) = sources
                    .iter()
                    .find(|(name, _)| *name == tag)
                    .unwrap_or_else(|| panic!("the recording names an unknown script {tag}"));
                assert_eq!(
                    link_sha256(source.as_bytes()),
                    hash,
                    "the recording's {tag} script is not the source the replay runs"
                );
                script_count += 1;
            }
            (Some("prim"), Some(which)) => {
                let id = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no uuid"));
                let uuid = id
                    .parse::<Uuid>()
                    .unwrap_or_else(|error| panic!("a prim line's uuid is malformed: {error}"));
                assert_eq!(words.next(), Some("owner"), "a prim line carries no owner");
                let _owner = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no owner"));
                assert_eq!(words.next(), Some("at"), "a prim line carries no position");
                let _x = words.next();
                let _y = words.next();
                let _z = words.next();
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
                prims.push(((*which).to_owned(), uuid, link));
            }
            (Some("event"), Some(tag)) => {
                let event = words
                    .next()
                    .unwrap_or_else(|| panic!("an event line has no event"));
                let outcome = words
                    .next()
                    .unwrap_or_else(|| panic!("an event line has no outcome"));
                assert!(words.next().is_none(), "an event line has extra words");
                events.push(((*tag).to_owned(), format!("{event} {outcome}")));
            }
            (Some("detect"), Some(tag)) => {
                let event = words
                    .next()
                    .unwrap_or_else(|| panic!("a detect line has no event"));
                assert_eq!(
                    event, "LINK_MESSAGE",
                    "a detect line is not a link message's"
                );
                let count = words
                    .next()
                    .unwrap_or_else(|| panic!("a detect line has no count"))
                    .parse::<usize>()
                    .unwrap_or_else(|error| panic!("a detect line's count is malformed: {error}"));
                assert!(words.next().is_none(), "a detect line has extra words");
                detects.push(((*tag).to_owned(), count));
            }
            (Some("args"), Some(tag)) => {
                let event = words
                    .next()
                    .unwrap_or_else(|| panic!("an args line has no event"));
                assert_eq!(
                    event, "LINK_MESSAGE",
                    "an args line is not a link message's"
                );
                let sender_link = words
                    .next()
                    .unwrap_or_else(|| panic!("an args line has no sender link number"))
                    .parse::<i32>()
                    .unwrap_or_else(|error| {
                        panic!("an args line's sender link is malformed: {error}")
                    });
                let num = words
                    .next()
                    .unwrap_or_else(|| panic!("an args line has no num"))
                    .parse::<i32>()
                    .unwrap_or_else(|error| panic!("an args line's num is malformed: {error}"));
                let text_hex = words
                    .next()
                    .unwrap_or_else(|| panic!("an args line has no str"));
                let key = words
                    .next()
                    .unwrap_or_else(|| panic!("an args line has no id"));
                assert!(words.next().is_none(), "an args line has extra words");
                args.push((
                    (*tag).to_owned(),
                    LinkArgs {
                        sender_link,
                        num,
                        text: unhex(text_hex),
                        key: key.to_owned(),
                    },
                ));
            }
            (Some("said"), Some(channel)) => {
                let bytes = words
                    .next()
                    .unwrap_or_else(|| panic!("a said line has no message"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, "0", "the recording says on a channel other than 0");
                says.push(unhex(bytes));
            }
            (Some("queue"), Some(tag)) => {
                let count = words
                    .next()
                    .unwrap_or_else(|| panic!("a queue line has no count"))
                    .parse::<usize>()
                    .unwrap_or_else(|error| panic!("a queue line's count is malformed: {error}"));
                assert!(words.next().is_none(), "a queue line has extra words");
                queues.push(((*tag).to_owned(), count));
            }
            (Some(other), _) => panic!("the recording holds an unrecognised line: {other}: {line}"),
            (None, _) => panic!("the recording holds an empty line"),
        }
    }

    assert!(engine_seen, "the recording names no engine");
    assert_eq!(script_count, 3, "the recording ties three scripts");
    assert_eq!(prims.len(), 2, "the recording holds two prims");
    assert_eq!(events.len(), 6, "the recording holds six event lines");
    assert_eq!(detects.len(), 2, "the recording holds two detect lines");
    assert_eq!(args.len(), 2, "the recording holds two args lines");
    assert_eq!(says.len(), 5, "the recording holds five said lines");
    assert_eq!(queues.len(), 3, "the recording holds three queue lines");

    let prim = |name: &str| {
        prims
            .iter()
            .find(|(which, _, _)| which == name)
            .map(|(_, uuid, link)| (*uuid, *link))
            .unwrap_or_else(|| panic!("the recording holds no {name} prim"))
    };
    let root = prim("root");
    let child = prim("child");
    assert_eq!(root.1, 1, "the recording's root is not at link 1");
    assert_eq!(child.1, 2, "the recording's child is not at link 2");

    LinkRecording {
        root,
        child,
        events,
        detects,
        args,
        says,
        queues,
    }
}

impl LinkRecording {
    /// One prim's UUID and link number, by the name the recording gives it.
    fn prim(&self, name: &str) -> (Uuid, i32) {
        match name {
            "root" => self.root,
            "child" => self.child,
            _ => panic!("the recording holds no {name} prim"),
        }
    }

    /// The message's parameters, by the tag the recording gives the post.
    fn args(&self, tag: &str) -> &LinkArgs {
        self.args
            .iter()
            .find(|(name, _)| name == tag)
            .map(|(_, args)| args)
            .unwrap_or_else(|| panic!("the recording holds no {tag} args line"))
    }

    /// The detect count the recording holds for one tag.
    fn detect(&self, tag: &str) -> usize {
        self.detects
            .iter()
            .find(|(name, _)| name == tag)
            .unwrap_or_else(|| panic!("the recording holds no {tag} detect line"))
            .1
    }

    /// The queue count the recording holds for one tag.
    fn queue(&self, tag: &str) -> usize {
        self.queues
            .iter()
            .find(|(name, _)| name == tag)
            .unwrap_or_else(|| panic!("the recording holds no {tag} queue line"))
            .1
    }

    /// The event line the recording holds for one tag and event.
    fn event(&self, tag: &str, event: &str) -> Option<String> {
        self.events
            .iter()
            .find(|(name, line)| name == tag && line.starts_with(event))
            .map(|(_, line)| line.clone())
    }

    /// The recording's said lines less the one the sender's `touch_start`
    /// raised (`"sender sent"`), in the recording's own order. The line is
    /// P4.20's (Q272) and P4.F3.7's (Q371), not this row's; the subtraction is
    /// asserted, so a recording that stopped holding it — or held two — fails
    /// the compare instead of passing beside it.
    fn says_less_the_call_side(&self) -> Vec<Vec<u8>> {
        let sent = "sender sent".as_bytes().to_vec();
        let dropped = self.says.iter().filter(|say| *say == &sent).count();
        assert_eq!(
            dropped, 1,
            "the recording does not hold exactly one \"sender sent\" line"
        );
        self.says
            .iter()
            .filter(|say| *say != &sent)
            .cloned()
            .collect()
    }
}

/// One stored part of the replay's linkset: a blank part at the recording's
/// uuid and link number, holding the given running LSL items in the given
/// order. A stored script row carries both type columns at 10 — the pin's own
/// rigs write `Type = (int)AssetType.LSLText, InvType = (int)InventoryType.LSL`
/// (`JoltTestCommands.cs` 1418 at Pin10) — so the row sets both, and the
/// walk's filter reads the asset-type column the pin's `DrainPrimLane` reads
/// (`PhloxEngine.cs` 2042).
fn link_part(uuid: Uuid, link_num: i32, items: &[u128]) -> ObjectPart {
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

/// A frame holding the recording's linkset: one group, the root first at link
/// 1 and the child at link 2, the child's two scripts in the order the oracle
/// rezzed them.
fn link_frame(recording: &LinkRecording) -> TerrainFrame {
    let (root, root_link) = recording.prim("root");
    let (child, child_link) = recording.prim("child");
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![
                link_part(root, root_link, &[LINK_ITEM_SENDER]),
                link_part(child, child_link, &[LINK_ITEM_TARGET, LINK_ITEM_PLAIN]),
            ],
        }]),
        None,
    )
    .unwrap()
}

/// One script's run: every channel-0 line it said, every event a drive
/// reported as run, and every fault.
#[derive(Default)]
struct ScriptRun {
    says: Vec<Vec<u8>>,
    ran: Vec<RanEvent>,
    faults: Vec<String>,
}

impl ScriptRun {
    fn from_notes(notes: &[RegionNote]) -> ScriptRun {
        let mut run = ScriptRun::default();
        for note in notes {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        assert_eq!(say.channel, 0, "the script said on a channel other than 0");
                        run.says.push(say.message.clone());
                    }
                }
                // Q245 gave the drive's completion list a flag per entry,
                // `false` for one the pin dropped without running it, and a
                // dropped completion is not a line this script ran: the
                // recording's trace carries none for it. `push_trace` in
                // `crates/ferroan-scripting/src/touchcollision.rs` keeps the
                // same entries out for the same reason, so this collector
                // does too rather than counting a drop as a run.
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

    /// Whether this script ran a `link_message` handler.
    fn ran_link_message(&self) -> bool {
        self.ran.contains(&RanEvent::LinkMessage)
    }
}

/// The region start of one stored item through the frame, the production
/// path's: the frame's `StartRegionScript` handler and the script thread's
/// region-start command. Returns the start's answer, the item's UUID and the
/// sink's receiver.
fn start_link_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
) -> (RegionScriptOutcome, Uuid, mpsc::Receiver<RegionNote>) {
    let item_id = Uuid::from_u128(item);
    let record = RegionScriptItem {
        item_id,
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
    (outcome, item_id, rx)
}

/// The one line a start's own answer carries: the script's entry say.
fn start_say(outcome: &RegionScriptOutcome, tag: &str) -> Vec<u8> {
    match outcome {
        RegionScriptOutcome::Started { says, .. } => {
            assert_eq!(
                says.len(),
                1,
                "the {tag} script's entry said {} lines, not one",
                says.len()
            );
            assert_eq!(
                says[0].channel, 0,
                "the {tag} script's entry is not on channel 0"
            );
            says[0].message.clone()
        }
        other => panic!("the {tag} script did not start: {other:?}"),
    }
}

/// The region start of one stored item onto a sink the caller shares with the
/// other items of the same run, so their notes arrive in the order the drives
/// ran them.
fn start_link_script_shared(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &[u8],
    sink_tx: Sender<RegionNote>,
) -> RegionScriptOutcome {
    let record = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
        asset_id: Uuid::nil(),
    };
    let sink: RegionSink = Box::new(move |note| {
        let _ = sink_tx.send(note);
    });
    frame
        .start_region_script(record, source, true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap()
}

/// The two scripts of `every_script_of_the_targeted_prim_takes_the_message`:
/// of the replay's own, not the recording's, each naming itself in both the
/// line its entry says and the line its handler says, so the walk's order is
/// readable off one sink.
const BOTH_FIRST: &[u8] = b"default
{
    state_entry()
    {
        llSay(0, \"first entry\");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(0, \"first got \" + (string)num + \" \" + str);
    }
}
";

const BOTH_SECOND: &[u8] = b"default
{
    state_entry()
    {
        llSay(0, \"second entry\");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(0, \"second got \" + (string)num + \" \" + str);
    }
}
";

const LINK_ITEM_BOTH_FIRST: u128 = 0x2430_0021;
const LINK_ITEM_BOTH_SECOND: u128 = 0x2430_0022;
const LINK_PART_BOTH: u128 = 0x2430_0003;

/// Every note a sink has, up to the quiet window that proves none more comes.
fn drain_notes(rx: &mpsc::Receiver<RegionNote>) -> Vec<RegionNote> {
    let mut notes = Vec::new();
    loop {
        match rx.recv_timeout(LINK_QUIET) {
            Ok(note) => notes.push(note),
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => return notes,
        }
    }
}

/// The script thread's handle, as the replay drives it: the frozen-clock
/// drain and the queue read-backs run on the thread.
fn link_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// The three scripts of the recording's linkset, started in the order the
/// oracle rezzed them: the sender in the root, the target and the plain script
/// in the child. Returns each one's item id, its sink and its entry line.
struct Linkset {
    sender: (Uuid, mpsc::Receiver<RegionNote>, Vec<u8>),
    target: (Uuid, mpsc::Receiver<RegionNote>, Vec<u8>),
    plain: (Uuid, mpsc::Receiver<RegionNote>, Vec<u8>),
}

fn start_linkset(frame: &TerrainFrame, recording: &LinkRecording) -> Linkset {
    let (root, _) = recording.prim("root");
    let (child, _) = recording.prim("child");
    let sender_source = include_str!("../../../../../fixtures/script-oracle/link-sender.lsl");
    let target_source = include_str!("../../../../../fixtures/script-oracle/link-target.lsl");
    let plain_source = include_str!("../../../../../fixtures/script-oracle/link-plain.lsl");
    let (sender_start, sender_item, sender_rx) =
        start_link_script(frame, root, LINK_ITEM_SENDER, sender_source);
    let (target_start, target_item, target_rx) =
        start_link_script(frame, child, LINK_ITEM_TARGET, target_source);
    let (plain_start, plain_item, plain_rx) =
        start_link_script(frame, child, LINK_ITEM_PLAIN, plain_source);
    for (tag, outcome) in [
        ("sender", &sender_start),
        ("target", &target_start),
        ("plain", &plain_start),
    ] {
        match outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                finished,
                ..
            } => {
                assert!(ran_state_entry, "the {tag} script ran no state_entry");
                assert!(finished, "the {tag} script's region start did not finish");
            }
            other => panic!("the {tag} script did not start: {other:?}"),
        }
    }
    Linkset {
        sender: (sender_item, sender_rx, start_say(&sender_start, "sender")),
        target: (target_item, target_rx, start_say(&target_start, "target")),
        plain: (plain_item, plain_rx, start_say(&plain_start, "plain")),
    }
}

/// The linkset section of P4.19e against the row: the message reaches every
/// script of the targeted prim, the one with a handler runs it on the
/// recording's own four parameters and the empty detect array, the one without
/// has its post dropped, and the untargeted prim's sender — handler and all —
/// hears nothing inside the window the replay holds open.
#[test]
fn the_linkset_section_matches_the_p4_19e_recording() {
    let recording = link_recording();
    let (child, _) = recording.prim("child");
    let frame = link_frame(&recording);
    let linkset = start_linkset(&frame, &recording);

    // The three entries are the recording's first three said lines, in its
    // own order.
    assert_eq!(
        &recording.says[..3],
        [
            linkset.sender.2.as_slice(),
            linkset.target.2.as_slice(),
            linkset.plain.2.as_slice(),
        ]
        .as_slice(),
        "the three entries are not the recording's first three said lines"
    );

    // The message, from the recording's own args line, to the targeted prim.
    let recorded = recording.args("target");
    let post = recorded.post();
    assert_eq!(
        post.sender_link, 1,
        "the recording's sender is not the root prim"
    );
    assert_eq!(
        post.num, 42,
        "the recording's message is not the one replayed"
    );
    assert_eq!(
        post.text.as_ref(),
        b"hello".as_slice(),
        "the recording's str is not replayed"
    );
    assert_eq!(
        post.key.as_ref(),
        b"42424242-4242-4242-4242-424242424242".as_slice(),
        "the recording's id is not replayed"
    );
    let got = recorded.said_line("target");
    let offered = frame
        .post_link_message(child, post)
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The walk offered the message to every LSL item of the targeted prim, in
    // the stored order: the target and the plain script, both of them.
    assert_eq!(
        offered, 2,
        "the targeted prim did not offer the message to both of its scripts"
    );

    let thread = link_thread(&frame);

    // The recording's two `detect … 0` lines and its three `queue … 0` lines
    // are read at the queue, and the transient hold between a post and the
    // drive that consumes it is not observable from outside this thread: the
    // script thread's own scheduler loop drives a session its post made
    // runnable before a later command can read it, so the read below sees the
    // consumed state either way. What the queue carries while the message
    // waits — the `LINK_MESSAGE` kind and the empty detect array the pin's
    // call builds — is pinned at the queue itself, in
    // `crates/ferroan-scripting/src/events.rs`, and the recording's counts are
    // checked against it here.
    assert_eq!(
        recording.detect("target"),
        0,
        "the recording's target detect is not empty"
    );
    assert_eq!(
        recording.detect("plain"),
        0,
        "the recording's plain detect is not empty"
    );
    for (tag, held) in [
        ("sender", linkset.sender.0),
        ("target", linkset.target.0),
        ("plain", linkset.plain.0),
    ] {
        let state = thread
            .session_state(held)
            .unwrap()
            .unwrap_or_else(|| panic!("the {tag} session is not held before the drain"));
        assert!(
            state.queue.is_empty(),
            "the {tag} script holds {:?} before the drain",
            state.queue
        );
    }

    // The drain, as the pin's harness pumps its scheduler: every runnable
    // session is driven at the frozen reading.
    let report = thread.set_region_clock(Some(1_000)).unwrap();
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );

    // After the drain every post is consumed, and the recording's three
    // queue counts are the three empties.
    for (tag, held) in [
        ("sender", linkset.sender.0),
        ("target", linkset.target.0),
        ("plain", linkset.plain.0),
    ] {
        let state = thread
            .session_state(held)
            .unwrap()
            .unwrap_or_else(|| panic!("the {tag} session is gone after the drain"));
        assert!(
            state.queue.is_empty(),
            "the {tag} script still holds {:?} after the drain",
            state.queue
        );
    }
    assert_eq!(
        recording.queue("sender"),
        0,
        "the recording's sender queue is not empty"
    );
    assert_eq!(
        recording.queue("target"),
        0,
        "the recording's target queue is not empty"
    );
    assert_eq!(
        recording.queue("plain"),
        0,
        "the recording's plain queue is not empty"
    );

    let sender_run = ScriptRun::from_notes(&drain_notes(&linkset.sender.1));
    let target_run = ScriptRun::from_notes(&drain_notes(&linkset.target.1));
    let plain_run = ScriptRun::from_notes(&drain_notes(&linkset.plain.1));
    assert!(
        sender_run.faults.is_empty() && target_run.faults.is_empty() && plain_run.faults.is_empty(),
        "a script faulted: {:?} {:?} {:?}",
        sender_run.faults,
        target_run.faults,
        plain_run.faults
    );

    // The target ran the message and said what it carried, in its handler's
    // own text: the four parameters, each read off the arguments the delivery
    // pushed. That is the recording's `event target LINK_MESSAGE ran` and its
    // `said` line together.
    assert!(
        target_run.ran_link_message(),
        "the targeted prim's handler did not run: {:?}",
        target_run.ran
    );
    assert_eq!(
        target_run.says,
        vec![linkset.target.2.clone(), got.clone()],
        "the target's said lines are not its entry and the recording's line"
    );
    assert_eq!(
        recording.event("target", "LINK_MESSAGE").as_deref(),
        Some("LINK_MESSAGE ran"),
        "the recording does not say the target ran the message"
    );

    // The plain script's post was taken off its queue and no handler ran it:
    // the pin's `FindEventHandler` null, which is the drop.
    assert!(
        !plain_run.ran_link_message(),
        "the handler-less script ran a link message: {:?}",
        plain_run.ran
    );
    assert_eq!(
        plain_run.says,
        vec![linkset.plain.2.clone()],
        "the handler-less script said more than its entry"
    );
    assert_eq!(
        recording.event("plain", "LINK_MESSAGE").as_deref(),
        Some("LINK_MESSAGE dropped"),
        "the recording does not say the plain script's post was dropped"
    );

    // The untargeted prim's sender heard nothing, handler and all.
    assert!(
        !sender_run.ran_link_message(),
        "the untargeted prim's script ran a link message: {:?}",
        sender_run.ran
    );
    assert_eq!(
        sender_run.says,
        vec![linkset.sender.2.clone()],
        "the untargeted prim's script said more than its entry"
    );
    assert_eq!(
        recording.event("sender", "LINK_MESSAGE"),
        None,
        "the recording holds a link message line for the untargeted sender"
    );

    // Every said line the replay made, in the order the recording holds them,
    // less the one line the pin's own call side raised. The order is the
    // engine's: the three entries, then the message's.
    let mut replayed: Vec<Vec<u8>> = Vec::new();
    replayed.push(linkset.sender.2.clone());
    replayed.push(linkset.target.2.clone());
    replayed.push(linkset.plain.2.clone());
    replayed.extend(target_run.says.iter().skip(1).cloned());
    replayed.extend(sender_run.says.iter().skip(1).cloned());
    replayed.extend(plain_run.says.iter().skip(1).cloned());
    assert_eq!(
        replayed,
        recording.says_less_the_call_side(),
        "the run's said lines are not the recording's, less the call side's"
    );

    // The quiet window: nothing more arrives from any of the three.
    assert!(
        drain_notes(&linkset.sender.1).is_empty()
            && drain_notes(&linkset.target.1).is_empty()
            && drain_notes(&linkset.plain.1).is_empty(),
        "a script said or ran more after the window"
    );
}

/// The same message to the *root* prim, whose sender carries a `link_message`
/// handler of its own: it runs there and says what the recording's target
/// said. The recording's silence from the sender is therefore a fact about
/// targeting and not about handlers, and a delivery that posted to every prim,
/// or to none, or to the wrong one, fails this beside the compare above.
#[test]
fn the_message_reaches_the_sender_when_its_own_prim_is_targeted() {
    let recording = link_recording();
    let (root, _) = recording.prim("root");
    let frame = link_frame(&recording);
    let linkset = start_linkset(&frame, &recording);

    // The same message, now to the sender's own prim, which holds one script.
    let offered = frame
        .post_link_message(root, recording.args("target").post())
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        offered, 1,
        "the root prim did not offer the message to its one script"
    );

    let thread = link_thread(&frame);
    let report = thread.set_region_clock(Some(1_000)).unwrap();
    assert!(!report.capped, "the drain hit a cap");

    let sender_run = ScriptRun::from_notes(&drain_notes(&linkset.sender.1));
    let target_run = ScriptRun::from_notes(&drain_notes(&linkset.target.1));
    let plain_run = ScriptRun::from_notes(&drain_notes(&linkset.plain.1));
    assert!(
        sender_run.ran_link_message(),
        "the targeted prim's handler did not run: {:?}",
        sender_run.ran
    );
    assert_eq!(
        sender_run.says,
        vec![
            linkset.sender.2.clone(),
            recording.args("target").said_line("sender")
        ],
        "the targeted prim's sender did not say what its handler says"
    );

    // The child's two scripts were not targeted this time: neither ran the
    // message, neither said more than its entry, and neither holds a post.
    assert!(
        !target_run.ran_link_message(),
        "an untargeted prim's script ran the message: {:?}",
        target_run.ran
    );
    assert!(!plain_run.ran_link_message());
    assert_eq!(
        target_run.says,
        vec![linkset.target.2.clone()],
        "an untargeted prim's script said more than its entry"
    );
    assert_eq!(
        plain_run.says,
        vec![linkset.plain.2.clone()],
        "an untargeted prim's script said more than its entry"
    );
    for (tag, held) in [
        ("target", linkset.target.0),
        ("plain", linkset.plain.0),
        ("sender", linkset.sender.0),
    ] {
        let state = thread
            .session_state(held)
            .unwrap()
            .unwrap_or_else(|| panic!("the {tag} session is gone"));
        assert!(
            state.queue.is_empty(),
            "the {tag} script holds {:?} after the drain",
            state.queue
        );
    }
    assert!(
        drain_notes(&linkset.sender.1).is_empty()
            && drain_notes(&linkset.target.1).is_empty()
            && drain_notes(&linkset.plain.1).is_empty(),
        "a script said or ran more after the window"
    );
}

/// Every script of the targeted prim takes the message, not only the prim's
/// first, and the walk offers them in the stored order.
///
/// P4.19e's plain script has no `link_message` handler, so its post is dropped
/// whether or not the walk reached it: a delivery that offered the message to
/// one script of a prim and dropped the rest would match that recording. These
/// two scripts of one prim both carry a handler, both run, and their lines
/// arrive on one shared sink in the order the walk offered them — the order
/// `DrainPrimLane` keeps, the cloned task inventory's own and not a sort by
/// name (`PhloxEngine.cs` 2022-2059, the walk at 2036-2044, at Pin10).
#[test]
fn every_script_of_the_targeted_prim_takes_the_message() {
    let recording = link_recording();
    let part = Uuid::from_u128(LINK_PART_BOTH);
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![link_part(
                part,
                1,
                &[LINK_ITEM_BOTH_FIRST, LINK_ITEM_BOTH_SECOND],
            )],
        }]),
        None,
    )
    .unwrap();

    let (tx, rx) = mpsc::channel();
    for (item, source, tag) in [
        (LINK_ITEM_BOTH_FIRST, BOTH_FIRST, "first"),
        (LINK_ITEM_BOTH_SECOND, BOTH_SECOND, "second"),
    ] {
        match start_link_script_shared(&frame, part, item, source, tx.clone()) {
            RegionScriptOutcome::Started {
                ran_state_entry,
                finished,
                ..
            } => {
                assert!(ran_state_entry, "the {tag} script ran no state_entry");
                assert!(finished, "the {tag} script's region start did not finish");
            }
            other => panic!("the {tag} script did not start: {other:?}"),
        }
    }
    drop(tx);

    let offered = frame
        .post_link_message(part, recording.args("target").post())
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        offered, 2,
        "the prim did not offer the message to both of its scripts"
    );

    let thread = link_thread(&frame);
    let report = thread.set_region_clock(Some(1_000)).unwrap();
    assert!(!report.capped, "the drain hit a cap");

    // Every line both scripts said, in the order the drives ran them: the two
    // entries first, then the message each took, in the stored order.
    let mut says: Vec<Vec<u8>> = Vec::new();
    let mut ran = 0;
    loop {
        match rx.recv_timeout(LINK_QUIET) {
            Ok(RegionNote::Says(sunk)) => {
                for say in &sunk {
                    assert_eq!(say.channel, 0, "a script said off channel 0");
                    says.push(say.message.clone());
                }
            }
            Ok(RegionNote::Ran(events)) => {
                ran += events
                    .iter()
                    // Q245's flag: a dropped completion is not a handler
                    // that ran, so it does not count here either.
                    .filter(|(event, ran_ok)| *ran_ok && *event == RanEvent::LinkMessage)
                    .count();
            }
            Ok(RegionNote::Fault(text)) => panic!("a script faulted: {text}"),
            Ok(RegionNote::Killed { message }) => panic!("a script was killed: {message}"),
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    assert_eq!(
        says,
        vec![
            "first entry".as_bytes().to_vec(),
            "second entry".as_bytes().to_vec(),
            "first got 42 hello".as_bytes().to_vec(),
            "second got 42 hello".as_bytes().to_vec(),
        ],
        "the two scripts did not each take the message, in the stored order"
    );
    assert_eq!(ran, 2, "both scripts did not run their handler");
}

/// A row of the targeted prim that is not an LSL script takes nothing.
///
/// Every part the replay builds holds running LSL items only — `link_part`
/// types every row it pushes — so a walk that offered every inventory row
/// would match this file's tests and the recording alike, and the filter
/// that keeps the prim's non-script rows out would be untested. The pin's
/// walk posts only to a row whose type is `AssetType.LSLText` or `10`
/// (`PhloxEngine.cs` 2042 at Pin10 `7dbaf74dd6`), and the captured C#
/// inventory's notecard row carries `InvType` 7 beside `Type` 0
/// (`fixtures/take/cases.json`, the row named "note"), so this part holds the
/// prim's first script beside one such row: the reply counts the script alone,
/// the script takes the message, and nothing else of the prim ran. The row is
/// dropped on its asset type, the column the walk reads; the test beside it
/// holds the two columns apart.
const LINK_ITEM_NOTECARD: u128 = 0x2430_0023;

#[test]
fn a_non_lsl_row_of_the_targeted_prim_takes_nothing() {
    let recording = link_recording();
    let part = Uuid::from_u128(LINK_PART_BOTH);
    let mut mixed = link_part(part, 1, &[LINK_ITEM_BOTH_FIRST]);
    let mut note = crate::xml::blank_item(1);
    note.item_id = Uuid::from_u128(LINK_ITEM_NOTECARD);
    note.inv_type = 7; // the captured notecard row's inventory type; its asset type stays 0
    note.running = false;
    mixed.items.push(note);
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![mixed],
        }]),
        None,
    )
    .unwrap();

    let (tx, rx) = mpsc::channel();
    match start_link_script_shared(&frame, part, LINK_ITEM_BOTH_FIRST, BOTH_FIRST, tx.clone()) {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "the script ran no state_entry");
            assert!(finished, "the script's region start did not finish");
        }
        other => panic!("the script did not start: {other:?}"),
    }
    drop(tx);

    let offered = frame
        .post_link_message(part, recording.args("target").post())
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        offered, 1,
        "the walk offered the message to the prim's notecard row too"
    );

    let thread = link_thread(&frame);
    let report = thread.set_region_clock(Some(1_000)).unwrap();
    assert!(!report.capped, "the drain hit a cap");

    let mut says: Vec<Vec<u8>> = Vec::new();
    let mut ran = 0;
    loop {
        match rx.recv_timeout(LINK_QUIET) {
            Ok(RegionNote::Says(sunk)) => {
                for say in &sunk {
                    assert_eq!(say.channel, 0, "a script said off channel 0");
                    says.push(say.message.clone());
                }
            }
            Ok(RegionNote::Ran(events)) => {
                ran += events
                    .iter()
                    // Q245's flag: a dropped completion is not a handler
                    // that ran, so it does not count here either.
                    .filter(|(event, ran_ok)| *ran_ok && *event == RanEvent::LinkMessage)
                    .count();
            }
            Ok(RegionNote::Fault(text)) => panic!("a script faulted: {text}"),
            Ok(RegionNote::Killed { message }) => panic!("a script was killed: {message}"),
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    assert_eq!(
        says,
        vec![
            "first entry".as_bytes().to_vec(),
            "first got 42 hello".as_bytes().to_vec(),
        ],
        "the script did not take the message alone"
    );
    assert_eq!(ran, 1, "the notecard's phantom post ran a handler");
}

/// The walk reads the asset-type column, not the inventory-type column
/// (Q243's first-pass review). The pin's `DrainPrimLane` posts only to a row
/// whose `Type` — `TaskInventoryItem.Type`, the asset type the store's
/// `assetType` column fills (`TaskInventoryItem.cs` 105-106,
/// `SQLiteSimulationData.cs` 1978-1979) — is `AssetType.LSLText` or `10`
/// (`PhloxEngine.cs` 2042 at Pin10), and the two columns are independent: the
/// object XML carries `<InvType>` and `<Type>` as separate elements
/// (`SceneObjectSerializer.cs` 557, 569), and the captured C# inventory's own
/// notecard row holds `InvType` 7 beside `Type` 0 (`fixtures/take/cases.json`,
/// the row named "note"). The value 10 is `AssetType.LSLText` itself, read
/// from the OpenMetaverse assembly at record time
/// (`fixtures/script-oracle/animation.txt`'s `atype lsltext 10` head line,
/// Q476's probe). A filter on the inventory-type column reads the other
/// column and diverges in both directions on a mismatched row: one whose
/// `invType` is 10 and whose `assetType` is not is offered by it and dropped
/// by the pin, and one whose `assetType` is 10 and whose `invType` is not is
/// dropped by it and offered by the pin. This test holds one of each in two
/// parts of one group and reads the walk's answer for each: 0 for the first,
/// 1 for the second. No script is started for either row, so the answer is
/// the walk's own count and nothing else; the second part's post reaches the
/// script thread for an item it does not hold and is dropped there with no
/// readout, as the pin's `PostScriptEvent` answers false for an item the
/// scheduler does not run and its callers ignore the answer
/// (`PhloxEngine.cs` 1777-1799, 2022-2059).
const LINK_ITEM_TYPE_PROBE_INV: u128 = 0x2430_0041;
const LINK_ITEM_TYPE_PROBE_ASSET: u128 = 0x2430_0042;
const LINK_PART_TYPE_PROBE_INV: u128 = 0x2430_0005;
const LINK_PART_TYPE_PROBE_ASSET: u128 = 0x2430_0006;

#[test]
fn the_walk_reads_the_asset_type_column_not_the_inventory_type() {
    let recording = link_recording();
    let post = recording.args("target").post();

    // The row an inventory-type filter offers and the pin drops: the
    // inventory type is the LSL one, the asset type is not.
    let mut inv_part = crate::xml::blank_part();
    inv_part.uuid = Uuid::from_u128(LINK_PART_TYPE_PROBE_INV);
    inv_part.link_num = 1;
    let mut inv_row = crate::xml::blank_item(1);
    inv_row.item_id = Uuid::from_u128(LINK_ITEM_TYPE_PROBE_INV);
    inv_row.inv_type = INV_TYPE_LSL;
    inv_row.asset_type = 0;
    inv_row.running = true;
    inv_part.items.push(inv_row);

    // The row the reverse filter drops and the pin offers: the asset type is
    // the LSL one, the inventory type is the captured notecard's.
    let mut asset_part = crate::xml::blank_part();
    asset_part.uuid = Uuid::from_u128(LINK_PART_TYPE_PROBE_ASSET);
    asset_part.link_num = 2;
    let mut asset_row = crate::xml::blank_item(1);
    asset_row.item_id = Uuid::from_u128(LINK_ITEM_TYPE_PROBE_ASSET);
    asset_row.asset_type = ASSET_TYPE_LSL_TEXT;
    asset_row.inv_type = 7;
    asset_row.running = true;
    asset_part.items.push(asset_row);

    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![inv_part, asset_part],
        }]),
        None,
    )
    .unwrap();

    let offered_inv = frame
        .post_link_message(Uuid::from_u128(LINK_PART_TYPE_PROBE_INV), post.clone())
        .unwrap()
        .blocking_wait()
        .unwrap();
    let offered_asset = frame
        .post_link_message(Uuid::from_u128(LINK_PART_TYPE_PROBE_ASSET), post)
        .unwrap()
        .blocking_wait()
        .unwrap();
    // One tuple so a walk reading the wrong column shows both of its answers
    // in one failure: the inventory-type row offered where the pin drops it,
    // and the asset-type row dropped where the pin offers it.
    assert_eq!(
        (offered_inv, offered_asset),
        (0, 1),
        "the walk must answer 0 to the row whose inventory type is 10 and whose \
         asset type is not — the pin's `DrainPrimLane` drops it at its `Type` \
         check — and 1 to the row whose asset type is the LSL one and whose \
         inventory type is not, which the pin offers"
    );
}

/// A part id no stored group holds. The replay's own prims and items take
/// `0x2430_0001`-`0x2430_0003` and `0x2430_0011`-`0x2430_0022`, and the
/// recording's two prims carry the file's own ids, so this is absent from
/// every scene the tests build; `a_part_the_scene_does_not_hold_offers_nothing`
/// asserts it is absent from the two the recording names before it uses it.
const LINK_PART_ABSENT: u128 = 0x2430_0009;

/// A part the stored scene does not hold offers nothing (Q243): the frame's
/// walk finds no such prim, posts to no item and answers 0, as the pin's
/// `PostObjectEvent` answers false for a part the world has not
/// (`PhloxEngine.cs` 1970-1971 at Pin10) and its pump ignores that answer
/// (`XmlRequest.cs` 121-126). Nothing is queued at any of the three scripts and
/// none of them runs a handler, so a walk that fell through to every part of
/// the scene, or that posted to a prim it could not read, fails here beside the
/// three compares above.
#[test]
fn a_part_the_scene_does_not_hold_offers_nothing() {
    let recording = link_recording();
    let (root, _) = recording.prim("root");
    let (child, _) = recording.prim("child");
    let frame = link_frame(&recording);
    let linkset = start_linkset(&frame, &recording);

    let absent = Uuid::from_u128(LINK_PART_ABSENT);
    assert_ne!(absent, root, "the 'absent' part is the linkset's root");
    assert_ne!(absent, child, "the 'absent' part is the linkset's child");

    let offered = frame
        .post_link_message(absent, recording.args("target").post())
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        offered, 0,
        "a part the scene does not hold offered scripts of its own"
    );

    let thread = link_thread(&frame);
    let report = thread.set_region_clock(Some(1_000)).unwrap();
    assert!(!report.capped, "the drain hit a cap");

    for (tag, held) in [
        ("sender", linkset.sender.0),
        ("target", linkset.target.0),
        ("plain", linkset.plain.0),
    ] {
        let state = thread
            .session_state(held)
            .unwrap()
            .unwrap_or_else(|| panic!("the {tag} session is gone"));
        assert!(
            state.queue.is_empty(),
            "the {tag} script holds {:?} after a post to a part the scene does not hold",
            state.queue
        );
    }

    let sender_run = ScriptRun::from_notes(&drain_notes(&linkset.sender.1));
    let target_run = ScriptRun::from_notes(&drain_notes(&linkset.target.1));
    let plain_run = ScriptRun::from_notes(&drain_notes(&linkset.plain.1));
    for (tag, run, entry) in [
        ("sender", &sender_run, &linkset.sender.2),
        ("target", &target_run, &linkset.target.2),
        ("plain", &plain_run, &linkset.plain.2),
    ] {
        assert!(
            run.faults.is_empty(),
            "the {tag} script faulted: {:?}",
            run.faults
        );
        assert!(
            !run.ran_link_message(),
            "the {tag} script ran a message posted to a part the scene does not hold: {:?}",
            run.ran
        );
        assert_eq!(
            run.says,
            vec![entry.clone()],
            "the {tag} script said more than its entry"
        );
    }
}

/// The key's text crosses the boundary whole, and the round trip through the
/// engine's cast keeps the hex-pair order, and the recording's own key cannot
/// show it: every byte of `42424242-4242-4242-4242-424242424242` is `0x42`,
/// so no permutation of them renders differently and a byte-order mistake
/// would pass every compare above. This probe posts the canonical text of a
/// key whose bytes are the strictly increasing `00` through `0f` and reads it
/// back through the handler's own `(string)id`. Q371's fix made the key cross
/// as its text: the delivery's push is the engine's string-to-key cast
/// (`luaSL_pushuuidlstring`), whose strict parse reads the canonical spelling
/// in string order — the first hex pair into `uuid[0]` — and the engine stores
/// the bytes as given and formats them in that order (`push_uuid_common`
/// pushes the 16 bytes as a string and interns them on it,
/// `uuid_bytes_to_str` formats `uuid[0]` first, `llsl.cpp` 51-74 of the
/// pinned engine at `a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1`) — the order
/// `ll_generate_key`'s version and variant nibbles already rely on, byte 6
/// carrying the version and byte 8 the variant. A post whose text crossed
/// reversed or reordered would render `0f0e0d0c-0b0a-0908-0706-050403020100`
/// and a mixed-endian one `04050607-0809-0607-0809-0a0b0c0d0e0f`; only the
/// text as it went in renders what is asserted here, which is what pins the
/// key-text contract `LinkMessagePost.key` documents.
const KEY_PROBE: &[u8] = b"default
{
    state_entry()
    {
        llSay(0, \"key probe entry\");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(0, \"key probe got \" + (string)id);
    }
}
";

/// The probe's key: sixteen strictly increasing bytes, whose reversal and whose
/// mixed-endian form both render differently.
const KEY_PROBE_UUID: &str = "00010203-0405-0607-0809-0a0b0c0d0e0f";

const LINK_ITEM_KEY_PROBE: u128 = 0x2430_0031;
const LINK_PART_KEY_PROBE: u128 = 0x2430_0004;

/// The key the probe posts reads back as the string it went in as.
#[test]
fn the_key_crosses_the_boundary_in_string_order() {
    let recording = link_recording();
    let args = recording.args("target");
    let part = Uuid::from_u128(LINK_PART_KEY_PROBE);
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![link_part(part, 1, &[LINK_ITEM_KEY_PROBE])],
        }]),
        None,
    )
    .unwrap();

    let (tx, rx) = mpsc::channel();
    match start_link_script_shared(&frame, part, LINK_ITEM_KEY_PROBE, KEY_PROBE, tx.clone()) {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "the probe script ran no state_entry");
            assert!(finished, "the probe script's region start did not finish");
        }
        other => panic!("the probe script did not start: {other:?}"),
    }
    drop(tx);

    let offered = frame
        .post_link_message(
            part,
            LinkMessagePost {
                sender_link: args.sender_link,
                num: args.num,
                text: args.text.clone().into(),
                key: Arc::from(KEY_PROBE_UUID.as_bytes().to_vec()),
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        offered, 1,
        "the probe prim did not offer the message to its one script"
    );

    let thread = link_thread(&frame);
    let report = thread.set_region_clock(Some(1_000)).unwrap();
    assert!(!report.capped, "the drain hit a cap");

    let run = ScriptRun::from_notes(&drain_notes(&rx));
    assert!(
        run.faults.is_empty(),
        "the probe script faulted: {:?}",
        run.faults
    );
    assert!(
        run.ran_link_message(),
        "the probe script did not run its handler: {:?}",
        run.ran
    );
    assert_eq!(
        run.says,
        vec![
            "key probe entry".as_bytes().to_vec(),
            format!("key probe got {KEY_PROBE_UUID}").into_bytes(),
        ],
        "the handler did not read the key back in the order its bytes went in"
    );
}

/// An oversized `str` is refused before the walk, as one refusal and not one
/// per item.
///
/// `ScriptThread::post_link_message` enforces the same cap on every post it
/// takes, but it takes one post per LSL item and the frame's walk hands it a
/// post for each, so a cap checked only there lets one oversized message be
/// copied once per item of the targeted prim before any of them is refused, and
/// reads as one `script.link-message-bytes` refusal per item rather than one.
/// `docs/LIMITS.md` claims the bound fixes what one fan-out can hold, and a cap
/// enforced after the copy does not fix it.
///
/// The post is one byte past the cap and goes to the recording's child prim,
/// which holds two scripts — the target with its handler and the plain script
/// without — so a fan-out that reached the walk would offer 2 and refuse
/// twice. The test asserts the error, that the counter moved by exactly one,
/// that no script holds anything after a drain, and that none of them ran a
/// handler or said more than its entry.
#[test]
fn an_oversized_str_is_refused_before_the_walk() {
    let _limits = crate::parcels::limits_lock();
    let recording = link_recording();
    let (child, _) = recording.prim("child");
    let frame = link_frame(&recording);
    let linkset = start_linkset(&frame, &recording);

    let oversized = POST_LINK_TEXT_BYTES + 1;
    let mut post = recording.args("target").post();
    post.text = vec![b'h'; oversized].into();
    assert_eq!(
        post.text.len(),
        oversized,
        "the post is not one byte past the cap"
    );

    let before = crate::parcels::limit_hits("script.link-message-bytes", "refuse");
    let error = frame.post_link_message(child, post).unwrap_err();
    let after = crate::parcels::limit_hits("script.link-message-bytes", "refuse");
    assert!(
        matches!(error, TerrainError::LinkMessageText),
        "an oversized str was not refused as the cap: {error:?}"
    );
    assert_eq!(
        after,
        before + 1,
        "one oversized post must read as exactly one refusal, where a cap checked after \
         the walk would read as one per item the walk offered"
    );

    let thread = link_thread(&frame);
    let report = thread.set_region_clock(Some(1_000)).unwrap();
    assert!(!report.capped, "the drain hit a cap");

    for (tag, held) in [
        ("sender", linkset.sender.0),
        ("target", linkset.target.0),
        ("plain", linkset.plain.0),
    ] {
        let state = thread
            .session_state(held)
            .unwrap()
            .unwrap_or_else(|| panic!("the {tag} session is gone"));
        assert!(
            state.queue.is_empty(),
            "the {tag} script holds {:?} after an oversized post",
            state.queue
        );
    }

    let sender_run = ScriptRun::from_notes(&drain_notes(&linkset.sender.1));
    let target_run = ScriptRun::from_notes(&drain_notes(&linkset.target.1));
    let plain_run = ScriptRun::from_notes(&drain_notes(&linkset.plain.1));
    for (tag, run, entry) in [
        ("sender", &sender_run, &linkset.sender.2),
        ("target", &target_run, &linkset.target.2),
        ("plain", &plain_run, &linkset.plain.2),
    ] {
        assert!(
            run.faults.is_empty(),
            "the {tag} script faulted: {:?}",
            run.faults
        );
        assert!(
            !run.ran_link_message(),
            "the {tag} script ran a message refused at the cap: {:?}",
            run.ran
        );
        assert_eq!(
            run.says,
            vec![entry.clone()],
            "the {tag} script said more than its entry"
        );
    }
}
