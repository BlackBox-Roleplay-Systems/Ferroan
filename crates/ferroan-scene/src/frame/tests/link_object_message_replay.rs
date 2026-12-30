// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q371's `llMessageLinked` and `osMessageObject` recording against the pin:
//! `fixtures/script-oracle/link-object-message.txt`, the P4.F3.7 recording
//! `tools/script-oracle` wrote from a real Phlox engine at Pin10, replayed
//! here on the Ferroan frame through the production region-start path — the
//! scripts below are the recording's own nineteen `.lsl` sources by their own
//! hashes, started through `TerrainFrame::start_region_script`, and every call
//! rides the real wire: the engine's dispatch, the generated bridge, the
//! frame's handler in `frame/scene_link_object_message.rs`, the post the
//! handler makes and the delivery that runs the receiving handler.
//!
//! The recording holds seven sections.
//!
//! - `root-sender`: a three-prim linkset, the sender in the root, fourteen
//!   `llMessageLinked` cases in the row's link-number table — LINK_THIS,
//!   LINK_SET, LINK_ALL_OTHERS, LINK_ALL_CHILDREN, 0, LINK_ROOT, link 2, link
//!   3, a number past the last prim, an unknown negative number, a NULL_KEY
//!   id, an empty str beside it and a pair of messages to one prim in call
//!   order. The sender hears its own message in the four self-selecting cases
//!   (the pin's call has no self-filter), each receiver's handler lines are
//!   the cases the table gives it, and the sender's own lines carry the root's
//!   link number.
//! - `child-sender`: the same linkset with the sender in the child at link 2.
//!   LINK_ALL_OTHERS and LINK_ALL_CHILDREN select different prim sets from a
//!   child — the pin's `GetLinkParts` excludes the script's own prim from
//!   OTHERS and the root part from CHILDREN, whatever link the sender sits at
//!   (`LSLSystemAPI.cs` 7050-7079) — and the sender's handler lines carry the
//!   child's link number 2: Phlox sends `m_host.LinkNum` as it is, and this
//!   row reproduces that form. YEngine writes 0 only when the group's
//!   `PrimCount == 1` (`LSL_Api.cs` 5815-5817), so on this three-prim
//!   linkset the child's 2 is the same on both engines: the line pins Phlox's
//!   form and is not the line the two divide on — the divergence
//!   `docs/found/Q371.md` records lives in the single-prim object, and this
//!   fixture has no unlinked section.
//! - `walk`: one message to a child whose two scripts are named so the
//!   alphabetical order is the reverse of the rez order. The recording carries
//!   the two receivers' lines in the raw order the run left them, on `walk`
//!   lines: the walk inside the prim is the task-inventory clone's order
//!   (`PhloxEngine.DrainPrimLane`, `PhloxEngine.cs` 2022-2059), not a sort by
//!   name. Within one prim the chain is ordered — one lane, its posts in call
//!   order, the scheduler's pending queue FIFO — so the pair is deterministic
//!   where the cross-prim order is not, and the `said` groups (one channel per
//!   script) keep the file byte-stable across the pool order the pin leaves
//!   open between prims.
//! - `id-text`: the same three-prim linkset and one receiver in the child at
//!   link 2 — Q371's FIX round's section, the five id forms the delivery must
//!   tell apart: NULL_KEY, a raw text key (`"token"`), the empty text, a
//!   32-character spelling and a capitals spelling, the four the engine's
//!   strict parse refuses. The pin's body coalesces only a null
//!   (`id ?? UUID.Zero.ToString()`, `LSLSystemAPI.cs` 3082) and delivers the
//!   script's own key text; the receiver says what its handler got — the id's
//!   text — beside whether the delivered id is the zero key. The equality
//!   probe is the representation's: the pin's delivery hands the handler the
//!   engine's string-to-key cast (`luaSL_pushuuidlstring`), a userdata whose
//!   NULL_KEY text compresses back to the zero key (`eq=1`), while a plain
//!   string in the slot would answer 0 to `id == NULL_KEY`; the four
//!   uncompressed texts cross whole (`eq=0`).
//! - `os-shipped`: the shipped stance, no `[OSSL]` key, on which the gate's
//!   own maximum is VeryLow (`OsslGate.cs` 93-107) and `osMessageObject` —
//!   `OsslCheck(TlLow, …)` at `LSLSystemAPI.cs` 13049 — is refused with the
//!   wrapped threat text and stops the script. The target prim and its two
//!   dataserver scripts are installed anyway, so a refusal that came from a
//!   missing object instead of from the gate would say something else and
//!   fail; their silence is the proof the post never happened.
//! - `os-body`: `Allow_osMessageObject = true` and the body's three cases — a
//!   found prim (the dataserver event with the sender prim's key and the
//!   message, to both scripts of the target prim, in the walk's order), an
//!   invalid key (the shout and the script going on) and a missing key (the
//!   not-found shout naming the parsed key, and the script going on).
//!   `ShoutError` does not sleep, so the sender survives all three.
//! - `os-owner-line`: `Allow_osMessageObject = <owner A's key>` — the shipped
//!   line's estate form needs world data this harness does not carry, so the
//!   row's "one allowed owner and one refused owner" runs as the OWNERUUID
//!   grant (`OsslGate.cs` 217-218): the script in owner A's prim is allowed
//!   and its dataserver lands, the script in owner B's prim is refused with
//!   the bare reason inside the gate's wrap and stops.
//!
//! # What the recording tells apart
//!
//! The compare is the whole recorded stream of every section, byte for byte,
//! channel and order included, so a wrong implementation fails rather than
//! passing beside it: a delivery that posted to every prim or to none adds or
//! drops handler lines; a walk sorted by name swaps the `walk` pair; a sender
//! link number of 0 rewrites the child-sender lines, which carry the child's
//! 2; an id coalesced to the zero key rewrites the canonical cases' lines and
//! every `id-text` case but the zero key's, a lenient parse that re-renders a
//! key canonically rewrites the section's 32-character and capitals lines, a
//! plain string pushed in the key slot rewrites the zero key's `eq=1`; a gate
//! that passed everything leaves `os-shipped` and `os-owner-line` without
//! their stops and their shouts; a missing self-filter empties the sender's
//! own four lines. The stop sections also pin the asset keys the shouts name,
//! so the replay's items carry the same keys the pin's run rezzed with.
//!
//! The rules the recording cannot carry are left to the rows that own them:
//! the 50 ms back-pressure (`LinkMessageBackPressure`, `LSLSystemAPI.cs`
//! 305-323) P4.23/Q275 landed in `scene_link_object_message.rs` under
//! `[InWorldz.Phlox] LinkMessageThrottle`, and this replay still drives no call
//! that raises it, the section of `sleeps.txt` that measures it needing the
//! receiver's queue filled by sixty-three real posts; `OfferToOtherEngines` has
//! no other engine to offer, Ferroan running one script engine per region; and
//! the null host's `osMessageObject` dereference the pin would die on is a gap
//! `docs/found/Q371.md` records — the pin's harness cannot rez a script into
//! a part that is not there, so the recording carries no such section.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const LOM_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The window that proves nothing more arrives: a fixed quiet window after
/// the pump, the shape the link replay's settle check uses, behind a first
/// wait generous enough for the first note of a section.
const LOM_FIRST_WAIT: Duration = Duration::from_secs(30);
const LOM_QUIET: Duration = Duration::from_millis(1500);

/// The prims' ids, as the recording's `prim` lines carry them and as the C#
/// set (`LinkObjectMessage.cs`) pinned them: this row's block, 00000371…, so
/// no other set's recording names them. The shape test ties the recording's
/// lines to these constants, and the frame builders take the recording's own
/// lines, so a regenerated file that moved an id fails the tie instead of
/// rebuilding a different scene.
const LOM_ROOT: &str = "00000000-0000-0000-0000-000003710001";
const LOM_CHILD_A: &str = "00000000-0000-0000-0000-000003710002";
const LOM_CHILD_B: &str = "00000000-0000-0000-0000-000003710003";
const LOM_OS_SENDER_PRIM: &str = "00000000-0000-0000-0000-000003710004";
const LOM_OS_TARGET_PRIM: &str = "00000000-0000-0000-0000-000003710005";
const LOM_OWNER_A_PRIM: &str = "00000000-0000-0000-0000-000003710006";
const LOM_OWNER_B_PRIM: &str = "00000000-0000-0000-0000-000003710007";

/// The two owners the owner-line grant distinguishes, the key the link cases
/// send, the missing key the body section aims at, the zero key the NULL_KEY
/// cases coalesce to, and the harness's own owner the other sections' prims
/// carry (`Program.cs`' `Owner`).
const LOM_OWNER_A: &str = "00000000-0000-0000-0000-00000371a001";
const LOM_OWNER_B: &str = "00000000-0000-0000-0000-00000371b001";
const LOM_SENT_KEY: &str = "00000000-0000-0000-0000-00000371c001";
const LOM_MISSING_KEY: &str = "00000000-0000-0000-0000-00000371000f";
const LOM_ZERO_KEY: &str = "00000000-0000-0000-0000-000000000000";
const LOM_HARNESS_OWNER: &str = "00000000-0000-0000-0000-000000002222";

/// The asset keys the C# rezzed the gated senders with — one per gated
/// script, because the stop's shout names the item's asset and the replay
/// drives the recorded key on its own item (`LinkObjectMessage.cs`,
/// `OsShippedAsset` and beside). The recording carries no `asset` line; the
/// shout's bytes carry the key, and the shape test ties them to these.
const LOM_SHIPPED_ASSET: &str = "00000000-0000-0000-0000-00000371d001";
const LOM_BODY_ASSET: &str = "00000000-0000-0000-0000-00000371d002";
const LOM_OWNER_A_ASSET: &str = "00000000-0000-0000-0000-00000371d003";
const LOM_OWNER_B_ASSET: &str = "00000000-0000-0000-0000-00000371d004";

/// The replay's own item ids — the recording names its scripts by the hash of
/// their source and not by an item id, so these are the replay's, in this
/// row's block.
const LOM_ITEM_SENDER: u128 = 0x3710_0111;
const LOM_ITEM_FIRST: u128 = 0x3710_0112;
const LOM_ITEM_SECOND: u128 = 0x3710_0113;
const LOM_ITEM_THIRD: u128 = 0x3710_0114;
const LOM_C_SENDER: u128 = 0x3710_0121;
const LOM_C_ROOT: u128 = 0x3710_0122;
const LOM_C_SIB: u128 = 0x3710_0123;
const LOM_C_THIRD: u128 = 0x3710_0124;
const LOM_W_SENDER: u128 = 0x3710_0131;
const LOM_W_ZETA: u128 = 0x3710_0132;
const LOM_W_ALPHA: u128 = 0x3710_0133;
const LOM_O_GATED: u128 = 0x3710_0141;
const LOM_O_ZD: u128 = 0x3710_0142;
const LOM_O_AD: u128 = 0x3710_0143;
const LOM_B_BODY: u128 = 0x3710_0151;
const LOM_B_ZD: u128 = 0x3710_0152;
const LOM_B_AD: u128 = 0x3710_0153;
const LOM_A_OA: u128 = 0x3710_0161;
const LOM_A_OB: u128 = 0x3710_0162;
const LOM_A_ZD: u128 = 0x3710_0163;
const LOM_A_AD: u128 = 0x3710_0164;
const LOM_I_SENDER: u128 = 0x3710_0171;
const LOM_I_RECV: u128 = 0x3710_0172;

/// The gate's two refusal texts, as the pin throws them and as Ferroan's
/// handler answers them: `Test`'s bare reason (`OsslGate.cs` 208-241) inside
/// `Check`'s wrap (121-128) — the form both the status's `terminated=` and
/// the stop's shout carry, as `creation.txt`'s own lines say.
const LOM_SHIPPED_REFUSAL: &str = "OSSL Permission Error: osMessageObject permission denied.  Allowed threat level is VeryLow but function threat level is Low";
const LOM_OWNER_REFUSAL: &str = "OSSL Permission Error: osMessageObject permission denied";

/// The body's invalid-key shout, as `ShoutError` speaks it
/// (`LSLSystemAPI.cs` 658-662 prefixes `Script error: ` and rides
/// DEBUG_CHANNEL; the body's own text at 13050), and the debug channel itself
/// (SlConst.cs 77). The missing-key shout names the parsed key, which the
/// shape test forms from [`LOM_MISSING_KEY`].
const LOM_INVALID_KEY_SHOUT: &str =
    "Script error: osMessageObject() cannot send messages to objects with invalid UUIDs";
const LOM_DEBUG_CHANNEL: i32 = 2147483647;

/// The recording's nineteen sources, by the section and tag the recording
/// names them under. The same tag means different scripts in different
/// sections (`sender` is the root's and the child's case scripts; `third` is
/// three different receivers), so the tie is per section and not per tag;
/// `zd` and `ad` are one source each, recorded in three sections under one
/// hash.
fn section_source(section: &str, tag: &str) -> &'static str {
    match (section, tag) {
        ("root-sender", "sender") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-root.lsl")
        }
        ("root-sender", "first") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-first.lsl")
        }
        ("root-sender", "second") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-second.lsl")
        }
        ("root-sender", "third") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-third.lsl")
        }
        ("child-sender", "sender") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-csender.lsl")
        }
        ("child-sender", "root") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-croot.lsl")
        }
        ("child-sender", "sib") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-csib.lsl")
        }
        ("child-sender", "third") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-cthird.lsl")
        }
        ("walk", "sender") => {
            include_str!(
                "../../../../../fixtures/script-oracle/link-object-message-walk-sender.lsl"
            )
        }
        ("walk", "zeta") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-walk-zeta.lsl")
        }
        ("walk", "alpha") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-walk-alpha.lsl")
        }
        ("id-text", "sender") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-id-sender.lsl")
        }
        ("id-text", "recv") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-id-recv.lsl")
        }
        ("os-shipped", "gated") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-gated.lsl")
        }
        ("os-shipped", "zd") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-zd.lsl")
        }
        ("os-shipped", "ad") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-ad.lsl")
        }
        ("os-body", "body") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-body.lsl")
        }
        ("os-body", "zd") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-zd.lsl")
        }
        ("os-body", "ad") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-ad.lsl")
        }
        ("os-owner-line", "oa") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-oa.lsl")
        }
        ("os-owner-line", "ob") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-ob.lsl")
        }
        ("os-owner-line", "zd") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-zd.lsl")
        }
        ("os-owner-line", "ad") => {
            include_str!("../../../../../fixtures/script-oracle/link-object-message-os-ad.lsl")
        }
        _ => panic!("the recording names no {tag} script of the {section} section"),
    }
}

fn lom_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is hex"))
        .collect()
}

fn parse_uuid(word: Option<&str>, line: &str) -> Uuid {
    let text = word.unwrap_or_else(|| panic!("a prim line has no uuid: {line}"));
    text.parse::<Uuid>()
        .unwrap_or_else(|error| panic!("a prim line's uuid is malformed: {error}: {line}"))
}

/// One recorded prim: its name, uuid, owner and link number. The position is
/// carried for the shape of the line and not read — no rule below turns on
/// where a prim stands.
#[derive(Debug)]
struct LomPrim {
    which: String,
    uuid: Uuid,
    owner: Uuid,
    link: i32,
}

/// One recorded tail figure: a script's `state`, `status` and `on-run-queue`
/// lines, in the file's order.
#[derive(Debug)]
struct LomTail {
    tag: String,
    state: String,
    status: String,
    on_run_queue: String,
}

/// One recorded section. Every field is filled by the parse and checked by
/// `the_link_object_message_recording_is_what_the_row_names`.
#[derive(Debug)]
struct LomSection {
    name: String,
    engine: Option<String>,
    ossl: Vec<String>,
    /// Each `script` line's tag and hash, in the file's order.
    scripts: Vec<(String, String)>,
    prims: Vec<LomPrim>,
    /// Each `said` line, in the file's order: channels ascending, the
    /// group's own lines in time order.
    says: Vec<(i32, Vec<u8>)>,
    /// Each `walk` line, in the file's order: the listed channels' lines in
    /// the raw time order the run left them.
    walks: Vec<(i32, Vec<u8>)>,
    tails: Vec<LomTail>,
}

impl LomSection {
    /// One prim by the name the recording gives it.
    fn prim(&self, which: &str) -> &LomPrim {
        self.prims
            .iter()
            .find(|prim| prim.which == which)
            .unwrap_or_else(|| panic!("the {} section records no {which} prim", self.name))
    }

    /// One tail by its tag.
    fn tail(&self, tag: &str) -> &LomTail {
        self.tails
            .iter()
            .find(|tail| tail.tag == tag)
            .unwrap_or_else(|| panic!("the {} section records no {tag} tail", self.name))
    }

    /// The recorded `terminated=` text of a tail's status line, as the pin's
    /// status record carries it (`SchedulerHarness.StatusOf`).
    fn terminated(&self, tag: &str) -> Option<&str> {
        self.tail(tag)
            .status
            .split_once(" terminated=")
            .map(|(_, text)| text)
    }

    /// The said lines on one channel, in the recording's order.
    fn says_on(&self, channel: i32) -> Vec<&[u8]> {
        self.says
            .iter()
            .filter(|(say_channel, _)| *say_channel == channel)
            .map(|(_, message)| message.as_slice())
            .collect()
    }
}

/// The whole recording and its ties: the digest over the file, the pin, the
/// engine every section names, the seven sections in the oracle's order, and
/// the nineteen source hashes against the sources the replay drives. The
/// shape the row names is `the_link_object_message_recording_is_what_the_row_names`.
struct LomRecording {
    sections: Vec<LomSection>,
}

impl LomRecording {
    fn section(&self, name: &str) -> &LomSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// One tail line's three figures as they arrive, before the section's tails
/// are assembled: a tag's `state`, `status` and `on-run-queue` may arrive in
/// any of three orders per tag as the file writes them in triplets.
type LomTailSlot = (String, Option<String>, Option<String>, Option<String>);

fn lom_recording() -> LomRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/link-object-message.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/link-object-message.sha256");
    assert_eq!(
        lom_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<LomSection> = Vec::new();
    // The section being parsed's tail slots, in first-appearance order, and
    // the flush that turns them into the section's tails.
    let mut tails: Vec<LomTailSlot> = Vec::new();
    let flush = |sections: &mut Vec<LomSection>, tails: &mut Vec<LomTailSlot>| {
        let Some(section) = sections.last_mut() else {
            return;
        };
        for (tag, state, status, on_run_queue) in tails.drain(..) {
            let state = state.unwrap_or_else(|| {
                panic!(
                    "the {} section's {} tail has no state line",
                    section.name, tag
                )
            });
            let status = status.unwrap_or_else(|| {
                panic!(
                    "the {} section's {} tail has no status line",
                    section.name, tag
                )
            });
            let on_run_queue = on_run_queue.unwrap_or_else(|| {
                panic!(
                    "the {} section's {} tail has no on-run-queue line",
                    section.name, tag
                )
            });
            section.tails.push(LomTail {
                tag,
                state,
                status,
                on_run_queue,
            });
        }
    };

    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a link-object-message.txt line has no key: {line}"));
        // The pin line precedes the first section, so it is checked here and
        // not in the per-section match below.
        if key == "pin" {
            assert_eq!(rest, LOM_PIN, "the recording is not at the pin");
            continue;
        }
        if key == "section" {
            flush(&mut sections, &mut tails);
            sections.push(LomSection {
                name: rest.to_owned(),
                engine: None,
                ossl: Vec::new(),
                scripts: Vec::new(),
                prims: Vec::new(),
                says: Vec::new(),
                walks: Vec::new(),
                tails: Vec::new(),
            });
            continue;
        }
        let current = sections
            .last_mut()
            .expect("a link-object-message.txt line before any section");
        match key {
            "engine" => {
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "the {} section was not recorded on the pinned Phlox engine",
                    current.name
                );
                current.engine = Some(rest.to_owned());
            }
            "ossl" => current.ossl.push(rest.to_owned()),
            "script" => {
                let (tag, hash) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a script line has no hash: {line}"));
                let source = section_source(&current.name, tag);
                assert_eq!(
                    lom_sha256(source.as_bytes()),
                    hash,
                    "the {} section's {tag} script is not the source the replay runs",
                    current.name
                );
                current.scripts.push((tag.to_owned(), hash.to_owned()));
            }
            "prim" => {
                let mut words = rest.split(' ');
                let which = words.next().expect("a prim line has no name").to_owned();
                let uuid = parse_uuid(words.next(), line);
                assert_eq!(
                    words.next(),
                    Some("owner"),
                    "a prim line carries no owner: {line}"
                );
                let owner = parse_uuid(words.next(), line);
                assert_eq!(
                    words.next(),
                    Some("at"),
                    "a prim line carries no position: {line}"
                );
                let _x = words.next();
                let _y = words.next();
                let _z = words.next();
                assert_eq!(
                    words.next(),
                    Some("link"),
                    "a prim line carries no link number: {line}"
                );
                let link = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no link number: {line}"))
                    .parse::<i32>()
                    .unwrap_or_else(|error| {
                        panic!("a prim line's link number is malformed: {error}")
                    });
                assert!(
                    words.next().is_none(),
                    "a prim line has extra words: {line}"
                );
                current.prims.push(LomPrim {
                    which,
                    uuid,
                    owner,
                    link,
                });
            }
            "said" | "walk" => {
                let (channel, hex) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a {key} line has no hex: {line}"));
                let channel: i32 = channel
                    .parse()
                    .unwrap_or_else(|error| panic!("the {key} channel is not a number: {error}"));
                let message = unhex(hex);
                if key == "said" {
                    current.says.push((channel, message));
                } else {
                    current.walks.push((channel, message));
                }
            }
            "state" | "status" | "on-run-queue" => {
                let (tag, value) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a {key} line has no value: {line}"));
                // The position first: an `iter_mut().find()` match would hold
                // the mutable borrow across the arms, and the `None` arm
                // pushes.
                let at = tails.iter().position(|(seen, _, _, _)| seen == tag);
                match at {
                    Some(index) => {
                        let (_, slot_state, slot_status, slot_queue) = &mut tails[index];
                        match key {
                            "state" => *slot_state = Some(value.to_owned()),
                            "status" => *slot_status = Some(value.to_owned()),
                            _ => *slot_queue = Some(value.to_owned()),
                        }
                    }
                    None => tails.push(match key {
                        "state" => (tag.to_owned(), Some(value.to_owned()), None, None),
                        "status" => (tag.to_owned(), None, Some(value.to_owned()), None),
                        _ => (tag.to_owned(), None, None, Some(value.to_owned())),
                    }),
                }
            }
            other => panic!("the recording holds an unrecognised {other} line: {line}"),
        }
    }
    flush(&mut sections, &mut tails);

    assert_eq!(
        sections
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        [
            "root-sender",
            "child-sender",
            "walk",
            "id-text",
            "os-shipped",
            "os-body",
            "os-owner-line"
        ],
        "the recording's sections are not the row's seven in the oracle's order"
    );
    for section in &sections {
        assert!(
            section.engine.is_some(),
            "the {} section names no engine",
            section.name
        );
        assert!(
            !section.ossl.is_empty(),
            "the {} section records no ossl stance",
            section.name
        );
        assert!(
            !section.tails.is_empty(),
            "the {} section records no tail",
            section.name
        );
    }

    LomRecording { sections }
}

// ── The frames the replays drive ─────────────────────────────────────────────

/// One stored part of the replay's scene: a blank part at the recording's
/// uuid, owner and link number, holding the given running LSL items in the
/// stored order — the order the oracle rezzed them, which is the order the
/// pin's lane walk reads and the walk section's evidence. A stored script row
/// carries both type columns at 10, as the link replay's rows do, and the
/// walk's filter reads the asset-type column the pin's `DrainPrimLane` reads.
fn lom_part(uuid: Uuid, owner: Uuid, link: i32, items: &[u128]) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.owner_id = owner;
    part.link_num = link;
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

fn lom_group(parts: Vec<ObjectPart>) -> ObjectGroup {
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// The script thread's handle, as the replays drive it: the frozen-clock
/// drain and the session read-backs run on the thread.
fn lom_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// The region start of one stored item onto the section's shared sink, in the
/// order the oracle rezzed the section's scripts. The sink is shared so the
/// notes of one section arrive in the order the drives ran them — which is
/// what the walk lines' raw order reads. `asset` is the key the replay's item
/// carries: the nil key for the scripts no stop names and the section's
/// pinned asset for the gated senders, whose stops' shouts name it.
fn start_lom_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    asset: &str,
    source: &str,
    tx: Sender<RegionNote>,
) -> RegionScriptOutcome {
    let record = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
        asset_id: Uuid::parse_str(asset).expect("the asset is a key"),
    };
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_region_script(record, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered")
}

/// The pump and the quiet window: the frozen-clock drain as the link replay
/// pumps it — every runnable session driven at the frozen reading — and then
/// every note the sink carried, up to the fixed window that proves none more
/// comes. By the time the pump answers, every drive the posts raised has run
/// and sent, so the notes below are the section's whole stream.
fn pump_and_drain(frame: &TerrainFrame, rx: &mpsc::Receiver<RegionNote>) -> Vec<RegionNote> {
    drain_within(frame, rx, LOM_FIRST_WAIT)
}

/// The same drain with the first wait named by the caller, for the two frames
/// whose notes are thrown away. The seven compares below read what a drain
/// collects, so each waits `LOM_FIRST_WAIT` for its section's first note; the
/// object spy frame's two scripts carry only a `dataserver` handler
/// (`fixtures/script-oracle/link-object-message-os-zd.lsl`,
/// `link-object-message-os-ad.lsl`), so nothing ever arrives on its channel and
/// that wait ran out in full — Q828 measured it as the 30.0 s of each of the
/// three tests that build both spy frames, 31.5 s against the 1.5 s of the
/// eight that build one, whose `first` receiver does have a `state_entry` and
/// says. The pump above is the part those frames need and it is unchanged: it
/// drives every runnable session, so a post that reached a spy prim has already
/// run and sits in that session's queue for `assert_spies_hold_nothing` to
/// read, and that read is the assertion. What the shorter window gives up is
/// the arrival of a note nobody collects.
fn drain_within(
    frame: &TerrainFrame,
    rx: &mpsc::Receiver<RegionNote>,
    first: Duration,
) -> Vec<RegionNote> {
    let thread = lom_thread(frame);
    let report = thread
        .set_region_clock(Some(1_000))
        .expect("the clock is set");
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    let mut notes = Vec::new();
    let mut wait = first;
    loop {
        match rx.recv_timeout(wait) {
            Ok(note) => {
                notes.push(note);
                wait = LOM_QUIET;
            }
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => return notes,
        }
    }
}

// ── The compares ─────────────────────────────────────────────────────────────

/// Every said line the notes carry, grouped by channel ascending and the
/// group's own lines in arrival order — the grouping the recording's `said`
/// lines carry, so the compare is between like for like and the cross-prim
/// order the pin's pool lanes leave open is not claimed.
fn said_groups(notes: &[RegionNote]) -> Vec<(i32, Vec<u8>)> {
    let mut all: Vec<(i32, Vec<u8>)> = Vec::new();
    for note in notes {
        if let RegionNote::Says(says) = note {
            for say in says {
                all.push((say.channel, say.message.clone()));
            }
        }
    }
    let mut channels: Vec<i32> = all.iter().map(|(channel, _)| *channel).collect();
    channels.sort_unstable();
    channels.dedup();
    let mut grouped = Vec::new();
    for channel in channels {
        grouped.extend(all.iter().filter(|(line, _)| *line == channel).cloned());
    }
    grouped
}

/// The whole recorded stream against the run's, line for line: the count and
/// then every line's channel and bytes.
fn assert_said_groups(what: &str, notes: &[RegionNote], section: &LomSection) {
    let got = said_groups(notes);
    assert_eq!(
        got.len(),
        section.says.len(),
        "the {what} run said {} lines, the pin recorded {}",
        got.len(),
        section.says.len()
    );
    for (index, ((got_channel, got_message), (want_channel, want_message))) in
        got.iter().zip(&section.says).enumerate()
    {
        assert_eq!(
            got_channel, want_channel,
            "the {what} section's line {index} is on channel {got_channel}, the pin recorded {want_channel}"
        );
        assert_eq!(
            got_message,
            want_message,
            "the {what} section's line {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(got_message),
            String::from_utf8_lossy(want_message)
        );
    }
}

/// The walk lines against the run's raw order: the notes' said lines whose
/// channel is among the recording's walk lines' channels, in arrival order.
/// This is the within-prim delivery order the pin's lane walk leaves and the
/// claim the walk section exists for — a walk sorted by name, or that posted
/// in another order, swaps this pair.
fn assert_walk_lines(what: &str, notes: &[RegionNote], section: &LomSection) {
    let mut channels: Vec<i32> = section.walks.iter().map(|(channel, _)| *channel).collect();
    channels.sort_unstable();
    channels.dedup();
    let mut got = Vec::new();
    for note in notes {
        if let RegionNote::Says(says) = note {
            for say in says {
                if channels.contains(&say.channel) {
                    got.push((say.channel, say.message.clone()));
                }
            }
        }
    }
    assert_eq!(
        got.len(),
        section.walks.len(),
        "the {what} run left {} walk lines, the pin recorded {}",
        got.len(),
        section.walks.len()
    );
    for (index, ((got_channel, got_message), (want_channel, want_message))) in
        got.iter().zip(&section.walks).enumerate()
    {
        assert_eq!(
            got_channel, want_channel,
            "the {what} walk line {index} is on another channel than the pin recorded"
        );
        assert_eq!(
            got_message,
            want_message,
            "the {what} walk line {index}: Ferroan says {:?}, the pin recorded {:?} — the walk inside one prim is the stored order, not a sort by name",
            String::from_utf8_lossy(got_message),
            String::from_utf8_lossy(want_message)
        );
    }
}

/// A script that started: the outcome is Started, and — where the flag is
/// demanded — it reads as asked. The demand is `None` for the scripts with a
/// state_entry and `Some(false)` for the two receivers that carry none: for
/// the others the flag is not read either way, because the first drive's
/// eight budgeted slices of interpreter work can leave it parked with the
/// run unfinished, as `changed_replay` records, and the scheduler loop drives
/// it on. The whole say stream, the empty queues and the quiet window are the
/// completion evidence for those, and a script with no handler at all cannot
/// park: its flag reads false deterministically.
fn assert_started(tag: &str, outcome: &RegionScriptOutcome, ran_state_entry: Option<bool>) {
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry: ran,
            ..
        } => {
            if let Some(want) = ran_state_entry {
                assert_eq!(
                    *ran, want,
                    "the {tag} script's state_entry ran flag is not {want}"
                );
            }
        }
        other => panic!("the {tag} script did not start: {other:?}"),
    }
}

/// A stopped script: the outcome is the pin's stop with the recorded
/// terminated text — the wrap included, as `Check` throws it — and the notes
/// carry the kill with the same text, as `TerminateWithError` speaks it.
fn assert_stopped(
    tag: &str,
    outcome: &RegionScriptOutcome,
    notes: &[RegionNote],
    terminated: &str,
) {
    assert_eq!(
        outcome,
        &RegionScriptOutcome::Refused(terminated.to_owned()),
        "the {tag} script's stop is not the recorded refusal"
    );
    assert!(
        notes
            .iter()
            .any(|note| matches!(note, RegionNote::Killed { message } if message == terminated)),
        "the {tag} script's kill note is not the recorded stop"
    );
}

/// No fault and no kill among the notes — for the sections whose scripts all
/// survive: a delivery that stopped one, or a call the gate refused where the
/// pin's ran, fails here beside the stream compare.
fn assert_no_stops(what: &str, notes: &[RegionNote]) {
    for note in notes {
        match note {
            RegionNote::Fault(text) => panic!("the {what} section faulted: {text}"),
            RegionNote::Killed { message } => {
                panic!("the {what} section stopped a script: {message}")
            }
            _ => {}
        }
    }
}

/// The recording's own tail lines read back off Ferroan's script thread, the
/// way the grid replay reads its sessions back: every surviving session's
/// held run state answers the recorded `state` line and its queue is empty
/// as the recorded `queued=0` figures read, and every killed script's
/// session is gone — Ferroan's answer to the recording's `state Killed`,
/// `on-run-queue false` and `queued=0` death lines, a stopped script leaving
/// nothing held, runnable, on the run queue or queued. The `status` line's
/// `Enabled`, `GeneralEnable` and `LocalDisable` fields and the separate
/// `on-run-queue` flag have no Ferroan read-back seam — a released session
/// is off the run queue and holds no events, and a held one is read between
/// executes, so it rests — and the terminated text is compared at the stop's
/// outcome and the kill note.
fn assert_sessions_read_back(
    frame: &TerrainFrame,
    section: &LomSection,
    held: &[(&str, u128)],
    killed: &[(&str, u128)],
) {
    let thread = lom_thread(frame);
    for (tag, item) in held {
        let state = thread
            .session_state(Uuid::from_u128(*item))
            .expect("the session read-back")
            .unwrap_or_else(|| {
                panic!(
                    "the {} section's recording holds {} in {} and Ferroan has no session for it",
                    section.name,
                    tag,
                    section.tail(tag).state
                )
            });
        assert_eq!(
            state.runstate.name(),
            section.tail(tag).state,
            "the {} section's recorded state of {} is not what Ferroan's run left",
            section.name,
            tag
        );
        assert!(
            state.queue.is_empty(),
            "the {} section's {tag} script still holds {:?} after the drain",
            section.name,
            state.queue
        );
    }
    for (tag, item) in killed {
        let session = thread
            .session_state(Uuid::from_u128(*item))
            .expect("the session read-back");
        assert!(
            session.is_none(),
            "the {} section's recording says {tag} died and left nothing, and Ferroan still holds it: {session:?}",
            section.name
        );
    }
}

/// The region ini a section runs on, built from the recording's own `ossl`
/// lines: `(shipped)` is the ini with no `[OSSL]` section at all — the
/// creation replay's shipped stance — and each other line is an `[OSSL]` key
/// as written. The os sections' tests round-trip it through [`ossl_keys`].
fn lom_ini(section: &LomSection) -> String {
    if section.ossl.len() == 1 && section.ossl[0] == "(shipped)" {
        return "[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nChatThrottle = false\n".to_owned();
    }
    let mut ini = String::from("[Startup]\nphysics = Jolt\n[OSSL]\n");
    for line in &section.ossl {
        ini.push_str(line);
        ini.push('\n');
    }
    // Written last, and after the loop rather than inside the literal: the
    // section's own keys are appended below the literal's `[OSSL]` header, so a
    // `[InWorldz.Phlox]` written in the literal would take them as its own and
    // [`ossl_keys`] would read an empty `[OSSL]` back off the ini.
    ini.push_str("\n[InWorldz.Phlox]\nChatThrottle = false\n");
    ini
}

/// The `[OSSL]` section's keys of one region ini, in order, each as
/// `name = value` — the same reading `OsslGate::new` makes, written out so
/// the recording's `ossl` lines and the Rust config can be compared. An ini
/// with no `[OSSL]` section is the shipped stance, which the oracle records
/// as `(shipped)` and not as an empty list.
fn ossl_keys(ini: &str) -> Vec<String> {
    let mut in_ossl = false;
    let mut keys = Vec::new();
    for line in ini.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_ossl = line == "[OSSL]";
            continue;
        }
        if in_ossl && let Some((name, value)) = line.split_once('=') {
            keys.push(format!("{} = {}", name.trim(), value.trim()));
        }
    }
    if keys.is_empty() {
        keys.push("(shipped)".to_owned());
    }
    keys
}

/// The recorded lines as text, for the shape test's byte-level ties.
fn texts(lines: Vec<&[u8]>) -> Vec<String> {
    lines
        .into_iter()
        .map(|line| String::from_utf8_lossy(line).into_owned())
        .collect()
}

/// One `status` record's fields, in the order the pin writes them
/// (`SchedulerHarness.StatusOf`): `Found`, `RunState`, `Enabled`,
/// `GeneralEnable`, `LocalDisable`, `queued` and `terminated`. The terminated
/// text carries spaces of its own, so it is split off before the rest is
/// split on the space between fields.
fn status_fields(status: &str) -> Vec<(&str, &str)> {
    let (head, terminated) = status
        .split_once(" terminated=")
        .unwrap_or_else(|| panic!("the status record carries no terminated field: {status}"));
    let mut fields: Vec<(&str, &str)> = head
        .split(' ')
        .map(|word| {
            let (name, value) = word
                .split_once('=')
                .unwrap_or_else(|| panic!("the status field {word} has no ="));
            (name, value)
        })
        .collect();
    fields.push(("terminated", terminated));
    fields
}

/// The distinct channels of a set of lines, ascending.
fn channels_of(lines: &[(i32, Vec<u8>)]) -> Vec<i32> {
    let mut channels: Vec<i32> = lines.iter().map(|(channel, _)| *channel).collect();
    channels.sort_unstable();
    channels.dedup();
    channels
}

/// The status record a running script leaves: every field of the pin's, as
/// `SchedulerHarness.StatusOf` writes it at the settled run.
const LOM_RUNNING_STATUS: &[(&str, &str)] = &[
    ("Found", "True"),
    ("RunState", "Waiting"),
    ("Enabled", "True"),
    ("GeneralEnable", "True"),
    ("LocalDisable", "None"),
    ("queued", "0"),
    ("terminated", "-"),
];

/// The status record's fields a stopped script leaves, less the terminated
/// text, which each stop section ties to its own refusal below.
const LOM_STOPPED_STATUS: &[(&str, &str)] = &[
    ("Found", "True"),
    ("RunState", "Killed"),
    ("Enabled", "False"),
    ("GeneralEnable", "False"),
    ("LocalDisable", "None"),
    ("queued", "0"),
];

/// The section's tails are the oracle's tags in its order.
fn check_tail_order(section: &LomSection, tags: &[&str]) {
    assert_eq!(
        section
            .tails
            .iter()
            .map(|tail| tail.tag.as_str())
            .collect::<Vec<_>>(),
        tags,
        "the {} section's tails are not the oracle's in its order",
        section.name
    );
}

/// One tail of a script that survived: the state, the whole status record and
/// the run-queue line, each as the pin's settled run left them.
fn check_waiting(section: &LomSection, tag: &str) {
    let tail = section.tail(tag);
    assert_eq!(
        tail.state, "Waiting",
        "the {} section's {tag} is not Waiting: {}",
        section.name, tail.state
    );
    assert_eq!(
        status_fields(&tail.status),
        LOM_RUNNING_STATUS,
        "the {} section's {tag} status record is not what a running script leaves: {}",
        section.name,
        tail.status
    );
    assert_eq!(
        tail.on_run_queue, "false",
        "the {} section's {tag} is still on the run queue",
        section.name
    );
}

/// One tail of a script the gate stopped: the state, the whole status record
/// with this section's refusal as the terminated text, and the run-queue
/// line — the figures `phlox status` carries for a killed script, and the
/// text Ferroan's own stop must answer with (the section replays compare it).
fn check_killed(section: &LomSection, tag: &str, terminated: &str) {
    let tail = section.tail(tag);
    assert_eq!(
        tail.state, "Killed",
        "the {} section's {tag} is not Killed: {}",
        section.name, tail.state
    );
    let mut want = LOM_STOPPED_STATUS.to_vec();
    want.push(("terminated", terminated));
    assert_eq!(
        status_fields(&tail.status),
        want,
        "the {} section's {tag} status record is not what the gate's stop leaves: {}",
        section.name,
        tail.status
    );
    assert_eq!(
        tail.on_run_queue, "false",
        "the {} section's {tag} is still on the run queue",
        section.name
    );
    assert_eq!(
        section.terminated(tag),
        Some(terminated),
        "the {} section's {tag} terminated text is not the refusal",
        section.name
    );
}

/// The prims of one section as (name, uuid, owner, link) tuples, against the
/// row's pinned ids.
fn check_prims(section: &LomSection, want: &[(&str, &str, &str, i32)]) {
    let got: Vec<(&str, String, String, i32)> = section
        .prims
        .iter()
        .map(|prim| {
            (
                prim.which.as_str(),
                prim.uuid.to_string(),
                prim.owner.to_string(),
                prim.link,
            )
        })
        .collect();
    assert_eq!(
        got.len(),
        want.len(),
        "the {} section's prim count moved",
        section.name
    );
    for (index, (name, uuid, owner, link)) in want.iter().enumerate() {
        assert_eq!(
            got[index],
            (*name, uuid.to_string(), owner.to_string(), *link),
            "the {} section's prim {index} is not the row's {name} at the pinned ids",
            section.name
        );
    }
}

// ── The recording's own shape ────────────────────────────────────────────────

/// What the row names, on the recording's side: the six sections' figures —
/// the script tags and their hashes (tied in the parse), the prims at the
/// row's pinned ids, the ossl stances, the said and walk counts, the channels
/// and the tail records — and the byte-level ties the constants carry: the
/// case markers, the child's link number, the walk pair in the raw order, the
/// two refusals inside the gate's wrap, the three shouts and the dataserver
/// lines' keys. A regeneration that moved any of them fails here instead of
/// being replayed as if it were the row's.
#[test]
fn the_link_object_message_recording_is_what_the_row_names() {
    let recording = lom_recording();

    // ── root-sender ─────────────────────────────────────────────────────────
    let root = recording.section("root-sender");
    assert_eq!(
        root.scripts
            .iter()
            .map(|(tag, _)| tag.as_str())
            .collect::<Vec<_>>(),
        ["sender", "first", "second", "third"],
        "the root-sender section's script tags moved"
    );
    check_prims(
        root,
        &[
            ("root", LOM_ROOT, LOM_HARNESS_OWNER, 1),
            ("childa", LOM_CHILD_A, LOM_HARNESS_OWNER, 2),
            ("childb", LOM_CHILD_B, LOM_HARNESS_OWNER, 3),
        ],
    );
    assert_eq!(root.ossl, ["(shipped)".to_owned()]);
    assert_eq!(
        root.says.len(),
        43,
        "the root-sender section's said count moved"
    );
    assert!(
        root.walks.is_empty(),
        "the root-sender section carries walk lines"
    );
    assert_eq!(channels_of(&root.says), [0, 101, 102, 103]);
    check_tail_order(root, &["sender", "first", "second", "third"]);
    for tag in ["sender", "first", "second", "third"] {
        check_waiting(root, tag);
    }

    // The sender's stream: the entry, the fourteen markers in fire order, the
    // fired marker, then its own four handler lines — the self-selecting
    // cases in fire order, each carrying the root's link number.
    let sender = texts(root.says_on(0));
    assert_eq!(
        sender.len(),
        20,
        "the root-sender's sender said {} lines",
        sender.len()
    );
    assert_eq!(sender[0], "sender entry");
    let markers = [
        "fire this LINK_THIS 101",
        "fire set LINK_SET 102",
        "fire others LINK_ALL_OTHERS 103",
        "fire children LINK_ALL_CHILDREN 104",
        "fire zero 0 105",
        "fire rootlink LINK_ROOT 106",
        "fire link2 2 107",
        "fire link3 3 108",
        "fire past 4 109",
        "fire unknown -5 110",
        "fire nullkey 2 111",
        "fire emptys 2 112",
        "fire order1 2 201",
        "fire order2 2 202",
    ];
    for (index, marker) in markers.iter().enumerate() {
        assert_eq!(
            sender[1 + index],
            *marker,
            "the sender's case {index} marker is not the table's"
        );
    }
    assert_eq!(sender[15], "sender fired");
    assert_eq!(
        sender[16..].to_vec(),
        vec![
            format!("sender got 1 101 s {LOM_SENT_KEY}"),
            format!("sender got 1 102 s {LOM_SENT_KEY}"),
            format!("sender got 1 105 s {LOM_SENT_KEY}"),
            format!("sender got 1 106 s {LOM_SENT_KEY}"),
        ],
        "the sender's own handler lines are not the four self-selecting cases"
    );

    // The first receiver: its entry, then the eight cases the table gives it,
    // the NULL_KEY and empty-str cases as the handlers read them and the pair
    // at 201/202 in call order.
    let first = texts(root.says_on(101));
    assert_eq!(
        first,
        [
            "first entry".to_owned(),
            format!("first got 1 102 s {LOM_SENT_KEY}"),
            format!("first got 1 103 s {LOM_SENT_KEY}"),
            format!("first got 1 104 s {LOM_SENT_KEY}"),
            format!("first got 1 107 s {LOM_SENT_KEY}"),
            format!("first got 1 111 text {LOM_ZERO_KEY}"),
            format!("first got 1 112  {LOM_ZERO_KEY}"),
            format!("first got 1 201 first {LOM_ZERO_KEY}"),
            format!("first got 1 202 second {LOM_ZERO_KEY}"),
        ],
        "the first receiver's stream is not the table's"
    );

    // The second receiver: the same eight in the same order under its own tag.
    let second = texts(root.says_on(102));
    assert_eq!(
        second,
        [
            "second entry".to_owned(),
            format!("second got 1 102 s {LOM_SENT_KEY}"),
            format!("second got 1 103 s {LOM_SENT_KEY}"),
            format!("second got 1 104 s {LOM_SENT_KEY}"),
            format!("second got 1 107 s {LOM_SENT_KEY}"),
            format!("second got 1 111 text {LOM_ZERO_KEY}"),
            format!("second got 1 112  {LOM_ZERO_KEY}"),
            format!("second got 1 201 first {LOM_ZERO_KEY}"),
            format!("second got 1 202 second {LOM_ZERO_KEY}"),
        ],
        "the second receiver's stream is not the table's"
    );

    // The third receiver: the four that select its own prim or every prim.
    let third = texts(root.says_on(103));
    assert_eq!(
        third,
        [
            "third entry".to_owned(),
            format!("third got 1 102 s {LOM_SENT_KEY}"),
            format!("third got 1 103 s {LOM_SENT_KEY}"),
            format!("third got 1 104 s {LOM_SENT_KEY}"),
            format!("third got 1 108 s {LOM_SENT_KEY}"),
        ],
        "the third receiver's stream is not the table's"
    );

    // ── child-sender ────────────────────────────────────────────────────────
    let child = recording.section("child-sender");
    assert_eq!(
        child
            .scripts
            .iter()
            .map(|(tag, _)| tag.as_str())
            .collect::<Vec<_>>(),
        ["sender", "root", "sib", "third"],
        "the child-sender section's script tags moved"
    );
    check_prims(
        child,
        &[
            ("root", LOM_ROOT, LOM_HARNESS_OWNER, 1),
            ("childa", LOM_CHILD_A, LOM_HARNESS_OWNER, 2),
            ("childb", LOM_CHILD_B, LOM_HARNESS_OWNER, 3),
        ],
    );
    assert_eq!(child.ossl, ["(shipped)".to_owned()]);
    assert_eq!(
        child.says.len(),
        20,
        "the child-sender section's said count moved"
    );
    assert!(
        child.walks.is_empty(),
        "the child-sender section carries walk lines"
    );
    assert_eq!(channels_of(&child.says), [0, 101, 102, 103]);
    check_tail_order(child, &["sender", "root", "sib", "third"]);
    for tag in ["sender", "root", "sib", "third"] {
        check_waiting(child, tag);
    }

    let sender = texts(child.says_on(0));
    assert_eq!(
        sender,
        [
            "sender entry".to_owned(),
            "fire this LINK_THIS 301".to_owned(),
            "fire others LINK_ALL_OTHERS 302".to_owned(),
            "fire children LINK_ALL_CHILDREN 303".to_owned(),
            "fire set LINK_SET 304".to_owned(),
            "sender fired".to_owned(),
            // The child's link number, not 0: Phlox sends m_host.LinkNum as it
            // is. YEngine writes 0 only when the group's PrimCount == 1
            // (LSL_Api.cs 5815-5817), so on this three-prim linkset the
            // child's 2 is the same on both engines — the divergence
            // docs/found/Q371.md records lives in the single-prim object, and
            // this fixture has no unlinked section.
            format!("sender got 2 301 s {LOM_SENT_KEY}"),
            format!("sender got 2 303 s {LOM_SENT_KEY}"),
            format!("sender got 2 304 s {LOM_SENT_KEY}"),
        ],
        "the child sender's stream is not the table's"
    );
    assert_eq!(
        texts(child.says_on(101)),
        [
            "root entry".to_owned(),
            format!("root got 2 302 s {LOM_SENT_KEY}"),
            format!("root got 2 304 s {LOM_SENT_KEY}"),
        ],
        "the root receiver hears others and set, and not children"
    );
    assert_eq!(
        texts(child.says_on(102)),
        [
            "sib entry".to_owned(),
            format!("sib got 2 301 s {LOM_SENT_KEY}"),
            format!("sib got 2 303 s {LOM_SENT_KEY}"),
            format!("sib got 2 304 s {LOM_SENT_KEY}"),
        ],
        "the sibling hears this, children and set, and not others"
    );
    assert_eq!(
        texts(child.says_on(103)),
        [
            "third entry".to_owned(),
            format!("third got 2 302 s {LOM_SENT_KEY}"),
            format!("third got 2 303 s {LOM_SENT_KEY}"),
            format!("third got 2 304 s {LOM_SENT_KEY}"),
        ],
        "the second child hears others, children and set"
    );

    // ── walk ────────────────────────────────────────────────────────────────
    let walk = recording.section("walk");
    assert_eq!(
        walk.scripts
            .iter()
            .map(|(tag, _)| tag.as_str())
            .collect::<Vec<_>>(),
        ["sender", "zeta", "alpha"],
        "the walk section's script tags moved"
    );
    check_prims(
        walk,
        &[
            ("root", LOM_ROOT, LOM_HARNESS_OWNER, 1),
            ("childa", LOM_CHILD_A, LOM_HARNESS_OWNER, 2),
        ],
    );
    assert_eq!(walk.ossl, ["(shipped)".to_owned()]);
    assert_eq!(walk.says.len(), 6, "the walk section's said count moved");
    assert_eq!(channels_of(&walk.says), [0, 101, 102]);
    check_tail_order(walk, &["sender", "zeta", "alpha"]);
    for tag in ["sender", "zeta", "alpha"] {
        check_waiting(walk, tag);
    }
    assert_eq!(
        texts(walk.says_on(0)),
        ["walk fire 2 999".to_owned(), "walk fired".to_owned()],
        "the walk sender's markers moved"
    );
    let zeta_got = format!("zeta got 1 999 walk {LOM_ZERO_KEY}");
    let alpha_got = format!("alpha got 1 999 walk {LOM_ZERO_KEY}");
    assert_eq!(
        texts(walk.says_on(101)),
        ["zeta entry".to_owned(), zeta_got.clone()],
        "the zeta receiver's stream moved"
    );
    assert_eq!(
        texts(walk.says_on(102)),
        ["alpha entry".to_owned(), alpha_got.clone()],
        "the alpha receiver's stream moved"
    );
    // The raw order: inside one prim the delivery chain is ordered, so the
    // first-walked script's line precedes the second's — the entry pair and
    // the got pair alike. The C# asserts the got pair's order before it
    // records, and this tie reads both pairs back in the file's raw order.
    assert_eq!(
        &walk.walks,
        &[
            (101, b"zeta entry".to_vec()),
            (102, b"alpha entry".to_vec()),
            (101, zeta_got.as_bytes().to_vec()),
            (102, alpha_got.as_bytes().to_vec()),
        ],
        "the walk section's raw order is not the rez order"
    );

    // ── id-text ─────────────────────────────────────────────────────────────
    let id_text = recording.section("id-text");
    assert_eq!(
        id_text
            .scripts
            .iter()
            .map(|(tag, _)| tag.as_str())
            .collect::<Vec<_>>(),
        ["sender", "recv"],
        "the id-text section's script tags moved"
    );
    check_prims(
        id_text,
        &[
            ("root", LOM_ROOT, LOM_HARNESS_OWNER, 1),
            ("childa", LOM_CHILD_A, LOM_HARNESS_OWNER, 2),
            ("childb", LOM_CHILD_B, LOM_HARNESS_OWNER, 3),
        ],
    );
    assert_eq!(id_text.ossl, ["(shipped)".to_owned()]);
    assert_eq!(
        id_text.says.len(),
        13,
        "the id-text section's said count moved"
    );
    assert!(
        id_text.walks.is_empty(),
        "the id-text section carries walk lines"
    );
    assert_eq!(channels_of(&id_text.says), [0, 101]);
    check_tail_order(id_text, &["sender", "recv"]);
    for tag in ["sender", "recv"] {
        check_waiting(id_text, tag);
    }
    assert_eq!(
        texts(id_text.says_on(0)),
        [
            "sender entry".to_owned(),
            "fire nullkey 2 401".to_owned(),
            "fire tokentext 2 402".to_owned(),
            "fire emptyid 2 403".to_owned(),
            "fire nodashid 2 404".to_owned(),
            "fire upperid 2 405".to_owned(),
            "sender fired".to_owned(),
        ],
        "the id-text sender's stream is not the table's"
    );
    // The receiver's five lines, whole: the zero key's text with the probe's
    // 1 — a plain string in the key slot would answer 0 to `id == NULL_KEY`
    // and could not write this line — and the four texts the engine's strict
    // parse refuses crossing as the script wrote them, each with the probe's
    // 0. A delivery that coalesced a refused spelling to the zero key, or
    // re-rendered a parsed key canonically, rewrites these lines.
    assert_eq!(
        texts(id_text.says_on(101)),
        [
            "recv entry".to_owned(),
            format!("recv got 1 401 p {LOM_ZERO_KEY} eq=1"),
            "recv got 1 402 p token eq=0".to_owned(),
            "recv got 1 403 p  eq=0".to_owned(),
            "recv got 1 404 p 0000000000000000000000000000c001 eq=0".to_owned(),
            "recv got 1 405 p 00000000-0000-0000-0000-00000371C001 eq=0".to_owned(),
        ],
        "the id-text receiver's stream is not the table's"
    );

    // ── os-shipped ──────────────────────────────────────────────────────────
    let shipped = recording.section("os-shipped");
    assert_eq!(
        shipped
            .scripts
            .iter()
            .map(|(tag, _)| tag.as_str())
            .collect::<Vec<_>>(),
        ["gated", "zd", "ad"],
        "the os-shipped section's script tags moved"
    );
    check_prims(
        shipped,
        &[
            ("osender", LOM_OS_SENDER_PRIM, LOM_HARNESS_OWNER, 0),
            ("target", LOM_OS_TARGET_PRIM, LOM_HARNESS_OWNER, 0),
        ],
    );
    assert_eq!(shipped.ossl, ["(shipped)".to_owned()]);
    assert_eq!(
        shipped.says.len(),
        3,
        "the os-shipped section's said count moved"
    );
    assert!(
        shipped.walks.is_empty(),
        "the os-shipped section carries walk lines"
    );
    assert_eq!(channels_of(&shipped.says), [0, LOM_DEBUG_CHANNEL]);
    check_tail_order(shipped, &["gated", "zd", "ad"]);
    check_killed(shipped, "gated", LOM_SHIPPED_REFUSAL);
    check_waiting(shipped, "zd");
    check_waiting(shipped, "ad");
    assert_eq!(
        texts(shipped.says_on(0)),
        ["os entry".to_owned(), "before".to_owned()],
        "the gated sender's lines are not the two that ran before the call"
    );
    assert!(
        shipped.says_on(101).is_empty() && shipped.says_on(102).is_empty(),
        "a target script spoke inside the refusal section"
    );
    // The stop's shout: the pin's kill text naming the gated script's asset
    // key, with the gate's wrapped refusal as the reason.
    assert_eq!(
        texts(shipped.says_on(LOM_DEBUG_CHANNEL)),
        [format!(
            "Script error: Script {LOM_SHIPPED_ASSET} encountered a problem and was stopped: {LOM_SHIPPED_REFUSAL}"
        )],
        "the os-shipped stop's shout is not the gate's refusal"
    );

    // ── os-body ─────────────────────────────────────────────────────────────
    let body = recording.section("os-body");
    assert_eq!(
        body.scripts
            .iter()
            .map(|(tag, _)| tag.as_str())
            .collect::<Vec<_>>(),
        ["body", "zd", "ad"],
        "the os-body section's script tags moved"
    );
    check_prims(
        body,
        &[
            ("osender", LOM_OS_SENDER_PRIM, LOM_HARNESS_OWNER, 0),
            ("target", LOM_OS_TARGET_PRIM, LOM_HARNESS_OWNER, 0),
        ],
    );
    assert_eq!(body.ossl, ["Allow_osMessageObject = true".to_owned()]);
    assert_eq!(
        body.says.len(),
        11,
        "the os-body section's said count moved"
    );
    assert_eq!(channels_of(&body.says), [0, 101, 102, LOM_DEBUG_CHANNEL]);
    check_tail_order(body, &["body", "zd", "ad"]);
    for tag in ["body", "zd", "ad"] {
        check_waiting(body, tag);
    }
    assert_eq!(
        texts(body.says_on(0)),
        [
            "os entry".to_owned(),
            "good fire".to_owned(),
            "good done".to_owned(),
            "bad fire".to_owned(),
            "bad done".to_owned(),
            "missing fire".to_owned(),
            "missing done".to_owned(),
        ],
        "the body sender's lines are not the three cases' markers in order"
    );
    let zd_ds = format!("zd ds {LOM_OS_SENDER_PRIM} hello ds");
    let ad_ds = format!("ad ds {LOM_OS_SENDER_PRIM} hello ds");
    assert_eq!(
        texts(body.says_on(101)),
        [zd_ds.as_str()],
        "the zd dataserver line is not the sender's key and the message"
    );
    assert_eq!(
        texts(body.says_on(102)),
        [ad_ds.as_str()],
        "the ad dataserver line is not the sender's key and the message"
    );
    assert_eq!(
        texts(body.says_on(LOM_DEBUG_CHANNEL)),
        [
            LOM_INVALID_KEY_SHOUT.to_owned(),
            format!(
                "Script error: osMessageObject() cannot send message to {LOM_MISSING_KEY}, object was not found in scene."
            ),
        ],
        "the body's two shouts are not the pin's lines"
    );
    // The target's walk in the raw order: zd was rez'd first and the chain
    // inside one prim is ordered, so its line precedes ad's.
    assert_eq!(
        &body.walks,
        &[
            (101, zd_ds.as_bytes().to_vec()),
            (102, ad_ds.as_bytes().to_vec()),
        ],
        "the os-body walk is not the rez order"
    );

    // ── os-owner-line ───────────────────────────────────────────────────────
    let owners = recording.section("os-owner-line");
    assert_eq!(
        owners
            .scripts
            .iter()
            .map(|(tag, _)| tag.as_str())
            .collect::<Vec<_>>(),
        ["oa", "ob", "zd", "ad"],
        "the os-owner-line section's script tags moved"
    );
    check_prims(
        owners,
        &[
            ("ownera", LOM_OWNER_A_PRIM, LOM_OWNER_A, 0),
            ("ownerb", LOM_OWNER_B_PRIM, LOM_OWNER_B, 0),
            ("target", LOM_OS_TARGET_PRIM, LOM_HARNESS_OWNER, 0),
        ],
    );
    assert_eq!(
        owners.ossl,
        [format!("Allow_osMessageObject = {LOM_OWNER_A}")],
        "the os-owner-line section's grant is not owner A's key"
    );
    assert_eq!(
        owners.says.len(),
        6,
        "the os-owner-line section's said count moved"
    );
    assert_eq!(channels_of(&owners.says), [0, 101, 102, LOM_DEBUG_CHANNEL]);
    check_tail_order(owners, &["oa", "ob", "zd", "ad"]);
    check_waiting(owners, "oa");
    check_killed(owners, "ob", LOM_OWNER_REFUSAL);
    check_waiting(owners, "zd");
    check_waiting(owners, "ad");
    assert_eq!(
        texts(owners.says_on(0)),
        [
            "oa entry".to_owned(),
            "oa done".to_owned(),
            "ob entry".to_owned()
        ],
        "the owner lines are not owner A's markers and owner B's entry"
    );
    let zd_owner_ds = format!("zd ds {LOM_OWNER_A_PRIM} owner ds");
    let ad_owner_ds = format!("ad ds {LOM_OWNER_A_PRIM} owner ds");
    assert_eq!(
        texts(owners.says_on(101)),
        [zd_owner_ds.as_str()],
        "the allowed call's dataserver does not name owner A's prim"
    );
    assert_eq!(
        texts(owners.says_on(102)),
        [ad_owner_ds.as_str()],
        "the allowed call's dataserver does not name owner A's prim"
    );
    assert_eq!(
        texts(owners.says_on(LOM_DEBUG_CHANNEL)),
        [format!(
            "Script error: Script {LOM_OWNER_B_ASSET} encountered a problem and was stopped: {LOM_OWNER_REFUSAL}"
        )],
        "the refusal's shout is not the gate's, or does not name the refused script's asset"
    );
    assert_eq!(
        &owners.walks,
        &[
            (101, zd_owner_ds.as_bytes().to_vec()),
            (102, ad_owner_ds.as_bytes().to_vec()),
        ],
        "the os-owner-line walk is not the rez order"
    );

    // ── The stances the replays build ───────────────────────────────────────
    // The three link sections run on frames with no `[OSSL]` section at all,
    // which is what `(shipped)` records; the os sections' inis round-trip
    // their recorded lines through the same reading `OsslGate::new` makes.
    for name in ["os-shipped", "os-body", "os-owner-line"] {
        let section = recording.section(name);
        let ini = lom_ini(section);
        assert_eq!(
            ossl_keys(&ini),
            section.ossl,
            "the {name} section's ossl lines do not round-trip through the ini the replay builds"
        );
    }
}

// ── The section replays ──────────────────────────────────────────────────────

/// The root-sender section: the sender's fourteen cases through the real
/// call — the engine's dispatch, the generated bridge, the frame's handler,
/// the post and the delivery — on the recording's own linkset. Every said
/// line the run makes is the recording's, channel and bytes included: the
/// sender's entry, its fourteen markers, its fired marker and its four
/// self-selected cases' lines with the root's link number, and each
/// receiver's entry and the cases the table gives it, the NULL_KEY and
/// empty-str cases as the handlers read them and the pair at 201/202 in call
/// order.
#[test]
fn the_root_sender_section_matches_the_recording() {
    let recording = lom_recording();
    let section = recording.section("root-sender");
    let root = section.prim("root");
    let child_a = section.prim("childa");
    let child_b = section.prim("childb");
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![lom_group(vec![
            lom_part(root.uuid, root.owner, root.link, &[LOM_ITEM_SENDER]),
            lom_part(
                child_a.uuid,
                child_a.owner,
                child_a.link,
                &[LOM_ITEM_FIRST, LOM_ITEM_SECOND],
            ),
            lom_part(child_b.uuid, child_b.owner, child_b.link, &[LOM_ITEM_THIRD]),
        ])]),
        None,
    )
    .expect("the frame opens");

    let (tx, rx) = mpsc::channel();
    // The receivers first, in the order the oracle rezzed them, and the
    // sender last: every receiver exists and has settled when the sender's
    // state_entry fires its fourteen calls, as in the recording's run.
    let outcomes = [
        (
            "first",
            start_lom_script(
                &frame,
                child_a.uuid,
                LOM_ITEM_FIRST,
                LOM_ZERO_KEY,
                section_source("root-sender", "first"),
                tx.clone(),
            ),
        ),
        (
            "second",
            start_lom_script(
                &frame,
                child_a.uuid,
                LOM_ITEM_SECOND,
                LOM_ZERO_KEY,
                section_source("root-sender", "second"),
                tx.clone(),
            ),
        ),
        (
            "third",
            start_lom_script(
                &frame,
                child_b.uuid,
                LOM_ITEM_THIRD,
                LOM_ZERO_KEY,
                section_source("root-sender", "third"),
                tx.clone(),
            ),
        ),
        (
            "sender",
            start_lom_script(
                &frame,
                root.uuid,
                LOM_ITEM_SENDER,
                LOM_ZERO_KEY,
                section_source("root-sender", "sender"),
                tx.clone(),
            ),
        ),
    ];
    drop(tx);
    for (tag, outcome) in &outcomes {
        assert_started(tag, outcome, None);
    }
    let notes = pump_and_drain(&frame, &rx);
    assert_no_stops("root-sender", &notes);
    assert_said_groups("root-sender", &notes, section);
    assert_sessions_read_back(
        &frame,
        section,
        &[
            ("sender", LOM_ITEM_SENDER),
            ("first", LOM_ITEM_FIRST),
            ("second", LOM_ITEM_SECOND),
            ("third", LOM_ITEM_THIRD),
        ],
        &[],
    );
}

/// The child-sender section: the same linkset with the sender in the child at
/// link 2. From a child sender the two "all" filters select different prim
/// sets — the root hears "others" and not "children", the sibling the reverse
/// — and the sender's own handler lines carry the child's link number: the
/// line a resolver that read the sender's link as the root's could not write.
/// It is not the line the two engines divide on — YEngine writes 0 only for a
/// single-prim object (`LSL_Api.cs` 5815-5817), and this three-prim linkset
/// is not one — so what the lines pin is Phlox's own form, `m_host.LinkNum`
/// as it is.
#[test]
fn the_child_sender_section_matches_the_recording() {
    let recording = lom_recording();
    let section = recording.section("child-sender");
    let root = section.prim("root");
    let child_a = section.prim("childa");
    let child_b = section.prim("childb");
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![lom_group(vec![
            lom_part(root.uuid, root.owner, root.link, &[LOM_C_ROOT]),
            lom_part(
                child_a.uuid,
                child_a.owner,
                child_a.link,
                &[LOM_C_SIB, LOM_C_SENDER],
            ),
            lom_part(child_b.uuid, child_b.owner, child_b.link, &[LOM_C_THIRD]),
        ])]),
        None,
    )
    .expect("the frame opens");

    let (tx, rx) = mpsc::channel();
    // The receivers first — the root's, the sibling's in the child beside the
    // sender and the second child's — and the sender last, rez'd after the
    // sibling so the sibling is first in the child's inventory.
    let outcomes = [
        (
            "root",
            start_lom_script(
                &frame,
                root.uuid,
                LOM_C_ROOT,
                LOM_ZERO_KEY,
                section_source("child-sender", "root"),
                tx.clone(),
            ),
        ),
        (
            "sib",
            start_lom_script(
                &frame,
                child_a.uuid,
                LOM_C_SIB,
                LOM_ZERO_KEY,
                section_source("child-sender", "sib"),
                tx.clone(),
            ),
        ),
        (
            "third",
            start_lom_script(
                &frame,
                child_b.uuid,
                LOM_C_THIRD,
                LOM_ZERO_KEY,
                section_source("child-sender", "third"),
                tx.clone(),
            ),
        ),
        (
            "sender",
            start_lom_script(
                &frame,
                child_a.uuid,
                LOM_C_SENDER,
                LOM_ZERO_KEY,
                section_source("child-sender", "sender"),
                tx.clone(),
            ),
        ),
    ];
    drop(tx);
    for (tag, outcome) in &outcomes {
        assert_started(tag, outcome, None);
    }
    let notes = pump_and_drain(&frame, &rx);
    assert_no_stops("child-sender", &notes);
    assert_said_groups("child-sender", &notes, section);
    assert_sessions_read_back(
        &frame,
        section,
        &[
            ("sender", LOM_C_SENDER),
            ("root", LOM_C_ROOT),
            ("sib", LOM_C_SIB),
            ("third", LOM_C_THIRD),
        ],
        &[],
    );
}

/// The walk section: one message to a child whose two scripts are named so
/// the alphabetical order is the reverse of the rez order. The raw-order
/// compare is the walk's evidence — the stored order the prim's lane clone
/// keeps, not a sort by name — and the said groups carry the rest of the
/// section byte for byte.
#[test]
fn the_walk_section_matches_the_recording() {
    let recording = lom_recording();
    let section = recording.section("walk");
    let root = section.prim("root");
    let child_a = section.prim("childa");
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![lom_group(vec![
            lom_part(root.uuid, root.owner, root.link, &[LOM_W_SENDER]),
            lom_part(
                child_a.uuid,
                child_a.owner,
                child_a.link,
                &[LOM_W_ZETA, LOM_W_ALPHA],
            ),
        ])]),
        None,
    )
    .expect("the frame opens");

    let (tx, rx) = mpsc::channel();
    // The two receivers in the child, zeta first as the oracle rezzed it,
    // then the sender in the root. One shared sink, so the pair's arrival
    // order is the order the drives ran them.
    let outcomes = [
        (
            "zeta",
            start_lom_script(
                &frame,
                child_a.uuid,
                LOM_W_ZETA,
                LOM_ZERO_KEY,
                section_source("walk", "zeta"),
                tx.clone(),
            ),
        ),
        (
            "alpha",
            start_lom_script(
                &frame,
                child_a.uuid,
                LOM_W_ALPHA,
                LOM_ZERO_KEY,
                section_source("walk", "alpha"),
                tx.clone(),
            ),
        ),
        (
            "sender",
            start_lom_script(
                &frame,
                root.uuid,
                LOM_W_SENDER,
                LOM_ZERO_KEY,
                section_source("walk", "sender"),
                tx.clone(),
            ),
        ),
    ];
    drop(tx);
    for (tag, outcome) in &outcomes {
        assert_started(tag, outcome, None);
    }
    let notes = pump_and_drain(&frame, &rx);
    assert_no_stops("walk", &notes);
    assert_said_groups("walk", &notes, section);
    assert_walk_lines("walk", &notes, section);
    assert_sessions_read_back(
        &frame,
        section,
        &[
            ("sender", LOM_W_SENDER),
            ("zeta", LOM_W_ZETA),
            ("alpha", LOM_W_ALPHA),
        ],
        &[],
    );
}

/// The id-text section (Q371's FIX round): the five id forms through the real
/// call and the real delivery — the engine's dispatch, the generated bridge,
/// the frame's handler, the post and the push that is the engine's
/// string-to-key cast. Every said line is the recording's: the sender's
/// markers, and the receiver's five got lines with the id's text and the
/// zero-key probe whole. An id coalesced to the zero key, a lenient parse
/// that re-renders a key canonically or a plain string pushed in the key slot
/// rewrites them, and the compare fails on the rewritten line.
#[test]
fn the_id_text_section_matches_the_recording() {
    let recording = lom_recording();
    let section = recording.section("id-text");
    let root = section.prim("root");
    let child_a = section.prim("childa");
    let child_b = section.prim("childb");
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![lom_group(vec![
            lom_part(root.uuid, root.owner, root.link, &[LOM_I_SENDER]),
            lom_part(child_a.uuid, child_a.owner, child_a.link, &[LOM_I_RECV]),
            lom_part(child_b.uuid, child_b.owner, child_b.link, &[]),
        ])]),
        None,
    )
    .expect("the frame opens");

    let (tx, rx) = mpsc::channel();
    // The receiver first in the child at link 2 and the sender last in the
    // root, the order the oracle rezzed them: every receiver exists and has
    // settled when the sender's state_entry fires its five calls.
    let outcomes = [
        (
            "recv",
            start_lom_script(
                &frame,
                child_a.uuid,
                LOM_I_RECV,
                LOM_ZERO_KEY,
                section_source("id-text", "recv"),
                tx.clone(),
            ),
        ),
        (
            "sender",
            start_lom_script(
                &frame,
                root.uuid,
                LOM_I_SENDER,
                LOM_ZERO_KEY,
                section_source("id-text", "sender"),
                tx.clone(),
            ),
        ),
    ];
    drop(tx);
    for (tag, outcome) in &outcomes {
        assert_started(tag, outcome, None);
    }
    let notes = pump_and_drain(&frame, &rx);
    assert_no_stops("id-text", &notes);
    assert_said_groups("id-text", &notes, section);
    assert_sessions_read_back(
        &frame,
        section,
        &[("sender", LOM_I_SENDER), ("recv", LOM_I_RECV)],
        &[],
    );
}

/// The os-shipped section: the shipped stance refuses the call with the
/// gate's wrapped threat text, the script stops with that text as its
/// terminated reason and the kill shout names the asset key the replay's item
/// carries — and the target prim's two dataserver scripts, installed anyway,
/// stay silent: a refusal that came from a missing object instead of from the
/// gate would say something else, and a post that happened anyway would
/// speak here.
#[test]
fn the_shipped_stance_refuses_os_message_object() {
    let recording = lom_recording();
    let section = recording.section("os-shipped");
    let ini = lom_ini(section);
    assert_eq!(ossl_keys(&ini), section.ossl);
    let osender = section.prim("osender");
    let target = section.prim("target");
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![
            lom_group(vec![lom_part(
                osender.uuid,
                osender.owner,
                osender.link,
                &[LOM_O_GATED],
            )]),
            lom_group(vec![lom_part(
                target.uuid,
                target.owner,
                target.link,
                &[LOM_O_ZD, LOM_O_AD],
            )]),
        ]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(&ini).expect("the region ini parses"),
    )
    .expect("the frame opens");

    let (tx, rx) = mpsc::channel();
    // The target's two dataserver scripts first — silent, no state_entry —
    // and the gated sender last, carrying the asset key the pin's run rezzed
    // it with: the stop's shout names it.
    let zd = start_lom_script(
        &frame,
        target.uuid,
        LOM_O_ZD,
        LOM_ZERO_KEY,
        section_source("os-shipped", "zd"),
        tx.clone(),
    );
    let ad = start_lom_script(
        &frame,
        target.uuid,
        LOM_O_AD,
        LOM_ZERO_KEY,
        section_source("os-shipped", "ad"),
        tx.clone(),
    );
    let gated = start_lom_script(
        &frame,
        osender.uuid,
        LOM_O_GATED,
        LOM_SHIPPED_ASSET,
        section_source("os-shipped", "gated"),
        tx.clone(),
    );
    drop(tx);
    // The two receivers have no state_entry: their only line is a
    // dataserver's, and the refusal means none comes.
    assert_started("zd", &zd, Some(false));
    assert_started("ad", &ad, Some(false));
    let notes = pump_and_drain(&frame, &rx);
    let terminated = section
        .terminated("gated")
        .expect("the os-shipped section records no stop");
    assert_eq!(
        terminated, LOM_SHIPPED_REFUSAL,
        "the recording's stop is not the gate's refusal"
    );
    assert_stopped("gated", &gated, &notes, terminated);
    assert_said_groups("os-shipped", &notes, section);
    assert_sessions_read_back(
        &frame,
        section,
        &[("zd", LOM_O_ZD), ("ad", LOM_O_AD)],
        &[("gated", LOM_O_GATED)],
    );
}

/// The os-body section: the allowed body's three cases in one run — the found
/// prim's dataserver to both scripts of the target prim in the walk's order,
/// the invalid key's shout, the missing key's shout naming the parsed key —
/// with the sender going on through both (ShoutError does not sleep) and the
/// seven markers in order.
#[test]
fn the_allowed_body_matches_the_recording() {
    let recording = lom_recording();
    let section = recording.section("os-body");
    let ini = lom_ini(section);
    assert_eq!(ossl_keys(&ini), section.ossl);
    let osender = section.prim("osender");
    let target = section.prim("target");
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![
            lom_group(vec![lom_part(
                osender.uuid,
                osender.owner,
                osender.link,
                &[LOM_B_BODY],
            )]),
            lom_group(vec![lom_part(
                target.uuid,
                target.owner,
                target.link,
                &[LOM_B_ZD, LOM_B_AD],
            )]),
        ]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(&ini).expect("the region ini parses"),
    )
    .expect("the frame opens");

    let (tx, rx) = mpsc::channel();
    let zd = start_lom_script(
        &frame,
        target.uuid,
        LOM_B_ZD,
        LOM_ZERO_KEY,
        section_source("os-body", "zd"),
        tx.clone(),
    );
    let ad = start_lom_script(
        &frame,
        target.uuid,
        LOM_B_AD,
        LOM_ZERO_KEY,
        section_source("os-body", "ad"),
        tx.clone(),
    );
    let body = start_lom_script(
        &frame,
        osender.uuid,
        LOM_B_BODY,
        LOM_BODY_ASSET,
        section_source("os-body", "body"),
        tx.clone(),
    );
    drop(tx);
    assert_started("zd", &zd, Some(false));
    assert_started("ad", &ad, Some(false));
    // The sender survives all three cases: ShoutError does not sleep and the
    // body returns (LSLSystemAPI.cs 13050, 13052). Its ran-flag is not read:
    // the say stream below is the evidence it went on.
    assert_started("body", &body, None);
    let notes = pump_and_drain(&frame, &rx);
    assert_no_stops("os-body", &notes);
    assert_said_groups("os-body", &notes, section);
    assert_walk_lines("os-body", &notes, section);
    assert_sessions_read_back(
        &frame,
        section,
        &[("body", LOM_B_BODY), ("zd", LOM_B_ZD), ("ad", LOM_B_AD)],
        &[],
    );
}

/// The os-owner-line section: the OWNERUUID grant, both ways. Owner A's
/// script is allowed — its dataserver lands with owner A's prim as the
/// sender's key — and owner B's is refused with the bare reason inside the
/// gate's wrap and stops, its shout naming the refused script's asset key.
/// The grant line and the prims' owners are the recording's own, tied by the
/// shape test.
#[test]
fn the_owner_line_allows_one_owner_and_refuses_the_other() {
    let recording = lom_recording();
    let section = recording.section("os-owner-line");
    let ini = lom_ini(section);
    assert_eq!(ossl_keys(&ini), section.ossl);
    let owner_a = section.prim("ownera");
    let owner_b = section.prim("ownerb");
    let target = section.prim("target");
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![
            lom_group(vec![lom_part(
                owner_a.uuid,
                owner_a.owner,
                owner_a.link,
                &[LOM_A_OA],
            )]),
            lom_group(vec![lom_part(
                owner_b.uuid,
                owner_b.owner,
                owner_b.link,
                &[LOM_A_OB],
            )]),
            lom_group(vec![lom_part(
                target.uuid,
                target.owner,
                target.link,
                &[LOM_A_ZD, LOM_A_AD],
            )]),
        ]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(&ini).expect("the region ini parses"),
    )
    .expect("the frame opens");

    let (tx, rx) = mpsc::channel();
    // The target's two receivers first, then owner A's script (allowed), then
    // owner B's (refused) — the oracle's rez order, so owner A's dataserver
    // runs before the refusal.
    let zd = start_lom_script(
        &frame,
        target.uuid,
        LOM_A_ZD,
        LOM_ZERO_KEY,
        section_source("os-owner-line", "zd"),
        tx.clone(),
    );
    let ad = start_lom_script(
        &frame,
        target.uuid,
        LOM_A_AD,
        LOM_ZERO_KEY,
        section_source("os-owner-line", "ad"),
        tx.clone(),
    );
    let oa = start_lom_script(
        &frame,
        owner_a.uuid,
        LOM_A_OA,
        LOM_OWNER_A_ASSET,
        section_source("os-owner-line", "oa"),
        tx.clone(),
    );
    let ob = start_lom_script(
        &frame,
        owner_b.uuid,
        LOM_A_OB,
        LOM_OWNER_B_ASSET,
        section_source("os-owner-line", "ob"),
        tx.clone(),
    );
    drop(tx);
    assert_started("zd", &zd, Some(false));
    assert_started("ad", &ad, Some(false));
    assert_started("oa", &oa, None);
    let notes = pump_and_drain(&frame, &rx);
    let terminated = section
        .terminated("ob")
        .expect("the os-owner-line section records no stop");
    assert_eq!(
        terminated, LOM_OWNER_REFUSAL,
        "the recording's stop is not the grant's refusal"
    );
    assert_stopped("ob", &ob, &notes, terminated);
    assert_said_groups("os-owner-line", &notes, section);
    assert_walk_lines("os-owner-line", &notes, section);
    assert_sessions_read_back(
        &frame,
        section,
        &[("oa", LOM_A_OA), ("zd", LOM_A_ZD), ("ad", LOM_A_AD)],
        &[("ob", LOM_A_OB)],
    );
}

// ── The paths no recording carries ───────────────────────────────────────────
//
// The three rules below answer what the pin's harness cannot drive: a call
// the generated bridge's own count check cannot produce, an owner the stored
// scene no longer holds — the pin's null host, and for the object call the
// null-`m_host` dereference `docs/found/Q371.md` records as Ferroan's own
// answer — and a text over the bound both handlers refuse in front of their
// fan-outs. The sibling rows carry the same three shapes for their calls
// (Q369's instant-message replay is the model), and the spy is the
// recording's own receiver: its queue and the diag counters are what a wrong
// handler would move.

/// The gone part's id — this row's block, a value the recording names for no
/// prim — and the local index no stored part answers: the two owner shapes a
/// call can carry whose owner the stored scene resolves to nothing.
const LOM_GONE_PART: &str = "00000000-0000-0000-0000-0000037100ee";
const LOM_GONE_LOCAL: u64 = 4242;

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn lom_scene_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(LOM_FIRST_WAIT)
        .expect("the frame did not answer")
}

/// The refuse counter reading the bound assertions take, so the
/// process-global counter is read across the lock, as the save-appearance
/// replay's `limit_hits` is.
fn lom_limit_hits(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    for line in ferroan_diag::metrics().lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            return rest.parse().expect("the counter is a number");
        }
    }
    0
}

/// The link handler's spy frame: the recording's linkset with the root-sender
/// section's "first" receiver started and settled on it. A post that reached
/// any prim would land here; the frame's other two scripts are rows the
/// handler's walk reads and nothing else.
fn lom_link_spy_frame() -> TerrainFrame {
    let recording = lom_recording();
    let section = recording.section("root-sender");
    let root = section.prim("root");
    let child_a = section.prim("childa");
    let child_b = section.prim("childb");
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![lom_group(vec![
            lom_part(root.uuid, root.owner, root.link, &[LOM_ITEM_SENDER]),
            lom_part(child_a.uuid, child_a.owner, child_a.link, &[LOM_ITEM_FIRST]),
            lom_part(child_b.uuid, child_b.owner, child_b.link, &[LOM_ITEM_THIRD]),
        ])]),
        None,
    )
    .expect("the frame opens");
    let (tx, rx) = mpsc::channel();
    let first = start_lom_script(
        &frame,
        child_a.uuid,
        LOM_ITEM_FIRST,
        LOM_ZERO_KEY,
        section_source("root-sender", "first"),
        tx,
    );
    assert_started("first", &first, None);
    pump_and_drain(&frame, &rx);
    frame
}

/// The object handler's spy frame: the os-body section's target prim with its
/// two dataserver scripts started and settled, on the section's allowed ini —
/// under it the gate passes for any owner, so a call reaches the handler's own
/// host and bound rules. Both items of the prim matter: an over-bound message
/// refused in front of the fan-out leaves one readout, and one the thread
/// refused per item would leave two.
fn lom_object_spy_frame() -> TerrainFrame {
    let recording = lom_recording();
    let section = recording.section("os-body");
    let ini = lom_ini(section);
    let target = section.prim("target");
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![lom_group(vec![lom_part(
            target.uuid,
            target.owner,
            target.link,
            &[LOM_O_ZD, LOM_O_AD],
        )])]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(&ini).expect("the region ini parses"),
    )
    .expect("the frame opens");
    let (tx, rx) = mpsc::channel();
    let zd = start_lom_script(
        &frame,
        target.uuid,
        LOM_O_ZD,
        LOM_ZERO_KEY,
        section_source("os-body", "zd"),
        tx.clone(),
    );
    let ad = start_lom_script(
        &frame,
        target.uuid,
        LOM_O_AD,
        LOM_ZERO_KEY,
        section_source("os-body", "ad"),
        tx,
    );
    assert_started("zd", &zd, Some(false));
    assert_started("ad", &ad, Some(false));
    // These two scripts have no `state_entry`, so no note arrives and the
    // generous first wait would run out in full; the pump above is what this
    // frame needs, and the notes are not read. See `drain_within`.
    drain_within(&frame, &rx, LOM_QUIET);
    frame
}

/// The spy scripts hold nothing: the queue each started session answers is
/// empty, so a call that posted would be caught here.
fn assert_spies_hold_nothing(frame: &TerrainFrame, items: &[u128]) {
    let thread = lom_thread(frame);
    for item in items {
        let state = thread
            .session_state(Uuid::from_u128(*item))
            .expect("the session read-back")
            .unwrap_or_else(|| panic!("the {item:x} session is gone"));
        assert!(
            state.queue.is_empty(),
            "the {item:x} script holds {:?} after a call that should have posted nothing",
            state.queue
        );
    }
}

/// The link handler's spy: the "first" receiver of the linkset frame.
const LOM_SPY_LINK_ITEMS: [u128; 1] = [LOM_ITEM_FIRST];
/// The object handler's spy: the target prim's two dataserver scripts.
const LOM_SPY_OBJECT_ITEMS: [u128; 2] = [LOM_O_ZD, LOM_O_AD];

/// The shapes the generated bridge's own count check cannot produce: neither
/// handler's missing-argument `Failed` arms. The link call is refused for its
/// two texts and then for its two integers; the object call — on the allowed
/// ini, so the gate passes and the arms are the handler's own — for its
/// target and message. No post and no kill note: the answer is the whole of
/// it, and the spies hold nothing.
#[test]
fn a_call_without_its_arguments_is_refused() {
    let root = parse_uuid(Some(LOM_ROOT), "the missing-arguments test's owner");
    let target = parse_uuid(
        Some(LOM_OS_TARGET_PRIM),
        "the missing-arguments test's target",
    );
    {
        let frame = lom_link_spy_frame();
        for (args, want) in [
            (
                SceneArgs::default(),
                "llMessageLinked arrived without its str and id",
            ),
            (
                SceneArgs {
                    texts: vec![b"one".to_vec()],
                    ..SceneArgs::default()
                },
                "llMessageLinked arrived without its str and id",
            ),
            (
                SceneArgs {
                    texts: vec![b"one".to_vec(), b"two".to_vec()],
                    ints: vec![1],
                    ..SceneArgs::default()
                },
                "llMessageLinked arrived without its link number and num",
            ),
        ] {
            let answer = lom_scene_call(
                &frame,
                SceneCall {
                    func: SCENE_MESSAGE_LINKED,
                    owner: SceneOwner::Part(root),
                    session: SessionId::Item(Uuid::nil()),
                    item: None,
                    args,
                },
            );
            assert_eq!(
                answer,
                SceneAnswer::Failed(want.into()),
                "the call without its arguments was not refused with the arm's own text"
            );
        }
        assert_spies_hold_nothing(&frame, &LOM_SPY_LINK_ITEMS);
    }
    {
        let frame = lom_object_spy_frame();
        for args in [
            SceneArgs::default(),
            SceneArgs {
                texts: vec![LOM_OS_TARGET_PRIM.as_bytes().to_vec()],
                ..SceneArgs::default()
            },
        ] {
            let answer = lom_scene_call(
                &frame,
                SceneCall {
                    func: SCENE_MESSAGE_OBJECT,
                    owner: SceneOwner::Part(target),
                    session: SessionId::Item(Uuid::nil()),
                    item: None,
                    args,
                },
            );
            assert_eq!(
                answer,
                SceneAnswer::Failed(
                    "osMessageObject arrived without its target and message".into()
                ),
                "the call without its arguments was not refused with the arm's own text"
            );
        }
        assert_spies_hold_nothing(&frame, &LOM_SPY_OBJECT_ITEMS);
    }
}

/// The gone part's void, in both owner shapes, on both handlers: the call
/// answers the frame's established gone-part void — the pin's null host for
/// the link call, and for the object call the null-`m_host` dereference the
/// pin would die on and Ferroan answers as Q432c's gone rule — and no script
/// of any target prim hears it.
#[test]
fn a_gone_part_answers_the_void_and_posts_nothing() {
    let gone = parse_uuid(Some(LOM_GONE_PART), "the gone part's id");
    {
        let frame = lom_link_spy_frame();
        for owner in [SceneOwner::Part(gone), SceneOwner::Local(LOM_GONE_LOCAL)] {
            let answer = lom_scene_call(
                &frame,
                SceneCall {
                    func: SCENE_MESSAGE_LINKED,
                    owner,
                    session: SessionId::Item(Uuid::nil()),
                    item: None,
                    args: SceneArgs {
                        ints: vec![1, 101],
                        texts: vec![b"hello".to_vec(), LOM_SENT_KEY.as_bytes().to_vec()],
                        ..SceneArgs::default()
                    },
                },
            );
            assert_eq!(
                answer,
                SceneAnswer::Value(SceneValue::Void),
                "a gone part's link call did not answer the void"
            );
        }
        assert_spies_hold_nothing(&frame, &LOM_SPY_LINK_ITEMS);
    }
    {
        let frame = lom_object_spy_frame();
        for owner in [SceneOwner::Part(gone), SceneOwner::Local(LOM_GONE_LOCAL)] {
            let answer = lom_scene_call(
                &frame,
                SceneCall {
                    func: SCENE_MESSAGE_OBJECT,
                    owner,
                    session: SessionId::Item(Uuid::nil()),
                    item: None,
                    args: SceneArgs {
                        texts: vec![LOM_OS_TARGET_PRIM.as_bytes().to_vec(), b"gone".to_vec()],
                        ..SceneArgs::default()
                    },
                },
            );
            assert_eq!(
                answer,
                SceneAnswer::Value(SceneValue::Void),
                "a gone part's object call did not answer the void"
            );
        }
        assert_spies_hold_nothing(&frame, &LOM_SPY_OBJECT_ITEMS);
    }
}

/// The two over-bound refusals, read at the diag counters under the lock: one
/// `refuse` per call under each handler's existing id — `script.link-message-
/// bytes` and `script.dataserver-post-bytes` — in front of the fan-out, not
/// one per item the thread would refuse behind it, and the call still answers
/// the void with no script of any target prim hearing the message.
#[test]
fn an_over_bound_text_is_refused_once_before_the_fan_out() {
    let root = parse_uuid(Some(LOM_ROOT), "the over-bound test's owner");
    let target = parse_uuid(Some(LOM_OS_TARGET_PRIM), "the over-bound test's sender");
    let _limits = crate::parcels::limits_lock();
    {
        let before = lom_limit_hits(SCRIPT_LINK_MESSAGE_POST);
        let frame = lom_link_spy_frame();
        let answer = lom_scene_call(
            &frame,
            SceneCall {
                func: SCENE_MESSAGE_LINKED,
                owner: SceneOwner::Part(root),
                session: SessionId::Item(Uuid::nil()),
                item: None,
                args: SceneArgs {
                    // LINK_SET, not one prim's number: the fan-out reaches
                    // three items across three prims, so a handler that
                    // dropped its cap would leave three thread refusals
                    // where the one in front of the fan-out leaves one.
                    ints: vec![-1, 101],
                    texts: vec![
                        vec![b'x'; POST_LINK_TEXT_BYTES + 1],
                        LOM_SENT_KEY.as_bytes().to_vec(),
                    ],
                    ..SceneArgs::default()
                },
            },
        );
        let after = lom_limit_hits(SCRIPT_LINK_MESSAGE_POST);
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the over-bound link call did not answer the void"
        );
        assert_eq!(
            after - before,
            1,
            "the over-bound link str left {} link-message refusals, not the one in front of the fan-out",
            after - before
        );
        assert_spies_hold_nothing(&frame, &LOM_SPY_LINK_ITEMS);
    }
    {
        let before = lom_limit_hits(SCRIPT_DATASERVER_POST);
        let frame = lom_object_spy_frame();
        let answer = lom_scene_call(
            &frame,
            SceneCall {
                func: SCENE_MESSAGE_OBJECT,
                owner: SceneOwner::Part(target),
                session: SessionId::Item(Uuid::nil()),
                item: None,
                args: SceneArgs {
                    texts: vec![
                        LOM_OS_TARGET_PRIM.as_bytes().to_vec(),
                        vec![b'y'; POST_DATASERVER_BYTES + 1],
                    ],
                    ..SceneArgs::default()
                },
            },
        );
        let after = lom_limit_hits(SCRIPT_DATASERVER_POST);
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the over-bound object call did not answer the void"
        );
        assert_eq!(
            after - before,
            1,
            "the over-bound object message left {} dataserver refusals, not the one in front of the fan-out",
            after - before
        );
        assert_spies_hold_nothing(&frame, &LOM_SPY_OBJECT_ITEMS);
    }
}

// ── The fan-out's own count bound ───────────────────────────────────────────

/// The bound's figure as the record carries it: 4,096 items per call, the
/// number [`script.link-message-fanout`](../../../docs/limits/script.link-message-fanout.md)
/// and both entries hold, and `64 × 64` — `script.region-held`'s held scripts
/// times `script.event-queue`'s queued events, the figure
/// `script.linkset-data-fanout` carries for the other event of this shape.
///
/// The witnesses build their group from this literal and not from the
/// production constant, so a retune of the bound reddens them here instead of
/// moving with it: the pair is the boundary's record as much as its behaviour,
/// and a bound whose figure changes is a decision the record has to carry.
const LOM_FANOUT_BOUND: usize = 4_096;

/// The bound witness's ids. They sit in Q275's own block, clear of the
/// recording's Q371 ids above, which the replay's hash lines tie to the pin's
/// sources; the two scripts are Ferroan's own witnesses and have no recording,
/// and the fillers are rows the script thread holds nothing for.
const LOM_FANOUT_LISTENER: u128 = 0x2750_0002;
const LOM_FANOUT_SENDER: u128 = 0x2750_0003;
const LOM_FANOUT_FILLER: u128 = 0x2750_0100;

/// The witness's listener, first in the prim's inventory order so the walk
/// offers it the message before any filler item — which is what tells a fan-out
/// that dropped its whole call apart from one that posted up to the bound and
/// cut the rest. The entry says a line because the rez path's default-script
/// runner refuses a run whose `state_entry` says nothing (`state_entry did not
/// say`, `run_compiled` in `executor.cpp` 11222).
const LOM_FANOUT_LISTENER_SOURCE: &str = r#"// Q275's fan-out bound witness: the listener.
default
{
    state_entry()
    {
        llSay(101, "fanout listener entry");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(101, "fanout listener got " + (string)num + " " + str);
    }
}
"#;

/// The witness's sender: one `llMessageLinked` inside `state_entry` and a line
/// after it, so the sender's own lines carry the call's answer being the void
/// the refusal gives. `LINK_SET` is -1, the one link argument whose target list
/// is the whole linkset, so the walk reaches every item of the prim the witness
/// lives in — a wide group one script can select on its own.
const LOM_FANOUT_SENDER_SOURCE: &str = r#"// Q275's fan-out bound witness: the sender.
default
{
    state_entry()
    {
        llSay(101, "fanout sender entry");
        llMessageLinked(LINK_SET, 101, "fanout", NULL_KEY);
        llSay(101, "fanout sender fired");
    }
}
"#;

/// The witness's items: the listener first, the sender after it, and then
/// fillers up to `total`, each an `AssetType.LSLText` item the thread holds
/// nothing for. The fillers are what widens the group past the bound without
/// starting thousands of scripts — the region holds 64 (`script.region-held`) —
/// and the walk counts and offers every one of them, held or not, as the pin's
/// `ScriptItemsIn` does (`LSLSystemAPI.cs` 326-338 at Pin10).
fn fanout_items(total: usize) -> Vec<u128> {
    let mut items = vec![LOM_FANOUT_LISTENER, LOM_FANOUT_SENDER];
    let mut filler = LOM_FANOUT_FILLER;
    while items.len() < total {
        items.push(filler);
        filler += 1;
    }
    items.truncate(total);
    items
}

/// The bound witness's frame: the recording's root prim holding the whole
/// witness group, on the recording's own owner and link number so the call's
/// owner resolves the way the seven section compares resolve it.
fn fanout_frame(items: &[u128]) -> TerrainFrame {
    let recording = lom_recording();
    let root = recording.section("root-sender").prim("root");
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![lom_group(vec![lom_part(
            root.uuid, root.owner, root.link, items,
        )])]),
        None,
    )
    .expect("the frame opens")
}

/// Both witness scripts of one frame, started through the production
/// region-start path with the listener first as the oracle rezzes it so every
/// receiver is loaded before the sender's entry posts, then drained: the two
/// scripts' own note streams, each read inside its pump's quiet window.
fn run_fanout_witness(frame: &TerrainFrame) -> (Vec<RegionNote>, Vec<RegionNote>) {
    let recording = lom_recording();
    let root = recording.section("root-sender").prim("root");
    let (listener_tx, listener_rx) = mpsc::channel();
    let listener = start_lom_script(
        frame,
        root.uuid,
        LOM_FANOUT_LISTENER,
        LOM_ZERO_KEY,
        LOM_FANOUT_LISTENER_SOURCE,
        listener_tx,
    );
    assert_started("fanout listener", &listener, None);
    let (sender_tx, sender_rx) = mpsc::channel();
    let sender = start_lom_script(
        frame,
        root.uuid,
        LOM_FANOUT_SENDER,
        LOM_ZERO_KEY,
        LOM_FANOUT_SENDER_SOURCE,
        sender_tx,
    );
    assert_started("fanout sender", &sender, None);
    let listener_notes = pump_and_drain(frame, &listener_rx);
    let sender_notes = pump_and_drain(frame, &sender_rx);
    (listener_notes, sender_notes)
}

/// Every said line the witness's notes carry, in arrival order, and a panic on
/// the fault or the kill that would mean the drive died instead of answering.
fn fanout_says(what: &str, notes: &[RegionNote]) -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    for note in notes {
        match note {
            RegionNote::Says(says) => {
                for say in says {
                    all.push(say.message.clone());
                }
            }
            RegionNote::Fault(text) => panic!("the {what} drive faulted: {text}"),
            RegionNote::Killed { message } => {
                panic!("the {what} script was killed: {message}");
            }
            RegionNote::Ran(_) => {}
        }
    }
    all
}

/// A linkset one item wider than the fan-out's bound is refused before the
/// first post: one readout on `script.link-message-fanout`, no script of the
/// linkset hearing the message, and the sender's own lines unchanged.
///
/// The bound is the fan-out's own count bound beside the `str` bound. The pin
/// appends every LSL item of every targeted prim to its receiver list with no
/// cap (`LSLSystemAPI.cs` 326-338 at Pin10), and Ferroan's two factor bounds —
/// `region.linkset-prims` 10,000 parts and `object.task-items` 10,000 items —
/// cap neither their product nor the list it makes, so one call could grow a
/// receiver list of 16-byte ids to the 1.6 GB that product is.
///
/// The group holds the listener first, in the position the walk offers first,
/// then the sender, then fillers past the bound. The listener's silence is what
/// tells a drop apart from a cut: a fan-out that posted up to the bound and
/// dropped the rest would have offered the listener its message, and the
/// listener would have said what it heard. The counter moving by exactly one is
/// the other half — a bound checked per item past it would read as one refusal
/// per item past it.
#[test]
fn a_linkset_wider_than_the_fanout_bound_is_refused_before_the_first_post() {
    let _limits = crate::parcels::limits_lock();
    let before = lom_limit_hits(ferroan_diag::SCRIPT_LINK_MESSAGE_FANOUT);

    let items = fanout_items(LOM_FANOUT_BOUND + 1);
    assert_eq!(
        items.len(),
        LOM_FANOUT_BOUND + 1,
        "the witness group is not one item wider than the bound"
    );
    let frame = fanout_frame(&items);
    let (listener_notes, sender_notes) = run_fanout_witness(&frame);

    assert_eq!(
        fanout_says("listener", &listener_notes),
        vec![b"fanout listener entry".to_vec()],
        "the listener heard the message the bound refuses"
    );
    assert_eq!(
        fanout_says("sender", &sender_notes),
        vec![
            b"fanout sender entry".to_vec(),
            b"fanout sender fired".to_vec(),
        ],
        "the sender's lines are not its entry and the line after the refused call"
    );

    let after = lom_limit_hits(ferroan_diag::SCRIPT_LINK_MESSAGE_FANOUT);
    assert_eq!(
        after - before,
        1,
        "a linkset one item past the bound left {} refusals on the fan-out's id, where one \
         call in front of the fan-out leaves one",
        after - before
    );

    assert_spies_hold_nothing(&frame, &[LOM_FANOUT_LISTENER]);
}

/// A linkset exactly as wide as the fan-out's bound is not refused: the bound
/// stops a walk that would offer the message to more items than the region can
/// hold, and a group at the bound is posted to in full.
///
/// This is the other half of the pair above. The listener is offered first and
/// runs the event with the sender's own `num` and `str`, so a bound one item
/// tighter, or one that refused the call before the walk rather than at its
/// end, reddens here while the test above stays green. The command channel's
/// own 64 (`script.command-queue`) refuse the posts past it however wide the
/// group is — that bound is the channel's and not this one — so what this proves
/// is the walk's reach and the listener's delivery, not that every post was
/// taken.
#[test]
fn a_linkset_exactly_as_wide_as_the_fanout_bound_is_posted_to_in_full() {
    let _limits = crate::parcels::limits_lock();
    let before = lom_limit_hits(ferroan_diag::SCRIPT_LINK_MESSAGE_FANOUT);

    let items = fanout_items(LOM_FANOUT_BOUND);
    assert_eq!(
        items.len(),
        LOM_FANOUT_BOUND,
        "the witness group is not exactly as wide as the bound"
    );
    let frame = fanout_frame(&items);
    let (listener_notes, sender_notes) = run_fanout_witness(&frame);

    assert_eq!(
        fanout_says("listener", &listener_notes),
        vec![
            b"fanout listener entry".to_vec(),
            b"fanout listener got 101 fanout".to_vec(),
        ],
        "the listener's lines are not its entry and the message at the bound"
    );
    assert_eq!(
        fanout_says("sender", &sender_notes),
        vec![
            b"fanout sender entry".to_vec(),
            b"fanout sender fired".to_vec(),
        ],
        "the sender's lines are not its entry and the line after the call"
    );

    let after = lom_limit_hits(ferroan_diag::SCRIPT_LINK_MESSAGE_FANOUT);
    assert_eq!(
        after, before,
        "a linkset exactly as wide as the bound is not a refusal"
    );

    assert_spies_hold_nothing(&frame, &[LOM_FANOUT_LISTENER]);
}
